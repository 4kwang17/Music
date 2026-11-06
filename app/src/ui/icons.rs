//! The web UI's line icons (index.html's sprite), drawn as shapes on its
//! 24-unit grid, so no system font has to have them.

use eframe::egui::{self, Color32, Pos2, Rect, Shape, Stroke, pos2};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(not(test), allow(dead_code))] // Collapse and More: phase 4
pub enum Icon {
    Folder,
    Refresh,
    Settings,
    Play,
    Pause,
    Previous,
    Next,
    Shuffle,
    Repeat,
    RepeatOne,
    Volume,
    Mute,
    Note,
    Expand,
    Collapse,
    Close,
    More,
    TabSongs,
    TabAlbums,
    TabArtists,
    TabGenres,
    TabPlaylists,
    Back,
}

impl Icon {
    #[cfg(test)]
    pub const ALL: [Icon; 23] = [
        Icon::Folder,
        Icon::Refresh,
        Icon::Settings,
        Icon::Play,
        Icon::Pause,
        Icon::Previous,
        Icon::Next,
        Icon::Shuffle,
        Icon::Repeat,
        Icon::RepeatOne,
        Icon::Volume,
        Icon::Mute,
        Icon::Note,
        Icon::Expand,
        Icon::Collapse,
        Icon::Close,
        Icon::More,
        Icon::TabSongs,
        Icon::TabAlbums,
        Icon::TabArtists,
        Icon::TabGenres,
        Icon::TabPlaylists,
        Icon::Back,
    ];
}

