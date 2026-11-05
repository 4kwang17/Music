//! The window's size and place, kept in settings.json between runs.

use music_backend::settings::WindowPlace;

pub const DEFAULT_SIZE: [f32; 2] = [1180.0, 760.0];
pub const MIN_SIZE: [f32; 2] = [820.0, 520.0];

/// Where the window opens: the size kept (never below the minimum), else the default, and
/// its position when one was kept.
pub fn opening(place: Option<WindowPlace>) -> ([f32; 2], Option<[f32; 2]>) {
    match place {
        None => (DEFAULT_SIZE, None),
        Some(p) => {
            let size = [p.width.max(MIN_SIZE[0]), p.height.max(MIN_SIZE[1])];
            let position = p.x.zip(p.y).map(|(x, y)| [x, y]);
            (size, position)
        }
    }
}

/// Whether a window at `position` with `size` shows enough of itself on a monitor of
/// `monitor` size (its top-left at 0,0) to be found and dragged: 120 × 40 points of it.
pub fn reachable(position: [f32; 2], size: [f32; 2], monitor: [f32; 2]) -> bool {
    let overlap = |start: f32, length: f32, screen: f32| (start + length).min(screen) - start.max(0.0);
    overlap(position[0], size[0], monitor[0]) >= 120.0 && overlap(position[1], size[1], monitor[1]) >= 40.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_window_opens_where_it_was_never_too_small() {
        assert_eq!(opening(None), (DEFAULT_SIZE, None));
        let kept = WindowPlace { width: 1000.0, height: 700.0, x: Some(30.0), y: Some(40.0) };
        assert_eq!(opening(Some(kept)), ([1000.0, 700.0], Some([30.0, 40.0])));
        let tiny = WindowPlace { width: 100.0, height: 50.0, x: None, y: None };
        assert_eq!(opening(Some(tiny)), (MIN_SIZE, None));
        let half = WindowPlace { width: 900.0, height: 600.0, x: Some(5.0), y: None };
        assert_eq!(opening(Some(half)), ([900.0, 600.0], None), "a position needs both coordinates");
    }

    #[test]
    fn a_window_left_on_a_monitor_now_gone_is_out_of_reach() {
        let monitor = [1920.0, 1080.0];
        assert!(reachable([100.0, 100.0], [1000.0, 700.0], monitor));
        assert!(reachable([-800.0, 100.0], [1000.0, 700.0], monitor), "mostly off the left edge, 200 points still showing");
        assert!(!reachable([2500.0, 100.0], [1000.0, 700.0], monitor), "on a second monitor that's gone");
        assert!(!reachable([100.0, 1070.0], [1000.0, 700.0], monitor), "only 10 points showing at the bottom");
        assert!(!reachable([-1200.0, 100.0], [1000.0, 700.0], monitor), "a monitor on the left that's gone");
    }
}
