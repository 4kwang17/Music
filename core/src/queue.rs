//! Play order: the context the user started playback from, shuffle and repeat,
//! and the user queue that plays before the context continues.

use std::collections::VecDeque;

use serde::{Deserialize, Serialize};

use crate::TrackId;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Repeat {
    #[default]
    Off,
    All,
    One,
}

impl Repeat {
    /// Off → All → One → Off, the order a repeat button steps through.
    pub fn cycle(self) -> Repeat {
        match self {
            Repeat::Off => Repeat::All,
            Repeat::All => Repeat::One,
            Repeat::One => Repeat::Off,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Repeat::Off => "off",
            Repeat::All => "all",
            Repeat::One => "one",
        }
    }
}

/// An entry of the "up next" list to jump to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Jump {
    /// Index into the user queue.
    Queue(usize),
    /// Index into the context play order (see [`UpNext::order_index`]).
    Context(usize),
}

/// A context track that will play later.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpNext {
    pub track: TrackId,
    pub order_index: usize,
}

#[derive(Debug, Clone)]
pub struct PlayQueue {
    /// Snapshot of the list playback was started from.
    context: Vec<TrackId>,
    /// Play order: a permutation of indices into `context`.
    order: Vec<usize>,
    /// Index into `order` of the current (or most recent) context track.
    pos: Option<usize>,
    /// User queue; plays before the context continues.
    queue: VecDeque<TrackId>,
    current: Option<TrackId>,
    from_queue: bool,
    shuffle: bool,
    repeat: Repeat,
    rng: u64,
}

impl PlayQueue {
    pub fn new(seed: u64) -> Self {
        Self {
            context: Vec::new(),
            order: Vec::new(),
            pos: None,
            queue: VecDeque::new(),
            current: None,
            from_queue: false,
            shuffle: false,
            repeat: Repeat::Off,
            rng: seed | 1,
        }
    }

    pub fn current(&self) -> Option<TrackId> {
        self.current
    }

    /// Whether the current track came from the user queue.
    pub fn is_from_queue(&self) -> bool {
        self.from_queue
    }

    pub fn shuffle(&self) -> bool {
        self.shuffle
    }

    pub fn repeat(&self) -> Repeat {
        self.repeat
    }

    pub fn queue(&self) -> Vec<TrackId> {
        self.queue.iter().copied().collect()
    }

    pub fn context_len(&self) -> usize {
        self.context.len()
    }

    /// Start playing `ids[start]`, with `ids` as the new context. The user queue is kept.
    pub fn set_context(&mut self, ids: Vec<TrackId>, start: usize) -> Option<TrackId> {
        if start >= ids.len() {
            return None;
        }
        self.context = ids;
        self.order = (0..self.context.len()).collect();
        if self.shuffle {
            self.order.swap(0, start);
            self.shuffle_order_from(1);
            self.pos = Some(0);
        } else {
            self.pos = Some(start);
        }
        self.play_pos()
    }

    /// Move to the next track: the user queue first, then the context.
    #[allow(clippy::should_implement_trait)] // a player's "next", not an iterator
    pub fn next(&mut self) -> Option<TrackId> {
        if let Some(track) = self.queue.pop_front() {
            self.current = Some(track);
            self.from_queue = true;
            return self.current;
        }
        let next = self.pos.map_or(0, |p| p + 1);
        if next < self.order.len() {
            self.pos = Some(next);
            return self.play_pos();
        }
        if self.repeat != Repeat::Off && !self.order.is_empty() {
            if self.shuffle {
                self.reshuffle_avoiding(self.current);
            }
            self.pos = Some(0);
            return self.play_pos();
        }
        // End of the context: a later `next` starts over from the beginning.
        self.pos = None;
        self.current = None;
        self.from_queue = false;
        None
    }

    /// Automatic advance at the end of a track: Repeat One replays it.
    pub fn advance(&mut self) -> Option<TrackId> {
        if self.repeat == Repeat::One && self.current.is_some() {
            return self.current;
        }
        self.next()
    }

    /// Step back in the context. Returns the current track again when there
    /// is nothing before it, meaning "restart".
    pub fn previous(&mut self) -> Option<TrackId> {
        match self.pos {
            // Leaving a queued track returns to the context track it interrupted.
            Some(_) if self.from_queue => self.play_pos(),
            Some(p) if p > 0 => {
                self.pos = Some(p - 1);
                self.play_pos()
            }
            Some(_) if self.repeat == Repeat::All => {
                self.pos = Some(self.order.len() - 1);
                self.play_pos()
            }
            Some(_) if self.current.is_none() => self.play_pos(),
            _ => self.current,
        }
    }