/// The icon's shapes, scaled into `rect` (a square), in `color`.
pub fn shapes(icon: Icon, rect: Rect, color: Color32) -> Vec<Shape> {
    let k = rect.width() / 24.0;
    let at = |x: f32, y: f32| pos2(rect.min.x + x * k, rect.min.y + y * k);
    let stroke = Stroke::new(1.8 * k, color);
    let line = |points: &[(f32, f32)]| Shape::line(points.iter().map(|&(x, y)| at(x, y)).collect(), stroke);
    let closed = |points: &[(f32, f32)]| Shape::closed_line(points.iter().map(|&(x, y)| at(x, y)).collect(), stroke);
    let fill = |points: &[(f32, f32)]| Shape::convex_polygon(points.iter().map(|&(x, y)| at(x, y)).collect(), color, Stroke::NONE);
    // A quarter-circle-ish corner from `from` to `to` bending around `corner`.
    let arc = |from: (f32, f32), corner: (f32, f32), to: (f32, f32)| -> Vec<(f32, f32)> {
        (0..=6)
            .map(|i| {
                let t = i as f32 / 6.0;
                let (u, v) = (1.0 - t, t);
                (u * u * from.0 + 2.0 * u * v * corner.0 + v * v * to.0, u * u * from.1 + 2.0 * u * v * corner.1 + v * v * to.1)
            })
            .collect()
    };
    match icon {
        Icon::Folder => vec![closed(&[(3.5, 7.5), (5.5, 5.5), (9.5, 5.5), (11.5, 7.7), (18.5, 7.7), (20.5, 9.7), (20.5, 17.0), (18.5, 19.0), (5.5, 19.0), (3.5, 17.0)])],
        // Two arcs of a circle (7.5 round the middle), each ending in an arrowhead (i-refresh).
        Icon::Refresh => {
            let round = |center: (f32, f32), from: f32, to: f32| -> Vec<(f32, f32)> {
                (0..=12)
                    .map(|i| {
                        let angle = (from + (to - from) * i as f32 / 12.0).to_radians();
                        (center.0 + 7.5 * angle.cos(), center.1 + 7.5 * angle.sin())
                    })
                    .collect()
            };
            let mut top = round((12.06, 11.98), -7.48, -141.43);
            top.push((4.5, 9.0));
            let mut bottom = round((11.94, 12.02), 172.52, 38.57);
            bottom.push((19.5, 15.0));
            vec![line(&top), line(&[(4.5, 5.0), (4.5, 9.0), (8.5, 9.0)]), line(&bottom), line(&[(19.5, 19.0), (19.5, 15.0), (15.5, 15.0)])]
        }
        Icon::Settings => {
            let center = at(12.0, 12.0);
            let teeth: Vec<Pos2> = (0..16)
                .map(|i| {
                    let angle = i as f32 / 16.0 * std::f32::consts::TAU;
                    let r = if i % 2 == 0 { 8.6 } else { 6.6 } * k;
                    center + egui::vec2(angle.cos(), angle.sin()) * r
                })
                .collect();
            vec![Shape::closed_line(teeth, stroke), Shape::circle_stroke(center, 3.0 * k, stroke)]
        }
        Icon::Play => vec![fill(&[(8.0, 4.8), (20.4, 12.0), (8.0, 19.2)])],
        Icon::Pause => vec![
            Shape::rect_filled(Rect::from_min_max(at(6.5, 5.0), at(10.5, 19.0)), 1.2 * k, color),
            Shape::rect_filled(Rect::from_min_max(at(13.5, 5.0), at(17.5, 19.0)), 1.2 * k, color),
        ],
        Icon::Previous => vec![line(&[(6.0, 5.5), (6.0, 18.5)]), fill(&[(18.5, 5.4), (18.5, 18.6), (8.2, 12.0)])],
        Icon::Next => vec![line(&[(18.0, 5.5), (18.0, 18.5)]), fill(&[(5.5, 5.4), (15.8, 12.0), (5.5, 18.6)])],
        Icon::Shuffle => vec![
            line(&[(3.5, 7.0), (7.0, 7.0), (10.0, 9.0), (14.0, 15.0), (17.0, 17.0), (20.0, 17.0)]),
            line(&[(3.5, 17.0), (7.0, 17.0), (10.0, 15.0), (14.0, 9.0), (17.0, 7.0), (20.0, 7.0)]),
            line(&[(17.5, 4.0), (20.5, 7.0), (17.5, 10.0)]),
            line(&[(17.5, 14.0), (20.5, 17.0), (17.5, 20.0)]),
        ],
        Icon::Repeat | Icon::RepeatOne => {
            let mut top = arc((4.5, 11.0), (4.5, 6.5), (7.5, 6.5));
            top.push((19.5, 6.5));
            let mut bottom = arc((19.5, 13.0), (19.5, 17.5), (16.5, 17.5));
            bottom.push((4.5, 17.5));
            let mut shapes = vec![line(&top), line(&[(16.5, 3.5), (19.5, 6.5), (16.5, 9.5)]), line(&bottom), line(&[(7.5, 20.5), (4.5, 17.5), (7.5, 14.5)])];
            if icon == Icon::RepeatOne {
                shapes.push(line(&[(11.0, 10.8), (12.5, 9.8), (12.5, 14.4)]));
            }
            shapes
        }
        Icon::Note | Icon::TabSongs => vec![
            line(&[(9.0, 17.5), (9.0, 7.0), (19.0, 5.0), (19.0, 15.5)]),
            Shape::circle_stroke(at(6.8, 17.5), 2.2 * k, stroke),
            Shape::circle_stroke(at(16.8, 15.5), 2.2 * k, stroke),
        ],
        Icon::Expand => vec![line(&[(14.0, 5.0), (19.0, 5.0), (19.0, 10.0)]), line(&[(10.0, 19.0), (5.0, 19.0), (5.0, 14.0)]), line(&[(19.0, 5.0), (13.0, 11.0)]), line(&[(5.0, 19.0), (11.0, 13.0)])],
        Icon::Collapse => vec![line(&[(5.0, 14.0), (10.0, 14.0), (10.0, 19.0)]), line(&[(19.0, 10.0), (14.0, 10.0), (14.0, 5.0)]), line(&[(10.0, 14.0), (4.0, 20.0)]), line(&[(14.0, 10.0), (20.0, 4.0)])],
        Icon::Back => vec![line(&[(14.5, 6.0), (8.5, 12.0), (14.5, 18.0)])],
        Icon::Close => vec![line(&[(7.0, 7.0), (17.0, 17.0)]), line(&[(17.0, 7.0), (7.0, 17.0)])],
        Icon::More => [5.5, 12.0, 18.5].iter().map(|&x| Shape::circle_filled(at(x, 12.0), 1.6 * k, color)).collect(),
        Icon::TabAlbums => vec![
            Shape::rect_stroke(Rect::from_min_max(at(3.5, 3.5), at(20.5, 20.5)), 3.0 * k, stroke, egui::StrokeKind::Middle),
            Shape::circle_stroke(at(12.0, 12.0), 3.5 * k, stroke),
        ],
        Icon::TabArtists => vec![Shape::circle_stroke(at(12.0, 8.5), 4.0 * k, stroke), line(&arc((4.5, 20.0), (12.0, 7.5), (19.5, 20.0)))],
        Icon::TabGenres => vec![closed(&[(3.5, 12.5), (3.5, 4.5), (4.5, 3.5), (12.5, 3.5), (20.5, 11.5), (11.5, 20.5)]), Shape::circle_stroke(at(8.0, 8.0), 1.5 * k, stroke)],
        Icon::TabPlaylists => vec![
            line(&[(4.0, 6.5), (15.0, 6.5)]),
            line(&[(4.0, 11.5), (15.0, 11.5)]),
            line(&[(4.0, 16.5), (11.0, 16.5)]),
            line(&[(18.0, 9.0), (18.0, 17.0)]),
            Shape::circle_stroke(at(16.3, 17.3), 1.8 * k, stroke),
        ],
        Icon::Volume | Icon::Mute => {
            let mut shapes = vec![closed(&[(4.0, 9.5), (7.5, 9.5), (12.0, 5.5), (12.0, 18.5), (7.5, 14.5), (4.0, 14.5)])];
            if icon == Icon::Volume {
                shapes.push(line(&arc((15.5, 9.0), (18.2, 12.0), (15.5, 15.0))));
                shapes.push(line(&arc((18.0, 6.5), (22.0, 12.0), (18.0, 17.5))));
            } else {
                shapes.push(line(&[(16.0, 9.5), (21.0, 14.5)]));
                shapes.push(line(&[(21.0, 9.5), (16.0, 14.5)]));
            }
            shapes
        }
    }
}

