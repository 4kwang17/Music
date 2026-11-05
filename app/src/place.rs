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
}
