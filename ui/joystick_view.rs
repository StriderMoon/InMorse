//! Gambar joystick sesuai jenisnya (Xbox, PlayStation, Switch, generik)
//! dengan sorotan tombol/stick yang sedang dipakai.

use eframe::egui::{
    self, Align2, Color32, FontId, Painter, Pos2, Rect, RichText, Rounding, Sense, Stroke, Vec2,
};
use gilrs::{Axis, Button};

use super::palette::*;
use crate::devices::pad_tracker::PadState;
use crate::devices::{PadKind, PadTracker};

/// Ukuran kanvas gambar dalam satuan abstrak (sebelum diskala).
const CANVAS_W: f32 = 300.0;
const CANVAS_H: f32 = 220.0;
/// Radius dasar stick dan knob (satuan abstrak).
const STICK_BASE_R: f32 = 24.0;
const STICK_KNOB_R: f32 = 12.0;
/// Radius tombol aksi.
const FACE_R: f32 = 12.0;

/// Koordinat abstrak kanvas -> posisi layar.
#[derive(Clone, Copy)]
struct Canvas {
    origin: Pos2,
    scale: f32,
}

impl Canvas {
    fn p(&self, x: f32, y: f32) -> Pos2 {
        self.origin + Vec2::new(x * self.scale, y * self.scale)
    }

    fn rect(&self, x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect::from_min_size(self.p(x, y), Vec2::new(w * self.scale, h * self.scale))
    }

    fn s(&self, v: f32) -> f32 {
        v * self.scale
    }
}

/// Gambar joystick aktif beserta keterangan jenisnya.
/// Mengembalikan id joystick yang dipilih lewat tombol pemilih (jika ada).
/// `max_height` membatasi tinggi panel agar sama dengan perangkat lain.
pub fn show(ui: &mut egui::Ui, pads: &PadTracker, max_height: f32) -> Option<usize> {
    if pads.pads().is_empty() {
        ui.colored_label(MUTED_TEXT, "Tidak ada joystick yang terhubung.");
        return None;
    }

    let mut selected = None;
    let active_id = pads.active_pad().map(|pad| pad.id);
    if pads.pads().len() > 1 {
        ui.horizontal_wrapped(|ui| {
            ui.label("Pilih joystick:");
            for pad in pads.pads() {
                let is_active = Some(pad.id) == active_id;
                let label = format!("{} {}", if is_active { "●" } else { "○" }, pad.name);
                if ui.selectable_label(is_active, label).clicked() {
                    selected = Some(pad.id);
                }
            }
        });
    }

    let Some(pad) = pads.active_pad() else {
        return selected;
    };

    ui.horizontal_wrapped(|ui| {
        ui.label(
            RichText::new(format!("Jenis: {}", pad.kind.label()))
                .strong()
                .color(ACTIVE),
        );
        ui.label(RichText::new(format!("({})", pad.name)).color(MUTED_TEXT));
    });

    let available_w = ui.available_width();
    let scale_w = (available_w / CANVAS_W).clamp(0.55, 1.2);
    let scale_h = (max_height / CANVAS_H).clamp(0.55, 1.2);
    let scale = scale_w.min(scale_h);
    let size = Vec2::new(CANVAS_W * scale, CANVAS_H * scale);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, Rounding::same(10.0), PANEL_BG);
    let canvas = Canvas { origin: rect.min, scale };
    draw_pad(&painter, &canvas, pad);

    let summary = pad.pressed_summary();
    if summary.is_empty() {
        ui.label(RichText::new("Tidak ada tombol ditekan.").color(MUTED_TEXT));
    } else {
        ui.label(RichText::new(format!("Ditekan: {}", summary)).color(ACTIVE));
    }
    selected
}

