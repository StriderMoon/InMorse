//! Warna dan konstanta gaya untuk gambar perangkat input.

use eframe::egui::Color32;

/// Latar panel gambar perangkat.
pub const PANEL_BG: Color32 = Color32::from_rgb(30, 32, 38);
/// Warna dasar tombol / bagian perangkat.
pub const KEY_BG: Color32 = Color32::from_rgb(56, 60, 70);
/// Garis tepi tombol.
pub const KEY_BORDER: Color32 = Color32::from_rgb(92, 98, 112);
/// Warna teks label tombol.
pub const KEY_TEXT: Color32 = Color32::from_rgb(216, 220, 228);
/// Warna tombol/ bagian yang sedang ditekan.
pub const ACTIVE: Color32 = Color32::from_rgb(255, 196, 54);
/// Warna teks di atas tombol aktif.
pub const ACTIVE_TEXT: Color32 = Color32::from_rgb(28, 26, 18);
/// Sorotan lembut (glow) di sekitar tombol aktif.
pub const ACTIVE_GLOW: Color32 = Color32::from_rgb(120, 90, 24);
/// Aksen lembut untuk pergerakan (stick bergerak, roda mouse).
pub const ACCENT_SOFT: Color32 = Color32::from_rgb(255, 168, 76);
/// Warna badan mouse/joystick.
pub const DEVICE_BODY: Color32 = Color32::from_rgb(64, 68, 80);
/// Warna dasar area stick.
pub const STICK_BASE: Color32 = Color32::from_rgb(40, 43, 52);
/// Warna knob stick saat diam.
pub const STICK_KNOB: Color32 = Color32::from_rgb(96, 102, 116);
/// Warna teks redup.
pub const MUTED_TEXT: Color32 = Color32::from_rgb(150, 156, 170);
