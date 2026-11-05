//! Tap to sync (Find lyrics… → Sync…, sync.js): each lyrics line gets the
//! time the person taps as it starts, and the taps make an LRC.

use crate::api::lyrics::LyricsDto;

/// Re-tapping starts the song this long before the line above.
const LEAD_MS: u64 = 3000;

/// A line to time, with its time once it has one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SyncLine {
    pub text: String,
    pub at_ms: Option<u64>,
}

/// "0:42.15": minutes, seconds and hundredths.
pub fn format_stamp(ms: u64) -> String {
    let hundredths = (ms as f64 / 10.0).round() as u64;
    format!("{}:{:02}.{:02}", hundredths / 6000, hundredths % 6000 / 100, hundredths % 100)
}

/// "[00:42.15]": an LRC time stamp, minutes padded to two digits.
fn lrc_stamp(ms: u64) -> String {
    let stamp = format_stamp(ms);
    let (minutes, rest) = stamp.split_once(':').expect("format_stamp has a colon");
    format!("[{minutes:0>2}:{rest}]")
}

/// `[mm:ss]`, `[mm:ss.xx]` or `[mm:ss:xx]` at the start of `line`, as parse_lrc
/// (core/src/lyrics.rs) reads them: its time and its length in bytes.
fn stamp_at(line: &str) -> Option<(u64, usize)> {
    let inner_end = line.strip_prefix('[')?.find(']')? + 1;
    let inner = &line[1..inner_end];
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    let (minutes, rest) = inner.split_once(':')?;
    let (seconds, fraction) = match rest.find(['.', ':']) {
        Some(at) => (&rest[..at], Some(&rest[at + 1..])),
        None => (rest, None),
    };
    if !digits(minutes) || !digits(seconds) || fraction.is_some_and(|f| !digits(f)) {
        return None;
    }
    let fraction_ms = fraction.map_or(0, |f| (format!("0.{f}").parse::<f64>().unwrap_or(0.0) * 1000.0).round() as u64);
    let ms = minutes.parse::<u64>().ok()? * 60_000 + seconds.parse::<u64>().ok()? * 1000 + fraction_ms;
    Some((ms, inner_end + 1))
}

/// `[offset:+500]`: every time is that many ms earlier.
fn offset_of(line: &str) -> Option<i64> {
    let inner = line.strip_prefix('[')?.strip_suffix(']')?;
    let (name, value) = inner.split_once(':')?;
    if !name.eq_ignore_ascii_case("offset") {
        return None;
    }
    let value = value.trim();
    value.strip_prefix('+').unwrap_or(value).parse().ok()
}

/// A line that is only a bracket: a tag (`[ar:…]`) or a section header (`[Chorus]`), not sung.
fn bracketed(line: &str) -> bool {
    line.len() >= 2 && line.starts_with('[') && line.ends_with(']') && !line[1..line.len() - 1].contains(']')
}

/// Lines to time from text: blank lines, tags and section headers dropped, a
/// line's first time stamp kept (with the offset applied).
pub fn from_text(text: &str) -> Vec<SyncLine> {
    let rows: Vec<&str> = text.lines().map(str::trim).collect();
    let shift = rows.iter().find_map(|row| offset_of(row)).unwrap_or(0);
    let mut lines = Vec::new();
    for row in rows {
        if row.is_empty() || (bracketed(row) && stamp_at(row).is_none()) {
            continue;
        }
        let mut rest = row;
        let mut at_ms = None;
        while let Some((ms, len)) = stamp_at(rest) {
            at_ms.get_or_insert((ms as i64 - shift).max(0) as u64);
            rest = rest[len..].trim_start();
        }
        if !rest.is_empty() && !bracketed(rest) {
            lines.push(SyncLine { text: rest.to_string(), at_ms });
        }
    }
    lines
}

