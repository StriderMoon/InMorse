//! Gambar mouse dengan sorotan tombol kiri/kanan, roda, dan tombol samping.

use eframe::egui::{
    self, Align2, Color32, FontId, Painter, Pos2, Rect, Rounding, Sense, Stroke, Vec2,
};

use super::palette::*;
use crate::devices::InputState;

const PANEL_SIZE: Vec2 = Vec2::new(170.0, 216.0);
const WHEEL_IDLE: Color32 = Color32::from_rgb(90, 96, 110);

fn draw_chevron(painter: &Painter, center: Pos2, size: f32, up: bool, color: Color32) {
    let tip = center + Vec2::new(0.0, if up { -size } else { size });
    let offset_y = if up { size * 0.2 } else { -size * 0.2 };
    let left = center + Vec2::new(-size, offset_y);
    let right = center + Vec2::new(size, offset_y);
    painter.line_segment([left, tip], Stroke::new(1.8_f32, color));
    painter.line_segment([right, tip], Stroke::new(1.8_f32, color));
}

fn draw_side_button(painter: &Painter, rect: Rect, active: bool) {
    let rounding = Rounding { nw: 4.0, ne: 2.0, sw: 4.0, se: 2.0 };
    let fill = if active { ACTIVE } else { KEY_BG };
    painter.rect_filled(rect, rounding, fill);
    painter.rect_stroke(rect, rounding, Stroke::new(1.0_f32, if active { ACTIVE } else { KEY_BORDER }));
}

fn draw_button(painter: &Painter, rect: Rect, label: &str, active: bool, rounding: Rounding) {
    if active {
        painter.rect_filled(rect.expand(2.0), rounding, ACTIVE_GLOW);
    }
    let fill = if active { ACTIVE } else { KEY_BG };
    let text_color = if active { ACTIVE_TEXT } else { KEY_TEXT };
    painter.rect_filled(rect, rounding, fill);
    painter.rect_stroke(rect, rounding, Stroke::new(1.0_f32, if active { ACTIVE } else { KEY_BORDER }));
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        FontId::proportional(9.0),
        text_color,
    );
}

/// Gambar mouse; tombol yang ditekan menyala dan arah scroll ditandai panah.
pub fn show(ui: &mut egui::Ui, input: &InputState) {
    let (rect, _) = ui.allocate_exact_size(PANEL_SIZE, Sense::hover());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, Rounding::same(10.0), PANEL_BG);

    let body_w = 100.0;
    let body_h = 184.0;
    let body = Rect::from_min_size(
        Pos2::new(rect.center().x - body_w * 0.5 + 8.0, rect.top() + 14.0),
        Vec2::new(body_w, body_h),
    );
    let body_rounding = Rounding {
        nw: body_w * 0.5,
        ne: body_w * 0.5,
        sw: body_w * 0.42,
        se: body_w * 0.42,
    };
    painter.rect_filled(body, body_rounding, DEVICE_BODY);
    painter.rect_stroke(body, body_rounding, Stroke::new(1.5_f32, KEY_BORDER));

    let inset = 4.0;
    let button_h = body_h * 0.38;
    let button_w = (body_w - inset * 3.0) * 0.5;
    let left_btn = Rect::from_min_size(
        body.min + Vec2::new(inset, inset),
        Vec2::new(button_w, button_h),
    );
    let right_btn = Rect::from_min_size(
        Pos2::new(body.max.x - inset - button_w, body.min.y + inset),
        Vec2::new(button_w, button_h),
    );
    draw_button(
        &painter,
        left_btn,
        "Kiri",
        input.is_mouse_left(),
        Rounding { nw: body_w * 0.45, ne: 6.0, sw: 6.0, se: 6.0 },
    );
    draw_button(
        &painter,
        right_btn,
        "Kanan",
        input.is_mouse_right(),
        Rounding { nw: 6.0, ne: body_w * 0.45, sw: 6.0, se: 6.0 },
    );

    // Roda mouse di tengah antara tombol kiri dan kanan.
    let wheel_w = 14.0;
    let wheel_h = button_h * 0.78;
    let wheel_center = Pos2::new(
        body.center().x,
        body.top() + inset + 8.0 + wheel_h * 0.5,
    );
    let wheel = Rect::from_center_size(wheel_center, Vec2::new(wheel_w, wheel_h));
    let wheel_dir = input.wheel_direction();
    let wheel_active = input.is_mouse_middle();
    let wheel_fill = if wheel_active {
        ACTIVE
    } else if wheel_dir.is_some() {
        ACCENT_SOFT
    } else {
        WHEEL_IDLE
    };
    painter.rect_filled(wheel, Rounding::same(7.0), wheel_fill);
    painter.rect_stroke(wheel, Rounding::same(7.0), Stroke::new(1.0_f32, KEY_BORDER));
    for i in -1..=1 {
        let y = wheel_center.y + i as f32 * 6.0;
        painter.line_segment(
            [
                Pos2::new(wheel.min.x + 3.0, y),
                Pos2::new(wheel.max.x - 3.0, y),
            ],
            Stroke::new(1.0_f32, Color32::from_rgb(40, 42, 50)),
        );
    }
    if let Some(dir) = wheel_dir {
        draw_chevron(&painter, wheel_center, 5.0, dir > 0.0, ACTIVE_TEXT);
    }

    // Tombol samping (extra 1 & 2) di sisi kiri badan mouse.
    let side_w = 9.0;
    let side_h = 22.0;
    let side_x = body.min.x - side_w + 2.0;
    let side_y = body.min.y + body_h * 0.42;
    let side1 = Rect::from_min_size(Pos2::new(side_x, side_y), Vec2::new(side_w, side_h));
    let side2 = Rect::from_min_size(
        Pos2::new(side_x, side_y + side_h + 6.0),
        Vec2::new(side_w, side_h),
    );
    draw_side_button(&painter, side1, input.is_mouse_extra1());
    draw_side_button(&painter, side2, input.is_mouse_extra2());

    // Keterangan kecil di bawah mouse.
    let caption = match wheel_dir {
        Some(dir) if dir > 0.0 => "Roda: gulir naik",
        Some(_) => "Roda: gulir turun",
        None if wheel_active => "Roda ditekan",
        None => "Tombol kiri / kanan / roda / samping",
    };
    painter.text(
        Pos2::new(rect.center().x, rect.bottom() - 10.0),
        Align2::CENTER_CENTER,
        caption,
        FontId::proportional(9.0),
        MUTED_TEXT,
    );
}
