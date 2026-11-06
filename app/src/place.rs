//! The window's size and place, kept in settings.json between runs.

use music_backend::settings::WindowPlace;

pub const DEFAULT_SIZE: [f32; 2] = [1180.0, 760.0];
pub const MIN_SIZE: [f32; 2] = [820.0, 520.0];

/// Where the window opens: the size kept (never below the minimum), else the default, its
/// position when one was kept, and whether it was maximized.
pub fn opening(place: Option<WindowPlace>) -> ([f32; 2], Option<[f32; 2]>, bool) {
    match place {
        None => (DEFAULT_SIZE, None, false),
        Some(p) => {
            let size = [p.width.max(MIN_SIZE[0]), p.height.max(MIN_SIZE[1])];
            let position = p.x.zip(p.y).map(|(x, y)| [x, y]);
            (size, position, p.maximized)
        }
    }
}

/// The place to keep after a frame: the window as it is (`now`; the last place when there's no
/// size this frame), or while it's maximized the place it had before, where it goes back to,
/// marked maximized (tauri-plugin-window-state kept the same).
pub fn kept(before: Option<WindowPlace>, now: Option<WindowPlace>, maximized: bool) -> Option<WindowPlace> {
    if maximized {
        before.or(now).map(|p| WindowPlace { maximized: true, ..p })
    } else {
        now.or(before)
    }
}

/// A rectangle in physical pixels: x, y, width, height.
pub type Area = [f32; 4];

/// Whether a window covering `window` shows enough of itself on one of `monitors` to be found and
/// dragged: `min_w` × `min_h` pixels of it on the same monitor.
pub fn reachable(window: Area, monitors: &[Area], min_w: f32, min_h: f32) -> bool {
    let overlap = |start: f32, length: f32, screen_start: f32, screen: f32| (start + length).min(screen_start + screen) - start.max(screen_start);
    monitors.is_empty()
        || monitors.iter().any(|m| overlap(window[0], window[2], m[0], m[2]) >= min_w && overlap(window[1], window[3], m[1], m[3]) >= min_h)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_window_opens_where_it_was_never_too_small() {
        assert_eq!(opening(None), (DEFAULT_SIZE, None, false));
        let kept = WindowPlace { width: 1000.0, height: 700.0, x: Some(30.0), y: Some(40.0), maximized: false };
        assert_eq!(opening(Some(kept)), ([1000.0, 700.0], Some([30.0, 40.0]), false));
        let tiny = WindowPlace { width: 100.0, height: 50.0, x: None, y: None, maximized: false };
        assert_eq!(opening(Some(tiny)), (MIN_SIZE, None, false));
        let half = WindowPlace { width: 900.0, height: 600.0, x: Some(5.0), y: None, maximized: false };
        assert_eq!(opening(Some(half)), ([900.0, 600.0], None, false), "a position needs both coordinates");
        let big = WindowPlace { maximized: true, ..kept };
        assert_eq!(opening(Some(big)), ([1000.0, 700.0], Some([30.0, 40.0]), true), "maximized, over the place it goes back to");
    }

    #[test]
    fn a_maximized_window_keeps_the_place_it_goes_back_to() {
        let place = |width: f32, x: f32| Some(WindowPlace { width, height: 600.0, x: Some(x), y: Some(10.0), maximized: false });
        let normal = place(900.0, 40.0);
        let screen = place(1920.0, 0.0);
        assert_eq!(kept(None, normal, false), normal, "as it is");
        let maximized = kept(normal, screen, true);
        assert_eq!(maximized, Some(WindowPlace { maximized: true, ..normal.unwrap() }), "the size before, marked maximized");
        assert_eq!(kept(maximized, screen, true), maximized, "and kept while it stays so");
        assert_eq!(kept(maximized, normal, false), normal, "back to normal: as it is again");
        assert_eq!(kept(None, screen, true), Some(WindowPlace { maximized: true, ..screen.unwrap() }), "maximized from the first frame: its size is all there is");
        assert_eq!(kept(normal, None, false), normal, "no size this frame (minimized): the last one");
    }

    #[test]
    fn a_window_left_on_a_monitor_now_gone_is_out_of_reach() {
        let primary = [0.0, 0.0, 1920.0, 1080.0];
        let second = [1920.0, 0.0, 2560.0, 1440.0];
        let left = [-1920.0, 0.0, 1920.0, 1080.0];
        let window = |x: f32, y: f32| [x, y, 1000.0, 700.0];
        let ok = |area, monitors: &[Area]| reachable(area, monitors, 120.0, 40.0);
        assert!(ok(window(100.0, 100.0), &[primary]));
        assert!(ok(window(-800.0, 100.0), &[primary]), "mostly off the left edge, 200 px still showing");
        assert!(ok(window(2500.0, 100.0), &[primary, second]), "on a second monitor that's there");
        assert!(!ok(window(2500.0, 100.0), &[primary]), "on a second monitor that's gone");
        assert!(ok(window(-1500.0, 100.0), &[left, primary]), "on a monitor to the left that's there");
        assert!(!ok(window(-1500.0, 100.0), &[primary]), "on a monitor to the left that's gone");
        assert!(!ok(window(100.0, 1070.0), &[primary]), "only 10 px showing at the bottom");
        assert!(ok(window(100.0, 100.0), &[]), "no monitors known: leave it");
    }
}