fn draw_pad(painter: &Painter, c: &Canvas, pad: &PadState) {
    let kind = pad.kind;
    let labels = kind.labels();

    // Badan controller
    let body = c.rect(40.0, 44.0, 220.0, 162.0);
    let body_rounding = Rounding {
        nw: c.s(46.0),
        ne: c.s(46.0),
        sw: c.s(70.0),
        se: c.s(70.0),
    };
    painter.rect_filled(body, body_rounding, DEVICE_BODY);
    painter.rect_stroke(body, body_rounding, Stroke::new(c.s(1.5), KEY_BORDER));

    // Trigger & bumper di bagian atas
    let lt = pad
        .trigger_level(Axis::LeftZ)
        .max(if pad.is_pressed(Button::LeftTrigger2) { 1.0 } else { 0.0 });
    let rt = pad
        .trigger_level(Axis::RightZ)
        .max(if pad.is_pressed(Button::RightTrigger2) { 1.0 } else { 0.0 });
    draw_trigger(painter, c, c.rect(48.0, 6.0, 62.0, 16.0), lt, labels.left_trigger);
    draw_trigger(painter, c, c.rect(190.0, 6.0, 62.0, 16.0), rt, labels.right_trigger);
    draw_small_button(
        painter,
        c,
        c.rect(48.0, 26.0, 62.0, 15.0),
        labels.left_bumper,
        pad.is_pressed(Button::LeftTrigger),
    );
    draw_small_button(
        painter,
        c,
        c.rect(190.0, 26.0, 62.0, 15.0),
        labels.right_bumper,
        pad.is_pressed(Button::RightTrigger),
    );

    // Posisi cluster kiri & kanan
    let left_x = 88.0;
    let right_x = 212.0;
    let top_y = 100.0;
    let bottom_y = 164.0;

    // PlayStation: D-pad di atas, stick kiri di bawah. Lainnya: sebaliknya.
    let symmetric = kind.has_symmetric_sticks();
    let (left_stick_y, dpad_y) = if symmetric { (bottom_y, top_y) } else { (top_y, bottom_y) };

    // Tombol tengah (Select / Mode / Start)
    draw_center_button(
        painter,
        c,
        c.p(136.0, 108.0),
        8.0,
        labels.select_short,
        pad.is_pressed(Button::Select),
    );
    draw_center_button(
        painter,
        c,
        c.p(150.0, 84.0),
        9.0,
        labels.mode_short,
        pad.is_pressed(Button::Mode),
    );
    draw_center_button(
        painter,
        c,
        c.p(164.0, 108.0),
        8.0,
        labels.start_short,
        pad.is_pressed(Button::Start),
    );

    // Stick kiri & kanan
    draw_stick(
        painter,
        c,
        c.p(left_x, left_stick_y),
        pad.axis(Axis::LeftStickX),
        pad.axis(Axis::LeftStickY),
        pad.is_pressed(Button::LeftThumb),
        labels.left_stick,
        left_stick_y <= top_y,
    );
    draw_stick(
        painter,
        c,
        c.p(right_x, bottom_y),
        pad.axis(Axis::RightStickX),
        pad.axis(Axis::RightStickY),
        pad.is_pressed(Button::RightThumb),
        labels.right_stick,
        false,
    );

    // D-pad
    draw_dpad(painter, c, c.p(left_x, dpad_y), pad);

    // Tombol aksi (wajah)
    let south = c.p(right_x, top_y + 24.0);
    let east = c.p(right_x + 24.0, top_y);
    let north = c.p(right_x, top_y - 24.0);
    let west = c.p(right_x - 24.0, top_y);
    if kind == PadKind::PlayStation {
        draw_ps_face(painter, c, south, FaceSymbol::Cross, pad.is_pressed(Button::South));
        draw_ps_face(painter, c, east, FaceSymbol::Circle, pad.is_pressed(Button::East));
        draw_ps_face(painter, c, north, FaceSymbol::Triangle, pad.is_pressed(Button::North));
        draw_ps_face(painter, c, west, FaceSymbol::Square, pad.is_pressed(Button::West));
    } else {
        draw_face_button(painter, c, south, labels.south, pad.is_pressed(Button::South));
        draw_face_button(painter, c, east, labels.east, pad.is_pressed(Button::East));
        draw_face_button(painter, c, north, labels.north, pad.is_pressed(Button::North));
        draw_face_button(painter, c, west, labels.west, pad.is_pressed(Button::West));
    }
}

