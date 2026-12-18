//! Deteksi jenis joystick/gamepad dari nama perangkat dan vendor ID.

/// Vendor ID USB untuk produsen controller yang umum.
const VENDOR_MICROSOFT: u16 = 0x045E;
const VENDOR_SONY: u16 = 0x054C;
const VENDOR_NINTENDO: u16 = 0x057E;

/// Jenis joystick yang dikenali.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PadKind {
    Xbox,
    PlayStation,
    NintendoSwitch,
    Generic,
}

/// Label tombol untuk tiap jenis controller.
pub struct PadLabels {
    pub south: &'static str,
    pub east: &'static str,
    pub north: &'static str,
    pub west: &'static str,
    pub left_bumper: &'static str,
    pub right_bumper: &'static str,
    pub left_trigger: &'static str,
    pub right_trigger: &'static str,
    pub select: &'static str,
    pub start: &'static str,
    pub mode: &'static str,
    pub select_short: &'static str,
    pub start_short: &'static str,
    pub mode_short: &'static str,
    pub left_stick: &'static str,
    pub right_stick: &'static str,
}

impl PadKind {
    /// Nama jenis yang ditampilkan ke pengguna.
    pub fn label(self) -> &'static str {
        match self {
            PadKind::Xbox => "Xbox",
            PadKind::PlayStation => "PlayStation",
            PadKind::NintendoSwitch => "Nintendo Switch",
            PadKind::Generic => "Joystick lainnya",
        }
    }

    /// Tebak jenis controller dari nama perangkat dan vendor ID USB.
    pub fn detect(name: &str, vendor_id: Option<u16>) -> Self {
        let lower = name.to_lowercase();
        let has = |needle: &str| lower.contains(needle);

        if has("xbox") || has("x-box") || has("xinput") || has("x-input") || has("microsoft") {
            return PadKind::Xbox;
        }
        if has("playstation")
            || has("dualshock")
            || has("dualsense")
            || has("sony")
            || has("ps3")
            || has("ps4")
            || has("ps5")
            || has("wireless controller")
        {
            return PadKind::PlayStation;
        }
        if has("switch") || has("nintendo") || has("joy-con") || has("joycon") {
            return PadKind::NintendoSwitch;
        }
        match vendor_id {
            Some(VENDOR_MICROSOFT) => PadKind::Xbox,
            Some(VENDOR_SONY) => PadKind::PlayStation,
            Some(VENDOR_NINTENDO) => PadKind::NintendoSwitch,
            _ => PadKind::Generic,
        }
    }

    /// Layout stick: PlayStation memakai stick simetris (keduanya di bawah),
    /// Xbox/Switch/umumnya memakai stick kiri di atas.
    pub fn has_symmetric_sticks(self) -> bool {
        matches!(self, PadKind::PlayStation)
    }

    /// Label tombol untuk jenis controller ini.
    pub fn labels(self) -> PadLabels {
        match self {
            PadKind::Xbox => PadLabels {
                south: "A",
                east: "B",
                north: "Y",
                west: "X",
                left_bumper: "LB",
                right_bumper: "RB",
                left_trigger: "LT",
                right_trigger: "RT",
                select: "View",
                start: "Menu",
                mode: "Guide",
                select_short: "V",
                start_short: "M",
                mode_short: "G",
                left_stick: "L",
                right_stick: "R",
            },
            PadKind::PlayStation => PadLabels {
                south: "X",
                east: "O",
                north: "△",
                west: "□",
                left_bumper: "L1",
                right_bumper: "R1",
                left_trigger: "L2",
                right_trigger: "R2",
                select: "Share",
                start: "Options",
                mode: "PS",
                select_short: "Sh",
                start_short: "Op",
                mode_short: "PS",
                left_stick: "L3",
                right_stick: "R3",
            },
            PadKind::NintendoSwitch => PadLabels {
                south: "B",
                east: "A",
                north: "X",
                west: "Y",
                left_bumper: "L",
                right_bumper: "R",
                left_trigger: "ZL",
                right_trigger: "ZR",
                select: "-",
                start: "+",
                mode: "HOME",
                select_short: "-",
                start_short: "+",
                mode_short: "H",
                left_stick: "L",
                right_stick: "R",
            },
            PadKind::Generic => PadLabels {
                south: "A",
                east: "B",
                north: "Y",
                west: "X",
                left_bumper: "L1",
                right_bumper: "R1",
                left_trigger: "L2",
                right_trigger: "R2",
                select: "Select",
                start: "Start",
                mode: "Mode",
                select_short: "S",
                start_short: "T",
                mode_short: "G",
                left_stick: "L",
                right_stick: "R",
            },
        }
    }
}
