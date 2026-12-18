//! Menyimpan state semua joystick yang terhubung: tombol ditekan dan nilai axis.

use gilrs::{Axis, Button, EventType, Gilrs};
use std::collections::{HashMap, HashSet};
use std::time::Instant;

use super::pad_kind::{PadKind, PadLabels};

/// State satu joystick.
pub struct PadState {
    pub id: usize,
    pub name: String,
    pub kind: PadKind,
    buttons: HashSet<Button>,
    axes: HashMap<Axis, f32>,
    pub last_active: Instant,
}

impl PadState {
    pub fn is_pressed(&self, button: Button) -> bool {
        self.buttons.contains(&button)
    }

    pub fn axis(&self, axis: Axis) -> f32 {
        *self.axes.get(&axis).unwrap_or(&0.0)
    }

    /// Nilai trigger (axis LeftZ/RightZ) diubah ke rentang 0..1.
    pub fn trigger_level(&self, axis: Axis) -> f32 {
        ((self.axis(axis) + 1.0) * 0.5).clamp(0.0, 1.0)
    }

    pub fn labels(&self) -> PadLabels {
        self.kind.labels()
    }

    /// Ringkasan tombol yang sedang ditekan untuk ditampilkan di bawah gambar.
    pub fn pressed_summary(&self) -> String {
        let labels = self.labels();
        let mut names: Vec<String> = Vec::new();
        for button in [
            Button::South,
            Button::East,
            Button::North,
            Button::West,
            Button::LeftTrigger,
            Button::RightTrigger,
            Button::LeftTrigger2,
            Button::RightTrigger2,
            Button::Select,
            Button::Start,
            Button::Mode,
            Button::LeftThumb,
            Button::RightThumb,
            Button::DPadUp,
            Button::DPadDown,
            Button::DPadLeft,
            Button::DPadRight,
            Button::C,
            Button::Z,
        ] {
            if !self.is_pressed(button) {
                continue;
            }
            let label = match button {
                Button::South => labels.south.to_string(),
                Button::East => labels.east.to_string(),
                Button::North => labels.north.to_string(),
                Button::West => labels.west.to_string(),
                Button::LeftTrigger => labels.left_bumper.to_string(),
                Button::RightTrigger => labels.right_bumper.to_string(),
                Button::LeftTrigger2 => labels.left_trigger.to_string(),
                Button::RightTrigger2 => labels.right_trigger.to_string(),
                Button::Select => labels.select.to_string(),
                Button::Start => labels.start.to_string(),
                Button::Mode => labels.mode.to_string(),
                Button::LeftThumb => format!("{} (klik)", labels.left_stick),
                Button::RightThumb => format!("{} (klik)", labels.right_stick),
                Button::DPadUp => "D-pad atas".to_string(),
                Button::DPadDown => "D-pad bawah".to_string(),
                Button::DPadLeft => "D-pad kiri".to_string(),
                Button::DPadRight => "D-pad kanan".to_string(),
                Button::C => "C".to_string(),
                Button::Z => "Z".to_string(),
                _ => continue,
            };
            names.push(label);
        }
        names.join(", ")
    }
}

/// Mengelola daftar joystick yang terhubung dan state input-nya.
pub struct PadTracker {
    pads: Vec<PadState>,
    active_id: Option<usize>,
}

impl PadTracker {
    pub fn new() -> Self {
        Self { pads: Vec::new(), active_id: None }
    }

    /// Sinkronkan daftar joystick dengan yang dilaporkan gilrs.
    pub fn sync(&mut self, gilrs: &Gilrs) {
        let connected: Vec<(usize, String, PadKind)> = gilrs
            .gamepads()
            .map(|(id, gp)| {
                (
                    usize::from(id),
                    gp.name().to_string(),
                    PadKind::detect(gp.name(), gp.vendor_id()),
                )
            })
            .collect();

        self.pads
            .retain(|pad| connected.iter().any(|(id, _, _)| *id == pad.id));

        for (id, name, kind) in connected {
            match self.pads.iter_mut().find(|pad| pad.id == id) {
                Some(pad) => {
                    pad.name = name;
                    pad.kind = kind;
                }
                None => self.pads.push(PadState {
                    id,
                    name,
                    kind,
                    buttons: HashSet::new(),
                    axes: HashMap::new(),
                    last_active: Instant::now(),
                }),
            }
        }

        if let Some(active) = self.active_id {
            if !self.pads.iter().any(|pad| pad.id == active) {
                self.active_id = None;
            }
        }
    }

    /// Perbarui state dari event gilrs.
    pub fn handle_event(&mut self, pad_id: usize, event: &EventType) {
        let Some(pad) = self.pads.iter_mut().find(|pad| pad.id == pad_id) else {
            return;
        };
        match event {
            EventType::ButtonPressed(button, _) => {
                pad.buttons.insert(*button);
            }
            EventType::ButtonReleased(button, _) => {
                pad.buttons.remove(button);
            }
            EventType::AxisChanged(axis, value, _) => {
                pad.axes.insert(*axis, *value);
            }
            _ => return,
        }
        pad.last_active = Instant::now();
        self.active_id = Some(pad_id);
    }

    /// Joystick yang terakhir dipakai (atau joystick pertama yang terhubung).
    pub fn active_pad(&self) -> Option<&PadState> {
        if let Some(id) = self.active_id {
            if let Some(pad) = self.pads.iter().find(|pad| pad.id == id) {
                return Some(pad);
            }
        }
        self.pads.iter().max_by_key(|pad| pad.last_active)
    }

    pub fn pads(&self) -> &[PadState] {
        &self.pads
    }

    pub fn set_active(&mut self, id: usize) {
        if self.pads.iter().any(|pad| pad.id == id) {
            self.active_id = Some(id);
        }
    }

    /// Lepas semua tombol/axis yang sedang ditekan (mis. saat ganti mode).
    pub fn clear_input(&mut self) {
        for pad in &mut self.pads {
            pad.buttons.clear();
            pad.axes.clear();
        }
    }

    /// Demo sementara untuk uji tampilan (dipicu env BM_DEMO_PAD).
    pub fn demo(value: &str) -> Self {
        let kind = match value {
            "xbox" => PadKind::Xbox,
            "ps" => PadKind::PlayStation,
            "switch" => PadKind::NintendoSwitch,
            _ => PadKind::Generic,
        };
        let name = match kind {
            PadKind::Xbox => "Demo Xbox Controller".to_string(),
            PadKind::PlayStation => "Demo DualShock 4".to_string(),
            PadKind::NintendoSwitch => "Demo Switch Pro Controller".to_string(),
            PadKind::Generic => "Demo Gamepad".to_string(),
        };
        let mut buttons = HashSet::new();
        buttons.insert(Button::South);
        buttons.insert(Button::LeftTrigger);
        buttons.insert(Button::DPadUp);
        buttons.insert(Button::LeftThumb);
        let mut axes = HashMap::new();
        axes.insert(Axis::LeftStickX, 0.6);
        axes.insert(Axis::LeftStickY, 0.7);
        axes.insert(Axis::LeftZ, 0.4);
        axes.insert(Axis::DPadY, 0.9);
        let pad = PadState {
            id: 0,
            name,
            kind,
            buttons,
            axes,
            last_active: Instant::now(),
        };
        Self { pads: vec![pad], active_id: Some(0) }
    }
}
