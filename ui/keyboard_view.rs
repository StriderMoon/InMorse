//! Gambar layout keyboard dengan sorotan pada tombol yang sedang ditekan.

use eframe::egui::{
    self, Align2, FontId, Key, Painter, Pos2, Rect, Rounding, Sense, Stroke, Vec2,
};

use super::palette::*;
use crate::devices::InputState;

/// Jarak antar tombol dalam satuan unit.
const KEY_GAP: f32 = 0.12;
/// Tambahan jarak antar baris dalam satuan unit.
const ROW_GAP: f32 = 0.08;
/// Lebar blok tombol utama (tanpa panah).
const MAIN_UNITS: f32 = 15.0;
/// Jarak ke blok tombol panah.
const ARROW_GAP_UNITS: f32 = 0.4;
/// Total lebar keyboard dalam satuan unit.
const TOTAL_UNITS: f32 = MAIN_UNITS + ARROW_GAP_UNITS + 3.0;
/// Padding panel gambar.
const PADDING: f32 = 6.0;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Modifier {
    Shift,
    Ctrl,
    Alt,
    Command,
}

struct KeyDef {
    label: &'static str,
    keys: &'static [Key],
    modifier: Option<Modifier>,
    width: f32,
    indent: f32,
}

const fn key(label: &'static str, keys: &'static [Key], width: f32) -> KeyDef {
    KeyDef { label, keys, modifier: None, width, indent: 0.0 }
}

const fn key_indented(
    indent: f32,
    label: &'static str,
    keys: &'static [Key],
    width: f32,
) -> KeyDef {
    KeyDef { label, keys, modifier: None, width, indent }
}

const fn mod_key(label: &'static str, modifier: Modifier, width: f32) -> KeyDef {
    KeyDef { label, keys: &[], modifier: Some(modifier), width, indent: 0.0 }
}

static ROW_F: &[KeyDef] = &[
    key("Esc", &[Key::Escape], 1.0),
    key_indented(0.5, "F1", &[Key::F1], 1.0),
    key("F2", &[Key::F2], 1.0),
    key("F3", &[Key::F3], 1.0),
    key("F4", &[Key::F4], 1.0),
    key_indented(0.5, "F5", &[Key::F5], 1.0),
    key("F6", &[Key::F6], 1.0),
    key("F7", &[Key::F7], 1.0),
    key("F8", &[Key::F8], 1.0),
    key_indented(0.5, "F9", &[Key::F9], 1.0),
    key("F10", &[Key::F10], 1.0),
    key("F11", &[Key::F11], 1.0),
    key("F12", &[Key::F12], 1.0),
];

static ROW_NUMBERS: &[KeyDef] = &[
    key("`", &[Key::Backtick], 1.0),
    key("1", &[Key::Num1], 1.0),
    key("2", &[Key::Num2], 1.0),
    key("3", &[Key::Num3], 1.0),
    key("4", &[Key::Num4], 1.0),
    key("5", &[Key::Num5], 1.0),
    key("6", &[Key::Num6], 1.0),
    key("7", &[Key::Num7], 1.0),
    key("8", &[Key::Num8], 1.0),
    key("9", &[Key::Num9], 1.0),
    key("0", &[Key::Num0], 1.0),
    key("-", &[Key::Minus], 1.0),
    key("=", &[Key::Equals], 1.0),
    key("Bksp", &[Key::Backspace], 2.0),
];

static ROW_QWERTY: &[KeyDef] = &[
    key("Tab", &[Key::Tab], 1.5),
    key("Q", &[Key::Q], 1.0),
    key("W", &[Key::W], 1.0),
    key("E", &[Key::E], 1.0),
    key("R", &[Key::R], 1.0),
    key("T", &[Key::T], 1.0),
    key("Y", &[Key::Y], 1.0),
    key("U", &[Key::U], 1.0),
    key("I", &[Key::I], 1.0),
    key("O", &[Key::O], 1.0),
    key("P", &[Key::P], 1.0),
    key("[", &[Key::OpenBracket], 1.0),
    key("]", &[Key::CloseBracket], 1.0),
    key("\\", &[Key::Backslash], 1.5),
];

static ROW_HOME: &[KeyDef] = &[
    key("Caps", &[], 1.75),
    key("A", &[Key::A], 1.0),
    key("S", &[Key::S], 1.0),
    key("D", &[Key::D], 1.0),
    key("F", &[Key::F], 1.0),
    key("G", &[Key::G], 1.0),
    key("H", &[Key::H], 1.0),
    key("J", &[Key::J], 1.0),
    key("K", &[Key::K], 1.0),
    key("L", &[Key::L], 1.0),
    key(";", &[Key::Semicolon], 1.0),
    key("'", &[Key::Quote], 1.0),
    key("Enter", &[Key::Enter], 2.25),
];

static ROW_SHIFT: &[KeyDef] = &[
    mod_key("Shift", Modifier::Shift, 2.25),
    key("Z", &[Key::Z], 1.0),
    key("X", &[Key::X], 1.0),
    key("C", &[Key::C], 1.0),
    key("V", &[Key::V], 1.0),
    key("B", &[Key::B], 1.0),
    key("N", &[Key::N], 1.0),
    key("M", &[Key::M], 1.0),
    key(",", &[Key::Comma], 1.0),
    key(".", &[Key::Period], 1.0),
    key("/", &[Key::Slash], 1.0),
    mod_key("Shift", Modifier::Shift, 2.75),
];

