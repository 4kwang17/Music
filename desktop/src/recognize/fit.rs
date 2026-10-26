//! Fitting a recognized song's lyrics to the file: rips are often cut or sped
//! up, and the recognized snippets say by how much.

use music_core::lyrics::{LyricLine, Lyrics};

use crate::lyrics::without_times;

/// How far a pair may be from the fitted line, in seconds.
const TOLERANCE_S: f64 = 0.5;
/// The speed changes a fit may have.
const SPEED: (f64, f64) = (0.85, 1.15);
/// Two pairs alone (another pair matched elsewhere, e.g. a repeated chorus)
/// count only at the original's speed, within this much.
const TWO_PAIR_SPEED: f64 = 0.02;

/// `original = a·file + b` by least squares.
fn line(pairs: &[(f64, f64)]) -> Option<(f64, f64)> {
    let n = pairs.len() as f64;
    let (mx, my) = (pairs.iter().map(|p| p.0).sum::<f64>() / n, pairs.iter().map(|p| p.1).sum::<f64>() / n);
    let sxx: f64 = pairs.iter().map(|(x, _)| (x - mx).powi(2)).sum();
    if pairs.len() < 2 || sxx <= 0.0 {
        return None;
    }
    let a = pairs.iter().map(|(x, y)| (x - mx) * (y - my)).sum::<f64>() / sxx;
    Some((a, my - a * mx))
}

fn holds(pairs: &[(f64, f64)], (a, b): (f64, f64)) -> bool {
    (SPEED.0..=SPEED.1).contains(&a) && pairs.iter().all(|(x, y)| (a * x + b - y).abs() <= TOLERANCE_S)
}

/// How the file's `(file s, original s)` pairs map one time to the other:
/// every pair on one line at a plausible speed; failing that, with three or
/// more pairs, the only way of leaving one pair out (one that matched
/// elsewhere in the original) that puts the rest on a line. Two pairs left
/// must be at the original's speed.
pub fn fit(pairs: &[(f64, f64)]) -> Option<(f64, f64)> {
    let fits = |pairs: &[(f64, f64)]| {
        line(pairs).filter(|&f| holds(pairs, f) && (pairs.len() > 2 || (f.0 - 1.0).abs() <= TWO_PAIR_SPEED))
    };
    if let Some(found) = line(pairs).filter(|&f| holds(pairs, f)) {
        return Some(found);
    }
    if pairs.len() < 3 {
        return None;
    }
    let without_one: Vec<(f64, f64)> = (0..pairs.len())
        .filter_map(|left_out| {
            let rest: Vec<(f64, f64)> = pairs.iter().enumerate().filter(|(i, _)| *i != left_out).map(|(_, p)| *p).collect();
            fits(&rest)
        })
        .collect();
    match without_one.as_slice() {
        [one] => Some(*one),
        _ => None,
    }
}

/// The recognized song's lyrics on the file's clock: synced lines moved by
/// the fit (those before the file's start or after its end dropped), or the
/// words alone when there's no fit.
pub fn to_file(lyrics: Lyrics, fit: Option<(f64, f64)>, length_ms: Option<u64>) -> Lyrics {
    let (Lyrics::Synced { lines }, Some((a, b))) = (&lyrics, fit) else { return without_times(lyrics) };
    let lines: Vec<LyricLine> = lines
        .iter()
        .filter_map(|l| {
            let at = ((l.at_ms as f64 / 1000.0 - b) / a * 1000.0).round();
            (at >= 0.0 && length_ms.is_none_or(|len| at <= len as f64)).then(|| LyricLine { at_ms: at as u64, text: l.text.clone() })
        })
        .collect();
    if lines.is_empty() {
        return without_times(lyrics);
    }
    Lyrics::Synced { lines }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn synced(times_s: &[f64]) -> Lyrics {
        Lyrics::Synced { lines: times_s.iter().map(|t| LyricLine { at_ms: (t * 1000.0) as u64, text: format!("at {t}") }).collect() }
    }

    #[test]
    fn a_sped_up_rip() {
        let (a, b) = fit(&[(10.0, 11.0), (50.0, 55.0), (90.0, 99.0)]).unwrap();
        assert!((a - 1.1).abs() < 1e-9 && b.abs() < 1e-9, "{a} {b}");
        let Lyrics::Synced { lines } = to_file(synced(&[22.0]), Some((a, b)), None) else { panic!() };
        assert_eq!(lines[0].at_ms, 20_000);
    }

    #[test]
    fn a_cut_rip_is_shifted() {
        let pairs = [(40.638375, 32.953554687), (86.27675, 78.587140625), (131.915125, 124.231398437)];
        let (a, b) = fit(&pairs).unwrap();
        assert!((a - 1.0).abs() < 0.001 && (b + 7.69).abs() < 0.01, "{a} {b}");
    }

    #[test]
    fn one_pair_is_not_enough() {
        assert_eq!(fit(&[(10.0, 10.0)]), None);
        assert_eq!(fit(&[]), None);
    }

    #[test]
    fn a_pair_off_the_line() {
        assert_eq!(fit(&[(10.0, 10.0), (50.0, 50.0)]).map(|_| ()), Some(()));
        assert_eq!(fit(&[(10.0, 10.0), (50.0, 80.0)]), None, "two pairs alone must hold at a plausible speed");
        assert_eq!(fit(&[(10.0, 10.0), (50.0, 50.0), (90.0, 120.0), (130.0, 15.0)]), None, "no single agreeing two");
    }

    #[test]
    fn a_repeated_chorus_is_left_out() {
        // The middle snippet matched the same chorus earlier in the original.
        let pairs = [(50.008375, 49.834503906), (105.01675, 35.836789062), (160.025125, 159.851359375)];
        let (a, b) = fit(&pairs).unwrap();
        assert!((a - 1.0).abs() < 0.001 && (b + 0.17).abs() < 0.01, "{a} {b}");
    }

    #[test]
    fn lines_outside_the_file_are_dropped() {
        let Lyrics::Synced { lines } = to_file(synced(&[5.0, 20.0, 200.0]), Some((1.0, 10.0)), Some(150_000)) else { panic!() };
        assert_eq!(lines.iter().map(|l| l.at_ms).collect::<Vec<_>>(), vec![10_000]);
    }

    #[test]
    fn no_line_in_the_file_gives_plain() {
        assert_eq!(to_file(synced(&[300.0]), Some((1.0, 0.0)), Some(100_000)), Lyrics::Plain { text: "at 300".into() });
    }

    #[test]
    fn no_fit_gives_plain() {
        assert_eq!(to_file(synced(&[1.0, 2.0]), None, None), Lyrics::Plain { text: "at 1\nat 2".into() });
        assert_eq!(to_file(Lyrics::Plain { text: "w".into() }, Some((1.0, 0.0)), None), Lyrics::Plain { text: "w".into() });
    }
}
