//! State input keyboard dan mouse yang sedang ditahan, untuk digambar di UI.

use eframe::egui::{Event, Key, Modifiers, PointerButton};
use std::collections::HashSet;
use std::time::{Duration, Instant};

/// Lama sorotan roda mouse setelah scroll terakhir.
const WHEEL_FLASH: Duration = Duration::from_millis(350);

/// Status tombol modifier (tidak muncul sebagai event key di egui).
#[derive(Clone, Copy, Default)]
pub struct ModifierState {
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
    pub command: bool,
}

impl ModifierState {
    pub fn from_egui(m: &Modifiers) -> Self {
        Self {
            shift: m.shift,
            ctrl: m.ctrl,
            alt: m.alt,
            // Super/Windows di egui masuk ke mac_cmd.
            command: m.mac_cmd || m.command,
        }
    }
}

/// State keyboard & mouse yang dipakai untuk visualisasi perangkat.
pub struct InputState {
    held_keys: HashSet<Key>,
    left: bool,
    right: bool,
    middle: bool,
    extra1: bool,
    extra2: bool,
    wheel_dir: f32,
    wheel_until: Option<Instant>,
    modifiers: ModifierState,
}

impl InputState {
    pub fn new() -> Self {
        Self {
            held_keys: HashSet::new(),
            left: false,
            right: false,
            middle: false,
            extra1: false,
            extra2: false,
            wheel_dir: 0.0,
            wheel_until: None,
            modifiers: ModifierState::default(),
        }
    }

    /// Proses satu event egui untuk memperbarui status tombol ditahan.
    pub fn apply_event(&mut self, event: &Event) {
        match event {
            Event::Key { key, pressed, .. } => {
                if *pressed {
                    self.held_keys.insert(*key);
                } else {
                    self.held_keys.remove(key);
                }
            }
            Event::PointerButton { button, pressed, .. } => {
                let flag = match button {
                    PointerButton::Primary => &mut self.left,
                    PointerButton::Secondary => &mut self.right,
                    PointerButton::Middle => &mut self.middle,
                    PointerButton::Extra1 => &mut self.extra1,
                    PointerButton::Extra2 => &mut self.extra2,
                };
                *flag = *pressed;
            }
            Event::MouseWheel { delta, .. } => {
                if delta.y != 0.0 {
                    self.wheel_dir = delta.y.signum();
                    self.wheel_until = Some(Instant::now() + WHEEL_FLASH);
                }
            }
            _ => {}
        }
    }

    pub fn update_modifiers(&mut self, modifiers: &Modifiers) {
        self.modifiers = ModifierState::from_egui(modifiers);
    }

    pub fn modifiers(&self) -> ModifierState {
        self.modifiers
    }

    pub fn is_key_down(&self, key: Key) -> bool {
        self.held_keys.contains(&key)
    }

    pub fn is_mouse_left(&self) -> bool {
        self.left
    }

    pub fn is_mouse_right(&self) -> bool {
        self.right
    }

    pub fn is_mouse_middle(&self) -> bool {
        self.middle
    }

    pub fn is_mouse_extra1(&self) -> bool {
        self.extra1
    }

    pub fn is_mouse_extra2(&self) -> bool {
        self.extra2
    }

    /// Arah scroll jika roda mouse baru saja dipakai: Some(+1) = naik, Some(-1) = turun.
    pub fn wheel_direction(&self) -> Option<f32> {
        let until = self.wheel_until?;
        if Instant::now() <= until {
            Some(self.wheel_dir)
        } else {
            None
        }
    }

    /// Lepas status tombol keyboard/mouse (mis. saat jendela kehilangan fokus).
    pub fn clear_held(&mut self) {
        self.held_keys.clear();
        self.left = false;
        self.right = false;
        self.middle = false;
        self.extra1 = false;
        self.extra2 = false;
    }

    /// Reset total (mis. saat ganti mode).
    pub fn clear(&mut self) {
        self.clear_held();
        self.wheel_dir = 0.0;
        self.wheel_until = None;
        self.modifiers = ModifierState::default();
    }
}

impl Default for InputState {
    fn default() -> Self {
        Self::new()
    }
}