fn draw_trigger(painter: &Painter, c: &Canvas, area: Rect, level: f32, label: &str) {
    let rounding = Rounding::same(c.s(5.0));
    painter.rect_filled(area, rounding, KEY_BG);
    let level = level.clamp(0.0, 1.0);
    let inner = area.shrink(c.s(3.0));
    if level > 0.02 {
        let filled = Rect::from_min_size(
            inner.min,
            Vec2::new((inner.width() * level).max(c.s(4.0)), inner.height()),
        );
        painter.rect_filled(filled, Rounding::same(c.s(3.0)), ACTIVE);
    }
    painter.rect_stroke(area, rounding, Stroke::new(c.s(1.0), KEY_BORDER));
    let text_color = if level > 0.55 { ACTIVE_TEXT } else { KEY_TEXT };
    painter.text(
        area.center(),
        Align2::CENTER_CENTER,
        label,
        FontId::proportional(c.s(10.0)),
        text_color,
    );
}

fn draw_small_button(painter: &Painter, c: &Canvas, area: Rect, label: &str, active: bool) {
    let rounding = Rounding::same(c.s(5.0));
    let fill = if active { ACTIVE } else { KEY_BG };
    painter.rect_filled(area, rounding, fill);
    painter.rect_stroke(
        area,
        rounding,
        Stroke::new(c.s(1.0), if active { ACTIVE } else { KEY_BORDER }),
    );
    painter.text(
        area.center(),
        Align2::CENTER_CENTER,
        label,
        FontId::proportional(c.s(10.0)),
        if active { ACTIVE_TEXT } else { KEY_TEXT },
    );
}

fn draw_center_button(
    painter: &Painter,
    c: &Canvas,
    center: Pos2,
    radius: f32,
    label: &str,
    active: bool,
) {
    let r = c.s(radius);
    painter.circle_filled(center, r, if active { ACTIVE } else { KEY_BG });
    painter.circle_stroke(
        center,
        r,
        Stroke::new(c.s(1.0), if active { ACTIVE } else { KEY_BORDER }),
    );
    painter.text(
        center,
        Align2::CENTER_CENTER,
        label,
        FontId::proportional(c.s(7.5)),
        if active { ACTIVE_TEXT } else { KEY_TEXT },
    );
}

#[allow(clippy::too_many_arguments)]
fn draw_stick(
    painter: &Painter,
    c: &Canvas,
    center: Pos2,
    x: f32,
    y: f32,
    clicked: bool,
    label: &str,
    label_above: bool,
) {
    let base_r = c.s(STICK_BASE_R);
    let knob_r = c.s(STICK_KNOB_R);
    let nx = if x.abs() > 0.12 { x.clamp(-1.0, 1.0) } else { 0.0 };
    let ny = if y.abs() > 0.12 { y.clamp(-1.0, 1.0) } else { 0.0 };
    let moved = nx != 0.0 || ny != 0.0;

    painter.circle_filled(center, base_r, STICK_BASE);
    painter.circle_stroke(center, base_r, Stroke::new(c.s(1.2), KEY_BORDER));

    let travel = base_r - knob_r;
    // gilrs: sumbu Y positif = atas, layar Y positif = bawah.
    let knob_center = center + Vec2::new(nx * travel, -ny * travel);
    let knob_color = if clicked {
        ACTIVE
    } else if moved {
        ACCENT_SOFT
    } else {
        STICK_KNOB
    };
    painter.circle_filled(knob_center, knob_r, knob_color);
    painter.circle_stroke(
        knob_center,
        knob_r,
        Stroke::new(c.s(1.0), if clicked { ACTIVE } else { KEY_BORDER }),
    );

    if clicked {
        painter.circle_stroke(center, base_r + c.s(2.0), Stroke::new(c.s(2.0), ACTIVE));
    }

    let label_y = if label_above {
        center.y - base_r - c.s(8.0)
    } else {
        center.y + base_r + c.s(8.0)
    };
    painter.text(
        Pos2::new(center.x, label_y),
        Align2::CENTER_CENTER,
        label,
        FontId::proportional(c.s(9.0)),
        MUTED_TEXT,
    );
}

fn draw_triangle(painter: &Painter, center: Pos2, size: f32, dir: Vec2, color: Color32) {
    let perp = Vec2::new(-dir.y, dir.x);
    let tip = center + dir * size;
    let base = center - dir * size * 0.55;
    let p1 = base + perp * size * 0.8;
    let p2 = base - perp * size * 0.8;
    painter.add(egui::Shape::convex_polygon(vec![tip, p1, p2], color, Stroke::NONE));
}

