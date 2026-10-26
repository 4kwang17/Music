//! CTC forced alignment: the best path of the known letters through the
//! model's per-frame log-probabilities, with a blank between letters and a
//! `*` (any sound) between lines and at both ends, so music between lines
//! is absorbed. Pure; tested on synthetic emissions.

/// Log-probabilities per frame (rows) and label (columns), row-major.
#[derive(Clone, Debug, PartialEq)]
pub struct Emissions {
    pub frames: usize,
    pub labels: usize,
    pub logp: Vec<f32>,
}

impl Emissions {
    fn at(&self, frame: usize, label: usize) -> f32 {
        self.logp[frame * self.labels + label]
    }
}

/// Where a line starts (its first letter's first frame), and how sure the
/// path is of its letters (mean log-probability). `None`: the line has no
/// letters, or the text couldn't be placed at all.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LineTime {
    pub frame: Option<usize>,
    pub confidence: f32,
}

/// The lines' letters (label indices) placed in `e`: `* line1 * line2 … *`,
/// with CTC blanks between tokens (needed between two equal letters) and `*`
/// free to repeat.
pub fn align(e: &Emissions, blank: usize, star: usize, lines: &[Vec<usize>]) -> Vec<LineTime> {
    let none = vec![LineTime { frame: None, confidence: f32::NEG_INFINITY }; lines.len()];
    // The tokens, each with the line it belongs to (None for `*`).
    let mut tokens: Vec<(usize, Option<usize>)> = vec![(star, None)];
    for (i, line) in lines.iter().enumerate() {
        if line.is_empty() {
            continue;
        }
        tokens.extend(line.iter().map(|&label| (label, Some(i))));
        tokens.push((star, None));
    }
    // States: blank, token 0, blank, token 1, …, blank.
    let states = 2 * tokens.len() + 1;
    let label_of = |s: usize| if s.is_multiple_of(2) { blank } else { tokens[s / 2].0 };
    let frames = e.frames;
    if frames == 0 || tokens.len() > frames {
        return none;
    }
    let mut back = vec![0u8; frames * states];
    let mut score = vec![f32::NEG_INFINITY; states];
    score[0] = e.at(0, blank);
    score[1] = e.at(0, label_of(1));
    let mut next = vec![f32::NEG_INFINITY; states];
    for t in 1..frames {
        for s in 0..states {
            let mut best = score[s];
            let mut step = 0u8;
            if s >= 1 && score[s - 1] > best {
                best = score[s - 1];
                step = 1;
            }
            // Skipping a blank: only between two different letters.
            if s >= 2 && s % 2 == 1 && label_of(s) != label_of(s - 2) && score[s - 2] > best {
                best = score[s - 2];
                step = 2;
            }
            next[s] = if best.is_finite() { best + e.at(t, label_of(s)) } else { f32::NEG_INFINITY };
            back[t * states + s] = step;
        }
        std::mem::swap(&mut score, &mut next);
    }
    // The path ends in the last blank or the last `*`.
    let mut s = if score[states - 1] >= score[states - 2] { states - 1 } else { states - 2 };
    if !score[s].is_finite() {
        return none;
    }
    let mut path = vec![0usize; frames];
    for t in (0..frames).rev() {
        path[t] = s;
        s -= back[t * states + s] as usize;
    }
    let mut times = none;
    let mut sums = vec![(0.0f32, 0usize); lines.len()];
    for (t, &s) in path.iter().enumerate() {
        if s % 2 == 0 {
            continue;
        }
        let (label, line) = tokens[s / 2];
        let Some(i) = line else { continue };
        times[i].frame.get_or_insert(t);
        sums[i].0 += e.at(t, label);
        sums[i].1 += 1;
    }
    for (time, (sum, count)) in times.iter_mut().zip(sums) {
        if count > 0 {
            time.confidence = sum / count as f32;
        }
    }
    times
}

/// Lines without a time take the next line's time (the last ones, the line before).
pub fn fill_untimed(times: &mut [LineTime]) {
    let mut next: Option<usize> = None;
    for time in times.iter_mut().rev() {
        match time.frame {
            Some(frame) => next = Some(frame),
            None => time.frame = next,
        }
    }
    let mut previous: Option<usize> = None;
    for time in times.iter_mut() {
        match time.frame {
            Some(frame) => previous = Some(frame),
            None => time.frame = previous,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BLANK: usize = 0;
    const STAR: usize = 4;

    /// Frames where blank is near-certain, `*` is −2, everything else −10,
    /// except `peaks` (frame, label), which are near-certain there.
    fn peaks(frames: usize, labels: usize, peaks: &[(usize, usize)]) -> Emissions {
        let mut logp = vec![-10.0f32; frames * labels];
        for t in 0..frames {
            logp[t * labels + BLANK] = -0.001;
            logp[t * labels + STAR] = -2.0;
        }
        for &(t, label) in peaks {
            logp[t * labels + BLANK] = -10.0;
            logp[t * labels + label] = -0.001;
        }
        Emissions { frames, labels, logp }
    }

    fn frames(times: &[LineTime]) -> Vec<Option<usize>> {
        times.iter().map(|t| t.frame).collect()
    }

    #[test]
    fn two_lines_with_music_between() {
        let e = peaks(60, 5, &[(10, 1), (12, 2), (50, 3)]);
        let times = align(&e, BLANK, STAR, &[vec![1, 2], vec![3]]);
        assert_eq!(frames(&times), [Some(10), Some(50)]);
        assert!(times.iter().all(|t| t.confidence > -1.0), "{times:?}");
    }

    #[test]
    fn untokened_lines_take_the_next_time() {
        let e = peaks(60, 5, &[(10, 1), (50, 3)]);
        let mut times = align(&e, BLANK, STAR, &[vec![1], vec![], vec![3]]);
        assert_eq!(frames(&times), [Some(10), None, Some(50)]);
        fill_untimed(&mut times);
        assert_eq!(frames(&times), [Some(10), Some(50), Some(50)]);
    }

    #[test]
    fn repeated_lines_increase() {
        let e = peaks(60, 5, &[(5, 1), (20, 1), (40, 1)]);
        let times = align(&e, BLANK, STAR, &[vec![1], vec![1], vec![1]]);
        assert_eq!(frames(&times), [Some(5), Some(20), Some(40)]);
    }

    #[test]
    fn extra_text_is_squeezed_not_out_of_range() {
        let e = peaks(30, 5, &[(5, 1)]);
        let times = align(&e, BLANK, STAR, &[vec![1], vec![2], vec![3]]);
        assert!(times.iter().all(|t| t.frame.is_some_and(|f| f < 30)), "{times:?}");
        assert!(times[1].confidence < -5.0 && times[2].confidence < -5.0, "{times:?}");
        assert!(times[0].confidence > -1.0, "{times:?}");
    }

    #[test]
    fn too_many_letters_for_the_frames() {
        let e = peaks(3, 5, &[]);
        let times = align(&e, BLANK, STAR, &[vec![1, 2, 3, 1, 2]]);
        assert_eq!(frames(&times), [None]);
    }
}