/// Lines to time from a song's lyrics: synced keep their times, plain have none.
pub fn from_lyrics(dto: &LyricsDto) -> Vec<SyncLine> {
    match dto.state {
        "synced" => dto.lines.iter().filter(|l| !l.text.trim().is_empty()).map(|l| SyncLine { text: l.text.trim().to_string(), at_ms: Some(l.at_ms) }).collect(),
        "plain" => from_text(&dto.text).into_iter().map(|l| SyncLine { at_ms: None, ..l }).collect(),
        _ => Vec::new(),
    }
}

/// The taps on a song's lines: which line is next, and the LRC they make.
pub struct Sync {
    lines: Vec<SyncLine>,
    next: usize,
}

impl Sync {
    pub fn new(lines: Vec<SyncLine>) -> Sync {
        let next = lines.iter().position(|l| l.at_ms.is_none()).unwrap_or(0);
        Sync { lines, next }
    }

    pub fn lines(&self) -> &[SyncLine] {
        &self.lines
    }

    pub fn next(&self) -> usize {
        self.next
    }

    /// The next line starts at `ms`; lines that would now be out of order lose their time.
    pub fn tap(&mut self, ms: u64) {
        let next = self.next;
        if next >= self.lines.len() {
            return;
        }
        self.lines[next].at_ms = Some(ms);
        for (i, line) in self.lines.iter_mut().enumerate() {
            let out_of_order = match line.at_ms {
                Some(at) if i < next => at > ms,
                Some(at) if i > next => at < ms,
                _ => false,
            };
            if out_of_order {
                line.at_ms = None;
            }
        }
        self.next += 1;
    }

    /// The line before next loses its time and is next again.
    pub fn undo(&mut self) {
        if self.next == 0 {
            return;
        }
        self.next -= 1;
        self.lines[self.next].at_ms = None;
    }

    /// Tap on from this line; it and later lines keep their times until tapped again.
    pub fn retap_from(&mut self, index: usize) {
        self.next = index.min(self.lines.len().saturating_sub(1));
    }

    pub fn complete(&self) -> bool {
        let times: Option<Vec<u64>> = self.lines.iter().map(|l| l.at_ms).collect();
        times.is_some_and(|t| !t.is_empty() && t.windows(2).all(|w| w[1] >= w[0]))
    }

    /// Where the song should play from: a little before the closest timed line above next.
    pub fn start_ms(&self) -> u64 {
        let above = &self.lines[..self.next.min(self.lines.len())];
        above.iter().rev().find_map(|l| l.at_ms).map_or(0, |at| at.saturating_sub(LEAD_MS))
    }