    /// Turn shuffle on or off without changing the current track.
    pub fn set_shuffle(&mut self, on: bool) {
        if self.shuffle == on {
            return;
        }
        self.shuffle = on;
        let current_index = self.pos.map(|p| self.order[p]);
        self.order = (0..self.context.len()).collect();
        if on {
            match current_index {
                Some(i) => {
                    self.order.swap(0, i);
                    self.shuffle_order_from(1);
                    self.pos = Some(0);
                }
                None => self.shuffle_order_from(0),
            }
        } else {
            // In natural order, order indices equal context indices.
            self.pos = current_index;
        }
    }

    pub fn set_repeat(&mut self, repeat: Repeat) {
        self.repeat = repeat;
    }

    /// Insert `ids` at the front of the user queue, keeping their order.
    pub fn play_next(&mut self, ids: &[TrackId]) {
        for &id in ids.iter().rev() {
            self.queue.push_front(id);
        }
    }

    pub fn add_to_queue(&mut self, ids: &[TrackId]) {
        self.queue.extend(ids);
    }

    pub fn remove_from_queue(&mut self, index: usize) -> Option<TrackId> {
        self.queue.remove(index)
    }

    pub fn clear_queue(&mut self) {
        self.queue.clear();
    }

    /// Play an "up next" entry directly. Jumping into the queue drops the
    /// entries before it.
    pub fn jump(&mut self, to: Jump) -> Option<TrackId> {
        match to {
            Jump::Queue(i) if i < self.queue.len() => {
                self.queue.drain(..i);
                self.current = self.queue.pop_front();
                self.from_queue = true;
                self.current
            }
            Jump::Context(k) if k < self.order.len() => {
                self.pos = Some(k);
                self.play_pos()
            }
            _ => None,
        }
    }

    /// Context tracks that will play after the current one, at most `limit`.
    /// The user queue is not included; see [`PlayQueue::queue`].
    pub fn upcoming(&self, limit: usize) -> Vec<UpNext> {
        let entry = |k: usize| UpNext {
            track: self.context[self.order[k]],
            order_index: k,
        };
        let start = self.pos.map_or(0, |p| p + 1);
        let mut out: Vec<UpNext> = (start..self.order.len()).map(entry).take(limit).collect();
        if let Some(p) = self.pos
            && self.repeat == Repeat::All
            && !self.shuffle
        {
            let room = limit - out.len();
            out.extend((0..p).map(entry).take(room));
        }
        out
    }

    /// Forget the current track but keep the context position and queue.
    pub fn stop(&mut self) {
        self.current = None;
        self.from_queue = false;
    }

    /// Forget everything except the shuffle and repeat settings.
    /// Renumber every song for a rescanned library (`map` gives a song's new
    /// id, None when its file is gone): the place in the list, the user queue
    /// and the current song stay; songs that went are left out.
    pub fn remap(&mut self, map: &dyn Fn(TrackId) -> Option<TrackId>) {
        let mut context = Vec::with_capacity(self.context.len());
        let new_index: Vec<Option<usize>> = self
            .context
            .iter()
            .map(|&id| {
                map(id).map(|new| {
                    context.push(new);
                    context.len() - 1
                })
            })
            .collect();
        let mut order = Vec::with_capacity(self.order.len());
        let mut pos = None;
        for (at, &index) in self.order.iter().enumerate() {
            if let Some(new) = new_index[index] {
                order.push(new);
            }
            // The place stays on its song, or the last one before it that's left.
            if self.pos == Some(at) {
                pos = order.len().checked_sub(1);
            }
        }
        self.context = context;
        self.order = order;
        self.pos = pos;
        self.queue = self.queue.iter().filter_map(|&id| map(id)).collect();
        self.current = self.current.and_then(map);
    }

    pub fn clear(&mut self) {
        self.context.clear();
        self.order.clear();
        self.pos = None;
        self.queue.clear();
        self.current = None;
        self.from_queue = false;
    }

    fn play_pos(&mut self) -> Option<TrackId> {
        let pos = self.pos?;
        self.current = Some(self.context[self.order[pos]]);
        self.from_queue = false;
        self.current
    }