static ROW_BOTTOM: &[KeyDef] = &[
    mod_key("Ctrl", Modifier::Ctrl, 1.25),
    mod_key("Win", Modifier::Command, 1.25),
    mod_key("Alt", Modifier::Alt, 1.25),
    key("Space", &[Key::Space], 6.25),
    mod_key("Alt", Modifier::Alt, 1.25),
    mod_key("Win", Modifier::Command, 1.25),
    key("Menu", &[], 1.25),
    mod_key("Ctrl", Modifier::Ctrl, 1.25),
];

static ROWS: &[&[KeyDef]] = &[ROW_F, ROW_NUMBERS, ROW_QWERTY, ROW_HOME, ROW_SHIFT, ROW_BOTTOM];

/// Y (dalam unit) awal tiap baris.
fn row_y_units(row_index: usize) -> f32 {
    row_index as f32 * (1.0 + ROW_GAP)
}

fn key_rect(
    origin: Pos2,
    unit: f32,
    x_units: f32,
    y_units: f32,
    width_units: f32,
) -> Rect {
    let gap = unit * KEY_GAP;
    let min = origin + Vec2::new(x_units * unit, y_units * unit);
    Rect::from_min_size(min, Vec2::new(width_units * unit - gap, unit - gap))
}

fn is_key_active(def: &KeyDef, input: &InputState) -> bool {
    if def.keys.iter().any(|k| input.is_key_down(*k)) {
        return true;
    }
    let modifiers = input.modifiers();
    match def.modifier {
        Some(Modifier::Shift) => modifiers.shift,
        Some(Modifier::Ctrl) => modifiers.ctrl,
        Some(Modifier::Alt) => modifiers.alt,
        Some(Modifier::Command) => modifiers.command,
        None => false,
    }
}

fn label_font_size(label: &str, unit: f32) -> f32 {
    let chars = label.chars().count();
    let factor = match chars {
        0 | 1 => 0.34,
        2 => 0.30,
        3 => 0.23,
        _ => 0.20,
    };
    (unit * factor).clamp(8.0, 16.0)
}

fn draw_key(painter: &Painter, rect: Rect, label: &str, active: bool, unit: f32) {
    if active {
        painter.rect_filled(rect.expand(unit * 0.06), Rounding::same(7.0), ACTIVE_GLOW);
    }
    let fill = if active { ACTIVE } else { KEY_BG };
    let border = if active { ACTIVE } else { KEY_BORDER };
    let text_color = if active { ACTIVE_TEXT } else { KEY_TEXT };
    painter.rect_filled(rect, Rounding::same(6.0), fill);
    painter.rect_stroke(rect, Rounding::same(6.0), Stroke::new(1.0_f32, border));
    if !label.is_empty() {
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            label,
            FontId::proportional(label_font_size(label, unit)),
            text_color,
        );
    }
}

/// Gambar keyboard lengkap; tombol yang sedang ditahan akan menyala.
/// `max_height` membatasi tinggi panel agar sama dengan perangkat lain.
pub fn show(ui: &mut egui::Ui, input: &InputState, max_height: f32) {
    let available = ui.available_width();
    let mut unit = ((available - 2.0 * PADDING) / TOTAL_UNITS).clamp(22.0, 52.0);
    let height_units = row_y_units(ROW_BOTTOM.len().min(5)) + 1.0;
    let mut panel_height = height_units * unit + 2.0 * PADDING;
    // Susutkan unit jika terlalu tinggi untuk memenuhi max_height
    if panel_height > max_height {
        unit = ((max_height - 2.0 * PADDING) / height_units).clamp(22.0, 52.0);
        panel_height = height_units * unit + 2.0 * PADDING;
    }
    let width = TOTAL_UNITS * unit + 2.0 * PADDING;
    let panel_size = Vec2::new(width, panel_height);
    let (rect, _) = ui.allocate_exact_size(panel_size, Sense::hover());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, Rounding::same(10.0), PANEL_BG);
    let origin = rect.min + Vec2::new(PADDING, PADDING);

    for (row_index, row) in ROWS.iter().enumerate() {
        let y_units = row_y_units(row_index);
        let mut x_units = 0.0;
        for def in row.iter() {
            x_units += def.indent;
            let rect = key_rect(origin, unit, x_units, y_units, def.width);
            draw_key(&painter, rect, def.label, is_key_active(def, input), unit);
            x_units += def.width;
        }
    }

    // Blok tombol panah di kanan bawah.
    let arrow_x = MAIN_UNITS + ARROW_GAP_UNITS;
    let up_y = row_y_units(4);
    let down_y = row_y_units(5);
    let arrows = [
        (arrow_x + 1.0, up_y, "⏶", Key::ArrowUp),
        (arrow_x, down_y, "⏴", Key::ArrowLeft),
        (arrow_x + 1.0, down_y, "⏷", Key::ArrowDown),
        (arrow_x + 2.0, down_y, "⏵", Key::ArrowRight),
    ];
    for (x, y, label, key) in arrows {
        let rect = key_rect(origin, unit, x, y, 1.0);
        draw_key(&painter, rect, label, input.is_key_down(key), unit);
    }
}