    pub fn lrc(&self) -> String {
        self.lines.iter().map(|l| format!("{}{}", lrc_stamp(l.at_ms.unwrap_or(0)), l.text)).collect::<Vec<_>>().join("\n")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::lyrics::LineDto;

    fn line(text: &str, at_ms: Option<u64>) -> SyncLine {
        SyncLine { text: text.into(), at_ms }
    }

    fn times(s: &Sync) -> Vec<Option<u64>> {
        s.lines().iter().map(|l| l.at_ms).collect()
    }

    fn dto(state: &'static str, lines: Vec<LineDto>, text: &str) -> LyricsDto {
        LyricsDto { track_id: 0, state, lines, text: text.into(), source: None }
    }

    #[test]
    fn from_text_drops_blank_lines_and_tags_keeps_times() {
        let lines = from_text("[ar:Yorushika]\n[00:05.00]One\n\n  Two  \n[01:02.50]Three\n");
        assert_eq!(lines, vec![line("One", Some(5000)), line("Two", None), line("Three", Some(62500))]);
    }

    #[test]
    fn from_lyrics_keeps_synced_times_and_order() {
        let synced = vec![
            LineDto { at_ms: 1000, text: "a".into() },
            LineDto { at_ms: 1000, text: "b".into() },
            LineDto { at_ms: 3000, text: String::new() },
        ];
        assert_eq!(from_lyrics(&dto("synced", synced, "")), vec![line("a", Some(1000)), line("b", Some(1000))]);
        assert_eq!(from_lyrics(&dto("plain", vec![], "x\n\ny")), vec![line("x", None), line("y", None)]);
        assert_eq!(from_lyrics(&dto("none", vec![], "")), vec![]);
    }

    #[test]
    fn taps_time_the_next_line_in_order() {
        let mut s = Sync::new(from_text("a\nb\nc"));
        assert_eq!(s.next(), 0);
        assert_eq!(s.start_ms(), 0);
        s.tap(1000);
        s.tap(4000);
        assert_eq!(s.next(), 2);
        assert!(!s.complete());
        s.tap(9000);
        assert!(s.complete());
        s.tap(12000); // after the last line: nothing
        assert_eq!(times(&s), vec![Some(1000), Some(4000), Some(9000)]);
    }

    #[test]
    fn undo_clears_the_line_before_next_at_the_start_it_does_nothing() {
        let mut s = Sync::new(from_text("a\nb"));
        s.undo();
        assert_eq!(s.next(), 0);
        s.tap(1000);
        s.undo();
        assert_eq!(s.next(), 0);
        assert_eq!(s.lines()[0].at_ms, None);
    }

    #[test]
    fn retap_from_keeps_later_times_until_they_are_tapped_again() {
        let mut s = Sync::new(from_text("[00:01.00]a\n[00:05.00]b\n[00:09.00]c"));
        assert_eq!(s.next(), 0, "all timed: next is the first line");
        s.retap_from(1);
        assert_eq!(s.next(), 1);
        assert_eq!(s.start_ms(), 0, "3 s before 0:01 is clamped to 0");
        assert_eq!(times(&s), vec![Some(1000), Some(5000), Some(9000)]);
        s.tap(6000);
        assert_eq!(times(&s), vec![Some(1000), Some(6000), Some(9000)]);
        assert_eq!(s.next(), 2);
        assert_eq!(s.start_ms(), 3000);
    }

    #[test]
    fn a_backwards_tap_clears_later_earlier_lines() {
        let mut s = Sync::new(from_text("[00:01.00]a\n[00:05.00]b\n[00:09.00]c\n[00:20.00]d"));
        s.retap_from(1);
        s.tap(12000); // later than c's 9 s: c loses its time, d keeps 20 s
        assert_eq!(times(&s), vec![Some(1000), Some(12000), None, Some(20000)]);
        assert!(!s.complete());
        assert_eq!(s.next(), 2);
    }

    #[test]
    fn lrc_formats_minutes_and_hundredths() {
        let s = Sync::new(vec![line("a", Some(5004)), line("b", Some(61 * 60000))]);
        assert_eq!(s.lrc(), "[00:05.00]a\n[61:00.00]b");
        assert_eq!(format_stamp(42150), "0:42.15");
        assert_eq!(format_stamp(5005), "0:05.01");
    }

    #[test]
    fn start_ms_opens_a_text_with_some_times_at_the_first_untimed_line() {
        let s = Sync::new(from_text("[00:10.00]a\nb\nc"));
        assert_eq!(s.next(), 1);
        assert_eq!(s.start_ms(), 7000);
    }

    #[test]
    fn a_tap_earlier_than_a_line_above_clears_it_so_times_never_go_backwards() {
        let mut s = Sync::new(from_text("[00:10.00]a\n[00:20.00]b\n[00:30.00]c\n[00:40.00]d"));
        s.retap_from(2);
        s.tap(18000); // the song starts 3 s before b's 20 s: c lands before b
        assert_eq!(times(&s), vec![Some(10000), None, Some(18000), Some(40000)]);
        assert!(!s.complete());
    }

    #[test]
    fn from_text_drops_section_headers_reads_colon_stamps_and_applies_the_offset() {
        let lines = from_text("[Verse 1]\n[offset:+500]\n[00:05:00]a\n[Chorus]\n[00:10.5]b\n(echo)");
        assert_eq!(lines, vec![line("a", Some(4500)), line("b", Some(10000)), line("(echo)", None)]);
    }
}