    /// Fisher–Yates over `order[from..]`.
    fn shuffle_order_from(&mut self, from: usize) {
        for i in (from + 1..self.order.len()).rev() {
            let j = from + (self.random() % (i - from + 1) as u64) as usize;
            self.order.swap(i, j);
        }
    }

    /// New shuffled order for another round, never starting with `last`.
    fn reshuffle_avoiding(&mut self, last: Option<TrackId>) {
        self.order = (0..self.context.len()).collect();
        self.shuffle_order_from(0);
        let len = self.order.len();
        if len > 1 && last == Some(self.context[self.order[0]]) {
            let j = 1 + (self.random() % (len as u64 - 1)) as usize;
            self.order.swap(0, j);
        }
    }

    /// xorshift64: good enough for shuffling without pulling in `rand`.
    fn random(&mut self) -> u64 {
        let mut x = self.rng;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.rng = x;
        x
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn q() -> PlayQueue {
        PlayQueue::new(42)
    }

    #[test]
    fn remap_keeps_the_place_and_drops_songs_that_went() {
        let mut p = q();
        p.set_context(vec![0, 1, 2, 3], 1);
        p.add_to_queue(&[3, 2]);
        // A rescan renumbered the songs; song 2's file is gone.
        p.remap(&|id| match id {
            0 => Some(5),
            1 => Some(6),
            3 => Some(8),
            _ => None,
        });
        assert_eq!(p.current(), Some(6));
        assert_eq!(p.queue(), vec![8]);
        assert_eq!(p.next(), Some(8)); // the user queue first
        assert_eq!(p.next(), Some(8)); // then the context goes on after 6, without 2
        assert_eq!(p.previous(), Some(6));
        assert_eq!(p.previous(), Some(5));
        assert_eq!(p.next(), Some(6));
        assert_eq!(p.next(), Some(8));
        assert_eq!(p.next(), None);
    }

    #[test]
    fn set_context_plays_start_track() {
        let mut p = q();
        assert_eq!(p.set_context(vec![10, 11, 12], 1), Some(11));
        assert_eq!(p.current(), Some(11));
        assert_eq!(q().set_context(vec![1, 2], 5), None);
        assert_eq!(q().set_context(vec![], 0), None);
    }

    #[test]
    fn next_walks_in_order_stops_then_restarts() {
        let mut p = q();
        p.set_context(vec![0, 1, 2], 0);
        assert_eq!((p.next(), p.next(), p.next()), (Some(1), Some(2), None));
        assert_eq!(p.current(), None);
        assert_eq!(p.next(), Some(0));
    }

    #[test]
    fn repeat_all_wraps() {
        let mut p = q();
        p.set_repeat(Repeat::All);
        p.set_context(vec![0, 1, 2], 2);
        assert_eq!(p.next(), Some(0));
    }

    #[test]
    fn repeat_one_advance_replays_but_next_moves_and_wraps() {
        let mut p = q();
        p.set_repeat(Repeat::One);
        p.set_context(vec![0, 1, 2], 1);
        assert_eq!(p.advance(), Some(1));
        assert_eq!(p.next(), Some(2));
        assert_eq!(p.next(), Some(0));
    }

    #[test]
    fn advance_is_next_without_repeat_one() {
        let mut p = q();
        p.set_context(vec![0, 1], 0);
        assert_eq!(p.advance(), Some(1));
    }

    #[test]
    fn queue_plays_before_context_and_context_resumes() {
        let mut p = q();
        p.set_context(vec![0, 1, 2, 3], 0);
        p.add_to_queue(&[7, 8]);
        p.play_next(&[9]);
        assert_eq!(p.queue(), vec![9, 7, 8]);
        assert_eq!(p.next(), Some(9));
        assert!(p.is_from_queue());
        assert_eq!((p.next(), p.next()), (Some(7), Some(8)));
        assert_eq!(p.next(), Some(1));
        assert!(!p.is_from_queue());
    }

    #[test]
    fn play_next_keeps_given_order() {
        let mut p = q();
        p.add_to_queue(&[7]);
        p.play_next(&[5, 6]);
        assert_eq!(p.queue(), vec![5, 6, 7]);
    }

    #[test]
    fn set_context_keeps_user_queue() {
        let mut p = q();
        p.add_to_queue(&[9]);
        p.set_context(vec![0, 1], 0);
        assert_eq!(p.queue(), vec![9]);
    }

    #[test]
    fn previous_steps_back_restarts_at_start_and_leaves_queue() {
        let mut p = q();
        p.set_context(vec![0, 1, 2], 1);
        assert_eq!(p.previous(), Some(0));
        assert_eq!(p.previous(), Some(0)); // pos 0, repeat off → restart
        let mut p = q();
        p.set_context(vec![0, 1, 2], 1);
        p.add_to_queue(&[9]);
        assert_eq!(p.next(), Some(9));
        assert_eq!(p.previous(), Some(1));
    }

    #[test]
    fn previous_at_start_with_repeat_all_wraps() {
        let mut p = q();
        p.set_repeat(Repeat::All);
        p.set_context(vec![0, 1, 2], 0);
        assert_eq!(p.previous(), Some(2));
    }

    #[test]
    fn shuffle_starts_with_current_and_covers_all_once() {
        let mut p = q();
        p.set_shuffle(true);
        assert_eq!(p.set_context((0..20).collect(), 5), Some(5));
        let mut seen = vec![5];
        while let Some(t) = p.next() {
            seen.push(t);
        }
        seen.sort();
        assert_eq!(seen, (0..20).collect::<Vec<_>>());
    }

    #[test]
    fn toggling_shuffle_keeps_current() {
        let mut p = q();
        p.set_context((0..10).collect(), 3);
        p.next(); // current 4
        p.set_shuffle(true);
        assert_eq!(p.current(), Some(4));
        let up: Vec<_> = p.upcoming(100).iter().map(|u| u.track).collect();
        assert_eq!(up.len(), 9);
        assert!(!up.contains(&4));
        p.set_shuffle(false);
        assert_eq!(
            p.upcoming(100).iter().map(|u| u.track).collect::<Vec<_>>(),
            vec![5, 6, 7, 8, 9]
        );
    }

    #[test]
    fn reshuffle_on_wrap_never_repeats_last_track_first() {
        for seed in 0..50 {
            let mut p = PlayQueue::new(seed);
            p.set_shuffle(true);
            p.set_repeat(Repeat::All);
            p.set_context((0..5).collect(), 0);
            for _ in 0..4 {
                p.next();
            }
            let last = p.current();
            assert_ne!(p.next(), last, "seed {seed}");
        }
    }

    #[test]
    fn upcoming_has_order_indices_limit_and_wrap() {
        let mut p = q();
        p.set_context(vec![10, 11, 12, 13], 1);
        assert_eq!(
            p.upcoming(10),
            vec![
                UpNext { track: 12, order_index: 2 },
                UpNext { track: 13, order_index: 3 }
            ]
        );
        assert_eq!(p.upcoming(1).len(), 1);
        let mut p = q();
        p.set_repeat(Repeat::All);
        p.set_context(vec![10, 11, 12], 1);
        assert_eq!(
            p.upcoming(10).iter().map(|u| u.track).collect::<Vec<_>>(),
            vec![12, 10]
        );
    }

    #[test]
    fn jumps() {
        let mut p = q();
        p.set_context(vec![10, 11, 12, 13, 14], 0);
        p.add_to_queue(&[7, 8, 9]);
        assert_eq!(p.jump(Jump::Queue(1)), Some(8));
        assert_eq!(p.queue(), vec![9]);
        assert!(p.is_from_queue());
        assert_eq!(p.jump(Jump::Context(3)), Some(13));
        p.clear_queue();
        assert_eq!(p.next(), Some(14));
        assert_eq!(p.jump(Jump::Queue(3)), None);
        assert_eq!(p.jump(Jump::Context(99)), None);
        assert_eq!(p.current(), Some(14));
    }

    #[test]
    fn remove_and_clear_queue() {
        let mut p = q();
        p.add_to_queue(&[7, 8, 9]);
        assert_eq!(p.remove_from_queue(1), Some(8));
        assert_eq!(p.queue(), vec![7, 9]);
        assert_eq!(p.remove_from_queue(5), None);
        p.clear_queue();
        assert!(p.queue().is_empty());
    }

    #[test]
    fn stop_clears_current_only_and_clear_resets_all() {
        let mut p = q();
        p.set_context(vec![0, 1, 2], 1);
        p.add_to_queue(&[9]);
        p.stop();
        assert_eq!(p.current(), None);
        assert_eq!(p.queue(), vec![9]);
        p.clear_queue();
        assert_eq!(p.next(), Some(2));
        p.add_to_queue(&[9]);
        p.clear();
        assert_eq!(
            (p.current(), p.queue().len(), p.context_len(), p.next()),
            (None, 0, 0, None)
        );
    }
}
