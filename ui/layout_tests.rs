//! Tes headless untuk memastikan tinggi konten ScrollArea di mode input langsung.

use eframe::egui::{self, Pos2, Rect, Sense, Vec2};

use super::{joystick_view, keyboard_view, mouse_view};
use crate::devices::{InputState, PadTracker};

fn measure_direct_content() -> (f32, f32) {
    let ctx = egui::Context::default();
    let mut content_height = 0.0;
    let mut viewport_height = 0.0;
    for _ in 0..3 {
        let raw = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 640.0))),
            ..Default::default()
        };
        let _ = ctx.run(raw, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let output = egui::ScrollArea::vertical().show(ui, |ui| {
                    let input = InputState::new();
                    let pads = PadTracker::new();
                    let kbd_rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 200.0));
                    let (kbd_rect, _) = ui.allocate_exact_size(kbd_rect.size(), Sense::hover());
                    keyboard_view::show(ui, &input, kbd_rect);
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.label("Mouse");
                            let mouse_rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(600.0, 300.0));
                            let (mouse_rect, _) = ui.allocate_exact_size(mouse_rect.size(), Sense::hover());
                            mouse_view::show(ui, &input, mouse_rect);
                        });
                        ui.vertical(|ui| {
                            ui.label("Joystick");
                            let joy_rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(600.0, 300.0));
                            let (joy_rect, _) = ui.allocate_exact_size(joy_rect.size(), Sense::hover());
                            let _ = joystick_view::show(ui, &pads, joy_rect);
                        });
                    });
                });
                content_height = output.content_size.y;
                viewport_height = output.inner_rect.height();
            });
        });
    }
    (content_height, viewport_height)
}

#[test]
fn direct_content_includes_mouse_panel() {
    let (content, viewport) = measure_direct_content();
    println!("content_height={content} viewport_height={viewport}");
    // Keyboard (~230) + baris mouse 216 + label harus ikut terhitung.
    assert!(content >= 230.0 + 216.0, "content too small: {content}");
}