fn draw_dpad(painter: &Painter, c: &Canvas, center: Pos2, pad: &PadState) {
    let arm = c.s(14.0);
    let up = pad.is_pressed(Button::DPadUp) || pad.axis(Axis::DPadY) > 0.5;
    let down = pad.is_pressed(Button::DPadDown) || pad.axis(Axis::DPadY) < -0.5;
    let left = pad.is_pressed(Button::DPadLeft) || pad.axis(Axis::DPadX) < -0.5;
    let right = pad.is_pressed(Button::DPadRight) || pad.axis(Axis::DPadX) > 0.5;

    let rounding = Rounding::same(c.s(3.0));
    painter.rect_filled(Rect::from_center_size(center, Vec2::splat(arm)), rounding, KEY_BG);

    let cells = [
        (Vec2::new(0.0, -arm), up, Vec2::new(0.0, -1.0)),
        (Vec2::new(0.0, arm), down, Vec2::new(0.0, 1.0)),
        (Vec2::new(-arm, 0.0), left, Vec2::new(-1.0, 0.0)),
        (Vec2::new(arm, 0.0), right, Vec2::new(1.0, 0.0)),
    ];
    for (offset, active, dir) in cells {
        let cell_center = center + offset;
        let cell = Rect::from_center_size(cell_center, Vec2::splat(arm - c.s(1.5)));
        painter.rect_filled(cell, rounding, if active { ACTIVE } else { KEY_BG });
        painter.rect_stroke(
            cell,
            rounding,
            Stroke::new(c.s(1.0), if active { ACTIVE } else { KEY_BORDER }),
        );
        let arrow_color = if active { ACTIVE_TEXT } else { KEY_TEXT };
        draw_triangle(painter, cell_center, c.s(4.0), dir, arrow_color);
    }
}

fn draw_face_button(painter: &Painter, c: &Canvas, center: Pos2, label: &str, active: bool) {
    let r = c.s(FACE_R);
    if active {
        painter.circle_filled(center, r + c.s(2.0), ACTIVE_GLOW);
    }
    painter.circle_filled(center, r, if active { ACTIVE } else { KEY_BG });
    painter.circle_stroke(
        center,
        r,
        Stroke::new(c.s(1.0), if active { ACTIVE } else { KEY_BORDER }),
    );
    painter.text(
        center,
        Align2::CENTER_CENTER,
        label,
        FontId::proportional(c.s(11.0)),
        if active { ACTIVE_TEXT } else { KEY_TEXT },
    );
}

#[derive(Clone, Copy)]
enum FaceSymbol {
    Cross,
    Circle,
    Triangle,
    Square,
}

/// Tombol wajah PlayStation: simbol digambar dengan garis, bukan glyph font.
fn draw_ps_face(painter: &Painter, c: &Canvas, center: Pos2, symbol: FaceSymbol, active: bool) {
    let r = c.s(FACE_R);
    if active {
        painter.circle_filled(center, r + c.s(2.0), ACTIVE_GLOW);
    }
    painter.circle_filled(center, r, if active { ACTIVE } else { KEY_BG });
    painter.circle_stroke(
        center,
        r,
        Stroke::new(c.s(1.0), if active { ACTIVE } else { KEY_BORDER }),
    );

    let color = if active { ACTIVE_TEXT } else { KEY_TEXT };
    let glyph = r * 0.48;
    let stroke = Stroke::new(c.s(1.6), color);
    match symbol {
        FaceSymbol::Cross => {
            let d = glyph * 0.8;
            painter.line_segment([center + Vec2::new(-d, -d), center + Vec2::new(d, d)], stroke);
            painter.line_segment([center + Vec2::new(d, -d), center + Vec2::new(-d, d)], stroke);
        }
        FaceSymbol::Circle => {
            painter.circle_stroke(center, glyph, stroke);
        }
        FaceSymbol::Triangle => {
            let top = center + Vec2::new(0.0, -glyph);
            let bl = center + Vec2::new(-glyph * 0.95, glyph * 0.75);
            let br = center + Vec2::new(glyph * 0.95, glyph * 0.75);
            painter.line_segment([top, bl], stroke);
            painter.line_segment([bl, br], stroke);
            painter.line_segment([br, top], stroke);
        }
        FaceSymbol::Square => {
            let rect = Rect::from_center_size(center, Vec2::splat(glyph * 1.6));
            painter.rect_stroke(rect, Rounding::same(c.s(1.0)), stroke);
        }
    }
}