/// Draw `icon` in `rect`.
pub fn paint(painter: &egui::Painter, icon: Icon, rect: Rect, color: Color32) {
    painter.extend(shapes(icon, rect, color));
}

/// A round button showing `icon`; `fill` behind it (transparent for a plain one).
pub fn button(ui: &mut egui::Ui, icon: Icon, size: f32, color: Color32, fill: Color32, tooltip: &str) -> egui::Response {
    button_enabled(ui, icon, size, color, fill, tooltip, true)
}

/// [`button`], or off unless `enabled`: dimmed to 40 %, not lit when hovered, and a click does
/// nothing (.icon-button:disabled); its tooltip still shows.
pub fn button_enabled(ui: &mut egui::Ui, icon: Icon, size: f32, color: Color32, fill: Color32, tooltip: &str, enabled: bool) -> egui::Response {
    let sense = if enabled { egui::Sense::click() } else { egui::Sense::hover() };
    let (rect, response) = ui.allocate_exact_size(egui::vec2(size, size), sense);
    let hovered = enabled && response.hovered();
    let visuals = ui.visuals();
    let bg = if hovered && fill == Color32::TRANSPARENT { visuals.widgets.hovered.bg_fill } else { fill };
    if bg != Color32::TRANSPARENT {
        ui.painter().rect_filled(rect, size / 2.0, bg);
    }
    let inner = Rect::from_center_size(rect.center(), egui::vec2(size * 0.6, size * 0.6));
    paint(ui.painter(), icon, inner, if enabled { color } else { color.gamma_multiply(0.4) });
    response.on_hover_text(tooltip)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_icon_stays_inside_its_box() {
        let rect = Rect::from_min_size(pos2(10.0, 20.0), egui::vec2(24.0, 24.0));
        for icon in Icon::ALL {
            let shapes = shapes(icon, rect, Color32::WHITE);
            assert!(!shapes.is_empty(), "{icon:?} draws nothing");
            for shape in shapes {
                let bounds = shape.visual_bounding_rect();
                assert!(rect.expand(1.5).contains_rect(bounds), "{icon:?} leaves its box: {bounds:?}");
            }
        }
    }
}
