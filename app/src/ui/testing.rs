//! Driving the window's parts headless in tests: frames of input, and where a widget was drawn,
//! found by its name (its text, or an icon button's tooltip) in the frame's accessibility tree.

use eframe::egui;

/// Draw one frame of `size` with `events` (accessibility on, so widgets can be found by name).
pub fn frame(ctx: &egui::Context, size: egui::Vec2, events: Vec<egui::Event>, draw: impl FnMut(&mut egui::Ui)) -> egui::FullOutput {
    ctx.enable_accesskit();
    let input = egui::RawInput { events, screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)), ..Default::default() };
    let mut draw = draw;
    let mut output = ctx.run_ui(input, |ui| draw(ui));
    output.textures_delta.clear();
    output
}

/// Where the widget named `label` was drawn in `output`'s frame.
pub fn bounds(output: &egui::FullOutput, label: &str) -> Option<egui::Rect> {
    let update = output.platform_output.accesskit_update.as_ref()?;
    update.nodes.iter().find(|(_, node)| node.label() == Some(label)).and_then(|(_, node)| {
        let b = node.bounds()?;
        Some(egui::Rect::from_min_max(egui::pos2(b.x0 as f32, b.y0 as f32), egui::pos2(b.x1 as f32, b.y1 as f32)))
    })
}

/// A click at `at`, frame by frame: the pointer moves there, presses, lets go, then a frame more.
pub fn click(at: egui::Pos2) -> Vec<Vec<egui::Event>> {
    let button = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
    vec![vec![egui::Event::PointerMoved(at)], vec![button(true)], vec![button(false)], vec![]]
}
