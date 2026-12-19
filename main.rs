mod devices;
mod ui;

use devices::{InputState, PadTracker};
use eframe::egui::{
    self, Color32, Event, Key, PointerButton, Rect, Sense, Stroke, Vec2,
};
use gilrs::{EventType, Gilrs};
use ui::{joystick_view, keyboard_view, mouse_view};
use rodio::{
    source::{SineWave, Source, Zero},
    OutputStream, OutputStreamHandle, Sink,
};
use std::{
    collections::{HashMap, VecDeque},
    time::{Duration, Instant},
};

// ---------- Palet warna produk ----------
const BG_DARK: Color32 = Color32::from_rgb(18, 20, 26);
const BG_CARD: Color32 = Color32::from_rgb(28, 32, 42);
const BG_CARD_HOVER: Color32 = Color32::from_rgb(36, 42, 54);
const ACCENT: Color32 = Color32::from_rgb(255, 196, 54);
const ACCENT_TEXT: Color32 = Color32::from_rgb(26, 24, 16);
const SUCCESS: Color32 = Color32::from_rgb(120, 220, 160);
const WARNING: Color32 = Color32::from_rgb(255, 140, 80);
const ERROR: Color32 = Color32::from_rgb(255, 90, 90);
const TEXT_PRIMARY: Color32 = Color32::from_rgb(230, 234, 242);
const TEXT_SECONDARY: Color32 = Color32::from_rgb(160, 168, 182);
const BORDER: Color32 = Color32::from_rgb(60, 68, 82);

// Pengaturan morse: bit "1" = dah (panjang), bit "0" = dit (pendek)
const DIT: f32 = 0.08;
const DAH: f32 = 0.24;
const GAP: f32 = 0.08;
const FREQ: f32 = 700.0;

// Ambang tahan tombol telegraph untuk membedakan titik dan garis
const MORSE_LONG_PRESS_SECS: f32 = 0.18;
// Jeda yang mengakhiri satu huruf morse
const MORSE_LETTER_GAP_SECS: f32 = 0.7;
// Jeda yang dianggap spasi antar kata morse
const MORSE_WORD_GAP_SECS: f32 = 1.5;
// Jumlah riwayat input yang ditampilkan
const HISTORY_LIMIT: usize = 10;
// Jeda antar pengulangan di mode loop
const LOOP_PAUSE_SECS: f32 = 0.8;

// Glow untuk lampu morse
const ACCENT_GLOW: Color32 = Color32::from_rgb(255, 196, 54);

/// Daftar kode morse yang ditampilkan sebagai referensi di mode morse.
const MORSE_TABLE: &[(char, &str)] = &[
    ('A', ".-"),
    ('B', "-..."),
    ('C', "-.-."),
    ('D', "-.."),
    ('E', "."),
    ('F', "..-."),
    ('G', "--."),
    ('H', "...."),
    ('I', ".."),
    ('J', ".---"),
    ('K', "-.-"),
    ('L', ".-.."),
    ('M', "--"),
    ('N', "-."),
    ('O', "---"),
    ('P', ".--."),
    ('Q', "--.-"),
    ('R', ".-."),
    ('S', "..."),
    ('T', "-"),
    ('U', "..-"),
    ('V', "...-"),
    ('W', ".--"),
    ('X', "-..-"),
    ('Y', "-.--"),
    ('Z', "--.."),
    ('0', "-----"),
    ('1', ".----"),
    ('2', "..---"),
    ('3', "...--"),
    ('4', "....-"),
    ('5', "....."),
    ('6', "-...."),
    ('7', "--..."),
    ('8', "---.."),
    ('9', "----."),
];

/// Kode Morse internasional untuk tanda baca dan simbol tambahan.
const MORSE_INTERNATIONAL: &[(char, &str)] = &[
    ('.', ".-.-.-"),
    (',', "--..--"),
    ('?', "..--.."),
    ('\'', ".----."),
    ('!', "-.-.--"),
    ('/', "-..-."),
    ('(', "-.--."),
    (')', "-.--.-"),
    ('&', ".-..."),
    (':', "---..."),
    (';', "-.-.-."),
    ('=', "-...-"),
    ('+', ".-.-."),
    ('-', "-....-"),
    ('"', ".-..-."),
    ('_', "..--.-"),
    ('$', "...-..-"),
    ('@', ".--.-."),
];

/// Jadwal tiap bit: (nilai bit, waktu mulai, waktu selesai) dalam detik.
fn bit_schedule(byte: u8) -> Vec<(bool, f32, f32)> {
    let mut t = 0.0;
    let mut out = Vec::with_capacity(8);
    for i in 0..8 {
        let bit = (byte >> (7 - i)) & 1 == 1;
        let d = if bit { DAH } else { DIT };
        out.push((bit, t, t + d));
        t += d + GAP;
    }
    out
}

/// Total durasi pemutaran satu byte (termasuk jeda setelah bit terakhir).
fn byte_duration(byte: u8) -> Duration {
    let seconds = bit_schedule(byte)
        .last()
        .map(|(_, _, end)| end + GAP)
        .unwrap_or(0.0);
    Duration::from_secs_f32(seconds)
}

struct Audio {
    _stream: OutputStream,
    handle: OutputStreamHandle,
    sink: Option<Sink>,
}

impl Audio {
    fn new() -> Option<Self> {
        let (stream, handle) = OutputStream::try_default().ok()?;
        Some(Self { _stream: stream, handle, sink: None })
    }

    fn play(&mut self, byte: u8) {
        self.sink = None; // hentikan suara sebelumnya
        let Ok(sink) = Sink::try_new(&self.handle) else { return };
        for (_, start, end) in bit_schedule(byte) {
            let dur = Duration::from_secs_f32(end - start);
            sink.append(SineWave::new(FREQ).take_duration(dur).amplify(0.25));
            sink.append(
                Zero::<f32>::new(1, 44100).take_duration(Duration::from_secs_f32(GAP)),
            );
        }
        self.sink = Some(sink);
    }

    /// Nada panjang selama tombol morse ditahan.
    fn start_tone(&mut self) {
        self.sink = None;
        let Ok(sink) = Sink::try_new(&self.handle) else { return };
        sink.append(SineWave::new(FREQ).amplify(0.25).repeat_infinite());
        self.sink = Some(sink);
    }

    /// Satu nada pendek (untuk simbol titik/garis morse).
    fn play_beep(&mut self, seconds: f32) {
        self.sink = None;
        let Ok(sink) = Sink::try_new(&self.handle) else { return };
        sink.append(
            SineWave::new(FREQ)
                .take_duration(Duration::from_secs_f32(seconds))
                .amplify(0.25),
        );
        self.sink = Some(sink);
    }

    fn stop_tone(&mut self) {
        self.sink = None;
    }
}

struct LogEntry {
    label: String,
    byte: u8,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Direct,
    HoldRelease,
    Morse,
}

/// Asal input terakhir (untuk indikator di mode input langsung).
#[derive(Clone, Copy, PartialEq, Eq)]
enum InputSource {
    Keyboard,
    Mouse,
    Joystick,
    Text,
}

struct App {
    gilrs: Option<Gilrs>,
    audio: Option<Audio>,
    axis_active: HashMap<u32, bool>,
    current: Option<(String, u8, Instant)>,
    log: VecDeque<LogEntry>,
    mode: Mode,
    run_queue: VecDeque<LogEntry>,
    run_next_at: Option<Instant>,
    hold_text: String,
    hold_holding: bool,
    loop_enabled: bool,
    looping: bool,
    loop_resume_at: Option<Instant>,
    history_visible: bool,
    last_source: Option<InputSource>,
    mode_area: Rect,
    history_area: Rect,
    morse_pressed: bool,
    morse_press_started: Option<Instant>,
    morse_sequence: String,
    morse_text: String,
    morse_last_release: Option<Instant>,
    morse_word_gap_committed: bool,
    input: InputState,
    pads: PadTracker,
    morse_bind_slots: [Option<Key>; 3],
    morse_bind_listening: Option<usize>,
    morse_bind_applied: [bool; 3],
    show_mode_selector: bool,
    show_keybind: bool,
    last_executed: String,
}

/// Bungkus konten di dalam kartu dengan latar halus dan sudut melengkung.
fn show_card<F: FnOnce(&mut egui::Ui)>(ui: &mut egui::Ui, title: &str, f: F) {
    egui::Frame::none()
        .fill(BG_CARD)
        .rounding(egui::Rounding::same(12.0))
        .inner_margin(14.0)
        .stroke(egui::Stroke::new(1.0_f32, BORDER))
        .show(ui, |ui| {
            if !title.is_empty() {
                ui.label(
                    egui::RichText::new(title)
                        .strong()
                        .color(ACCENT)
                        .size(15.0),
                );
                ui.add_space(6.0);
                ui.separator();
                ui.add_space(8.0);
            }
            f(ui);
        });
}

impl App {
    fn new() -> Self {
        Self {
            gilrs: Gilrs::new().ok(),
            audio: Audio::new(),
            axis_active: HashMap::new(),
            current: None,
            log: VecDeque::new(),
            mode: Mode::Direct,
            run_queue: VecDeque::new(),
            run_next_at: None,
            hold_text: String::new(),
            hold_holding: false,
            loop_enabled: false,
            looping: false,
            loop_resume_at: None,
            history_visible: false,
            last_source: None,
            mode_area: Rect::NOTHING,
            history_area: Rect::NOTHING,
            morse_pressed: false,
            morse_press_started: None,
            morse_sequence: String::new(),
            morse_text: String::new(),
            morse_last_release: None,
            morse_word_gap_committed: false,
            input: InputState::new(),
            pads: match std::env::var("BM_DEMO_PAD") {
                Ok(value) => PadTracker::demo(&value),
                Err(_) => PadTracker::new(),
            },
            morse_bind_slots: [None, None, None],
            morse_bind_listening: None,
            morse_bind_applied: [false, false, false],
            show_mode_selector: false,
            show_keybind: false,
            last_executed: String::new(),
        }
    }

    fn handle_input(&mut self, label: String, byte: u8, source: InputSource) {
        if self.mode == Mode::Direct {
            self.trigger(label, byte, source);
        }
    }

    fn trigger(&mut self, label: String, byte: u8, source: InputSource) {
        if let Some(a) = self.audio.as_mut() {
            a.play(byte);
        }
        self.last_source = Some(source);
        self.log.push_front(LogEntry { label: label.clone(), byte });
        self.log.truncate(HISTORY_LIMIT);
        self.current = Some((label, byte, Instant::now()));
    }

    fn run_next(&mut self) {
        let Some(entry) = self.run_queue.pop_front() else {
            self.run_next_at = None;
            return;
        };
        let duration = byte_duration(entry.byte);
        self.trigger(entry.label, entry.byte, InputSource::Text);
        self.run_next_at = Some(Instant::now() + duration);
    }

    fn queue_hold_text(&mut self) {
        for c in self.hold_text.chars() {
            let byte = (c as u32 & 0xFF) as u8;
            self.run_queue.push_back(LogEntry {
                label: format!("Teks '{}'", c),
                byte,
            });
        }
        if self.run_next_at.is_none() && !self.run_queue.is_empty() {
            self.run_next_at = Some(Instant::now());
        }
    }

    fn commit_morse_letter(&mut self) {
        if self.morse_sequence.is_empty() {
            return;
        }
        let decoded = morse_decode(&self.morse_sequence).unwrap_or('?');
        self.morse_text.push(decoded);
        self.morse_sequence.clear();
    }

    fn update_morse_timing(&mut self) {
        let Some(released_at) = self.morse_last_release else {
            return;
        };
        let elapsed = released_at.elapsed().as_secs_f32();
        if elapsed >= MORSE_LETTER_GAP_SECS && !self.morse_sequence.is_empty() {
            self.commit_morse_letter();
        }
        if elapsed >= MORSE_WORD_GAP_SECS
            && !self.morse_word_gap_committed
            && self.morse_text.chars().next().is_some()
            && !self.morse_text.ends_with(' ')
        {
            self.morse_text.push(' ');
            self.morse_word_gap_committed = true;
        }
    }

    /// Menyatukan input space bar / klik mouse menjadi satu status "ditekan".
    fn update_morse_press(&mut self, down: bool) {
        let now = Instant::now();
        if down && !self.morse_pressed {
            self.morse_pressed = true;
            self.morse_press_started = Some(now);
            self.morse_last_release = None;
            self.morse_word_gap_committed = false;
            // Nada langsung berbunyi selama tombol morse ditahan.
            if let Some(a) = self.audio.as_mut() {
                a.start_tone();
            }
        } else if !down && self.morse_pressed {
            let mut beep: Option<f32> = None;
            if let Some(started) = self.morse_press_started {
                let is_dah = started.elapsed().as_secs_f32() >= MORSE_LONG_PRESS_SECS;
                self.morse_sequence.push(if is_dah { '-' } else { '.' });
                beep = Some(if is_dah { DAH } else { DIT });
            }
            if let Some(a) = self.audio.as_mut() {
                a.stop_tone();
                if let Some(secs) = beep {
                    a.play_beep(secs);
                }
            }
            self.morse_pressed = false;
            self.morse_press_started = None;
            self.morse_last_release = Some(now);
            self.morse_word_gap_committed = false;
        }
    }

    fn poll_keybind_listening(&mut self, ctx: &egui::Context) {
        let Some(slot) = self.morse_bind_listening else {
            return;
        };
        let mut captured: Option<Key> = None;
        ctx.input(|i| {
            for e in &i.events {
                if let Event::Key { key, pressed: true, repeat: false, .. } = e {
                    captured = Some(*key);
                }
            }
        });
        if let Some(key) = captured {
            self.morse_bind_slots[slot] = Some(key);
            self.morse_bind_listening = None;
        }
    }

    /// Bagian key bind Morse (3 slot) yang dipakai di dalam kartu Mode Morse.
    fn keybind_section(&mut self, ui: &mut egui::Ui) {
        ui.label(egui::RichText::new("Pengait Kunci Morse").strong().color(ACCENT));
        ui.label("Tiga slot tombol. Isi setiap slot dengan satu tombol, lalu tekan Terapkan agar tombol tersebut menjadi input morse.");
        ui.add_space(4.0);
        egui::Grid::new("morse_keybind")
            .num_columns(4)
            .spacing([12.0, 10.0])
            .show(ui, |ui| {
                for slot in 0..3 {
                    let listening = self.morse_bind_listening == Some(slot);
                    let current = self.morse_bind_slots[slot];
                    let applied = self.morse_bind_applied[slot];
                    ui.label(egui::RichText::new(format!("Slot {}", slot + 1)).strong().color(TEXT_PRIMARY));
                    if listening {
                        ui.colored_label(WARNING, "Tekan tombol...");
                    } else {
                        match current {
                            Some(k) => ui.label(egui::RichText::new(key_display(k)).color(TEXT_PRIMARY)),
                            None => ui.label(egui::RichText::new("(Kosong)").color(TEXT_SECONDARY)),
                        };
                    }
                    ui.horizontal(|ui| {
                        if listening {
                            ui.label("—");
                        } else if ui.button("Pilih").clicked() {
                            self.morse_bind_listening = Some(slot);
                        } else if ui.button("Hapus").clicked() {
                            self.morse_bind_slots[slot] = None;
                            self.morse_bind_applied[slot] = false;
                        }
                    });
                    ui.label(if listening {
                        egui::RichText::new("Menunggu tombol...").color(WARNING)
                    } else if applied {
                        egui::RichText::new("Aktif").color(SUCCESS)
                    } else {
                        egui::RichText::new("Belum diterapkan").color(TEXT_SECONDARY)
                    });
                    ui.end_row();
                }
            });
        ui.add_space(6.0);
            ui.horizontal(|ui| {
            if ui.button("Terapkan").clicked() {
                for slot in 0..3 {
                    self.morse_bind_applied[slot] = self.morse_bind_slots[slot].is_some();
                }
            }
            ui.label(egui::RichText::new("Tekan pendek = titik, tekan panjang = garis.")
                .color(TEXT_SECONDARY).size(12.0).italics());
        });
    }

    /// Menjalankan teks hold-and-release dari awal (dipanggil saat tombol dilepas).
    fn start_hold_run(&mut self) {
        self.run_queue.clear();
        self.queue_hold_text();
        self.last_executed = self.hold_text.clone();
        self.looping = self.loop_enabled && !self.hold_text.is_empty();
        self.loop_resume_at = None;
    }

    /// Menghentikan mode loop dan membatalkan antrean yang sedang berjalan.
    fn stop_loop(&mut self) {
        self.looping = false;
        self.loop_resume_at = None;
        self.run_queue.clear();
        self.run_next_at = None;
        self.hold_holding = false;
        if let Some(a) = self.audio.as_mut() {
            a.stop_tone();
        }
    }

    fn reset_for_mode(&mut self, mode: Mode) {
        self.mode = mode;
        self.run_queue.clear();
        self.run_next_at = None;
        self.hold_holding = false;
        self.looping = false;
        self.loop_resume_at = None;
        self.morse_pressed = false;
        self.morse_press_started = None;
        self.morse_last_release = None;
        self.morse_word_gap_committed = false;
        self.morse_sequence.clear();
        self.input.clear();
        self.pads.clear_input();
        if let Some(a) = self.audio.as_mut() {
            a.stop_tone();
        }
    }

    fn poll_gamepad(&mut self) {
        if std::env::var("BM_DEMO_PAD").is_ok() {
            return;
        }
        if let Some(g) = self.gilrs.as_ref() {
            self.pads.sync(g);
        }
        let mut events = Vec::new();
        if let Some(g) = self.gilrs.as_mut() {
            while let Some(ev) = g.next_event() {
                events.push((ev.id, ev.event));
            }
        }
        for (pad_id, ev) in events {
            match &ev {
                EventType::ButtonPressed(btn, code) => {
                    let id = code.into_u32();
                    self.handle_input(
                        format!("Joystick tombol {:?}", btn),
                        (id & 0xFF) as u8,
                        InputSource::Joystick,
                    );
                }
                EventType::AxisChanged(axis, value, code) => {
                    let id = code.into_u32();
                    let active = value.abs() > 0.6;
                    let was = *self.axis_active.get(&id).unwrap_or(&false);
                    if active && !was {
                        self.handle_input(
                            format!("Joystick axis {:?}", axis),
                            (id & 0xFF) as u8,
                            InputSource::Joystick,
                        );
                    }
                    self.axis_active.insert(id, active);
                }
                _ => {}
            }
            self.pads.handle_event(usize::from(pad_id), &ev);
        }
        if let Some(g) = self.gilrs.as_ref() {
            self.pads.sync(g);
        }
    }

    fn poll_keyboard_mouse(&mut self, ctx: &egui::Context) {
        if self.mode != Mode::Direct {
            return;
        }
        let focused = ctx.input(|i| i.focused);
        ctx.input(|i| self.input.update_modifiers(&i.modifiers));
        if !focused {
            self.input.clear_held();
            return;
        }
        // Klik di area mode / panel UI bukan input.
        let ui_areas = [self.mode_area, self.history_area];
        let input = &mut self.input;
        let mut triggers: Vec<(String, u8, InputSource)> = Vec::new();
        ctx.input(|i| {
            for e in &i.events {
                input.apply_event(e);
                match e {
                    Event::Text(t) => {
                        if let Some(c) = t.chars().next() {
                            triggers.push((
                                format!("Keyboard '{}'", c),
                                (c as u32 & 0xFF) as u8,
                                InputSource::Keyboard,
                            ));
                        }
                    }
                    Event::Key { key, pressed: true, repeat: false, .. } => {
                        let special = match key {
                            Key::Enter => Some(13),
                            Key::Backspace => Some(8),
                            Key::Tab => Some(9),
                            Key::Escape => Some(27),
                            Key::ArrowUp => Some(0x80),
                            Key::ArrowDown => Some(0x81),
                            Key::ArrowLeft => Some(0x82),
                            Key::ArrowRight => Some(0x83),
                            _ => None,
                        };
                        if let Some(b) = special {
                            triggers.push((
                                format!("Keyboard {:?}", key),
                                b,
                                InputSource::Keyboard,
                            ));
                        }
                    }
                    Event::PointerButton { button, pressed: true, pos, .. } => {
                        if ui_areas.iter().any(|r| r.contains(*pos)) {
                            continue;
                        }
                        let (name, b) = match button {
                            PointerButton::Primary => ("Mouse kiri", 1),
                            PointerButton::Secondary => ("Mouse kanan", 2),
                            PointerButton::Middle => ("Mouse tengah", 3),
                            PointerButton::Extra1 => ("Mouse extra 1", 4),
                            PointerButton::Extra2 => ("Mouse extra 2", 5),
                        };
                        triggers.push((name.to_string(), b, InputSource::Mouse));
                    }
                    _ => {}
                }
            }
        });
        for (l, b, src) in triggers {
            self.handle_input(l, b, src);
        }
    }

}

fn bits_string(byte: u8) -> String {
    format!("{:08b}", byte)
}

fn morse_decode(sequence: &str) -> Option<char> {
    MORSE_TABLE
        .iter()
        .chain(MORSE_INTERNATIONAL.iter())
        .find(|(_, code)| *code == sequence)
        .map(|(ch, _)| *ch)
}

fn key_display(key: Key) -> String {
    let s = format!("{:?}", key);
    s.strip_prefix("Key::").unwrap_or(&s).to_string()
}
impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_keybind_listening(ctx);

        if self.mode == Mode::Direct {
            self.poll_gamepad();
            self.poll_keyboard_mouse(ctx);
        }

        if self.mode == Mode::HoldRelease {
            if let Some(next_at) = self.run_next_at {
                if Instant::now() >= next_at {
                    self.run_next_at = None;
                    self.run_next();
                }
            }
            // Mode loop: ulangi teks dengan jeda sebentar sampai Berhenti ditekan.
            let loop_waiting = self.looping
                && self.run_next_at.is_none()
                && self.run_queue.is_empty()
                && !self.hold_text.is_empty();
            if loop_waiting {
                match self.loop_resume_at {
                    None => {
                        self.loop_resume_at = Some(
                            Instant::now() + Duration::from_secs_f32(LOOP_PAUSE_SECS),
                        );
                    }
                    Some(resume) if Instant::now() >= resume => {
                        self.loop_resume_at = None;
                        self.queue_hold_text();
                    }
                    _ => {}
                }
            } else {
                self.loop_resume_at = None;
            }
        }
        if self.mode == Mode::Morse {
            self.update_morse_timing();
        }

        if self.history_visible {
            let history_panel = egui::SidePanel::right("history_panel")
                .resizable(false)
                .exact_width(320.0)
                .show(ctx, |ui| {
                    ui.heading("Riwayat Input");
                    ui.separator();
                    if self.log.is_empty() {
                        ui.label("Belum ada riwayat input.");
                    }
                    egui::ScrollArea::vertical().show(ui, |ui| {
                        for e in &self.log {
                            ui.monospace(format!(
                                "{}  {:<26} {}",
                                bits_string(e.byte),
                                e.label,
                                e.byte
                            ));
                        }
                    });
                });
            self.history_area = history_panel.response.rect;
        } else {
            self.history_area = Rect::NOTHING;
        }

        egui::CentralPanel::default().show(ctx, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                // Header aplikasi
                egui::Frame::none()
                    .fill(BG_CARD)
                    .inner_margin(16.0)
                    .rounding(egui::Rounding::same(14.0))
                    .stroke(egui::Stroke::new(1.0_f32, BORDER))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new("Binary Morse")
                                    .strong()
                                    .size(28.0)
                                    .color(ACCENT),
                            );
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                ui.checkbox(&mut self.history_visible, "Tampilkan Riwayat Input");
                            });
                        });
                        ui.add_space(8.0);
                        ui.label(
                            egui::RichText::new("Keyboard, mouse, dan joystick ditampilkan sebagai biner dan morse")
                                .color(SUCCESS)
                                .size(14.0)
                                .italics(),
                        );
                    });

                ui.add_space(10.0);

                // Toggle pemilih mode
                ui.horizontal(|ui| {
                    let mode_label = if self.show_mode_selector { "Sembunyikan Mode" } else { "Tampilkan Mode" };
                    if ui.button(mode_label).clicked() {
                        self.show_mode_selector = !self.show_mode_selector;
                    }
                });

                if self.show_mode_selector {
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new("Mode:").strong().color(ACCENT));
                        ui.add_space(8.0);
                        let mut selected_mode = self.mode;
                        ui.radio_value(&mut selected_mode, Mode::Direct, egui::RichText::new("Langsung").color(SUCCESS));
                        ui.radio_value(&mut selected_mode, Mode::HoldRelease, egui::RichText::new("Tahan & Lepas").color(SUCCESS));
                        ui.radio_value(&mut selected_mode, Mode::Morse, egui::RichText::new("Morse").color(SUCCESS));
                        if selected_mode != self.mode {
                            self.reset_for_mode(selected_mode);
                        }
                    });
                }

                ui.add_space(10.0);

                match self.mode {
                    Mode::Direct => {
                        // Tampilan biner saat ini (Input Terkini)
                        show_card(ui, "Input Terkini", |ui| {
                            let (label, byte, started) = match &self.current {
                                Some((l, b, t)) => (l.clone(), *b, Some(*t)),
                                None => ("(Belum ada input)".to_string(), 0u8, None),
                            };

                            ui.label(egui::RichText::new(&label).strong().size(19.0).color(TEXT_PRIMARY));
                            ui.add_space(4.0);
                            ui.label(
                                egui::RichText::new(format!(
                                    "Biner: {}    Desimal: {}    Hex: 0x{:02X}",
                                    bits_string(byte),
                                    byte,
                                    byte
                                ))
                                .monospace()
                                .strong()
                                .size(17.0)
                                .color(ACCENT),
                            );
                            ui.add_space(12.0);

                            let sounding: Option<usize> = started.and_then(|s| {
                                let t = s.elapsed().as_secs_f32();
                                bit_schedule(byte)
                                    .iter()
                                    .position(|(_, a, b)| t >= *a && t < *b)
                            });

                            let (rect, _) =
                                ui.allocate_exact_size(Vec2::new(8.0 * 54.0, 72.0), Sense::hover());
                            let painter = ui.painter_at(rect);
                            for i in 0..8 {
                                let bit = (byte >> (7 - i)) & 1 == 1;
                                let center =
                                    rect.left_center() + Vec2::new(27.0 + i as f32 * 54.0, 0.0);
                                if bit {
                                    painter.circle_filled(center, 28.0, ACCENT_GLOW);
                                    painter.circle_filled(center, 20.0, Color32::from_rgb(255, 210, 40));
                                } else {
                                    painter.circle_filled(center, 20.0, Color32::from_gray(35));
                                    painter.circle_stroke(center, 20.0, Stroke::new(1.0_f32, BORDER));
                                }
                                if sounding == Some(i) {
                                    painter.circle_stroke(
                                        center,
                                        24.0,
                                        Stroke::new(3.0_f32, Color32::WHITE),
                                    );
                                }
                                painter.text(
                                    center + Vec2::new(0.0, 34.0),
                                    egui::Align2::CENTER_CENTER,
                                    if bit { "1" } else { "0" },
                                    egui::FontId::monospace(13.0),
                                    Color32::from_rgb(150, 160, 175),
                                );
                            }
                        });

                        ui.add_space(10.0);

                        show_card(ui, "Input Langsung", |ui| {
                                ui.label(
                                    egui::RichText::new("Tekan tombol keyboard, klik mouse, atau gerakkan joystick. Input diproses segera.")
                                        .color(SUCCESS)
                                        .size(14.0),
                                );
                            ui.add_space(8.0);

                            let panel_h = 300.0;
                            let total_w = (ui.available_width() - 24.0).max(300.0);
                            let kbd_w = (total_w * 0.45).max(250.0);
                            let rest_w = ((total_w - kbd_w - 36.0) / 2.0).max(100.0);

                            let mut selected_pad: Option<usize> = None;
                            ui.horizontal(|ui| {
                                ui.vertical(|ui| {
                                     ui.label(egui::RichText::new("Keyboard").strong().color(ACCENT));
                                    let (kbd_rect, _) = ui.allocate_exact_size(
                                        Vec2::new(kbd_w, panel_h),
                                        Sense::hover(),
                                    );
                                    keyboard_view::show(ui, &self.input, kbd_rect);
                                });
                                ui.add_space(12.0);
                                ui.vertical(|ui| {
                                    ui.label(egui::RichText::new("Mouse").strong().color(ACCENT));
                                    let (mouse_rect, _) = ui.allocate_exact_size(
                                        Vec2::new(rest_w, panel_h),
                                        Sense::hover(),
                                    );
                                    mouse_view::show(ui, &self.input, mouse_rect);
                                });
                                ui.add_space(12.0);
                                ui.vertical(|ui| {
                                    ui.label(egui::RichText::new("Joystick").strong().color(ACCENT));
                                    let (joy_rect, _) = ui.allocate_exact_size(
                                        Vec2::new(rest_w, panel_h),
                                        Sense::hover(),
                                    );
                                    if let Some(id) = joystick_view::show(ui, &self.pads, joy_rect) {
                                        selected_pad = Some(id);
                                    }
                                });
                            });
                            if let Some(id) = selected_pad {
                                self.pads.set_active(id);
                            }
                        });
                    }
                    Mode::HoldRelease => {
                        show_card(ui, "Hold and Release", |ui| {
                            ui.label(
                                egui::RichText::new("Tulis teks di bawah, lalu tahan tombol dan lepaskan untuk menjalankan morse. Aktifkan loop agar teks diulang terus sampai tombol Berhenti ditekan.")
                                    .color(TEXT_SECONDARY)
                                    .size(14.0),
                            );
                            ui.add_space(6.0);
                            ui.add(
                                    egui::TextEdit::singleline(&mut self.hold_text)
                                    .hint_text("Ketik teks di sini")
                                    .desired_width(400.0),
                            );
                            ui.checkbox(&mut self.loop_enabled, "Loop (ulang terus sampai Berhenti)");
                            ui.add_space(8.0);

                            let response =
                                ui.allocate_response(Vec2::new(320.0, 76.0), Sense::click_and_drag());
                            let down = response.is_pointer_button_down_on();
                            if down && !self.hold_holding {
                                self.hold_holding = true;
                            }
                            if !down && self.hold_holding {
                                self.hold_holding = false;
                                self.start_hold_run();
                            }

                            let bg = if self.hold_holding {
                                ERROR
                            } else {
                                SUCCESS
                            };
                            let painter = ui.painter_at(response.rect);
                            painter.rect_filled(response.rect, 12.0, bg);
                            if self.hold_holding {
                                painter.circle_filled(response.rect.center(), 12.0, ACCENT_GLOW);
                            }
                            painter.text(
                                response.rect.center(),
                                egui::Align2::CENTER_CENTER,
                                if self.hold_holding {
                                    "TEKAN..."
                                } else {
                                    "JALANKAN"
                                },
                                egui::FontId::proportional(15.0),
                                Color32::WHITE,
                            );

                            ui.add_space(8.0);
                            if self.looping {
                                ui.horizontal(|ui| {
                                    ui.label(
                                        egui::RichText::new("Loop aktif: teks diulang terus.")
                                            .color(SUCCESS)
                                            .strong(),
                                    );
                                    if ui.button("Berhenti").clicked() {
                                        self.stop_loop();
                                    }
                                });
                            } else if self.hold_holding {
                                ui.label(
                                    egui::RichText::new("Sedang menekan: lepaskan tombol untuk menjalankan.")
                                        .color(WARNING)
                                        .strong(),
                                );
                            } else if self.run_next_at.is_some() || !self.run_queue.is_empty() {
                                ui.label(
                                    egui::RichText::new("Sedang menjalankan...")
                                        .color(ACCENT)
                                        .strong(),
                                );
                            } else {
                                ui.label(
                                    egui::RichText::new("Siap. Tekan dan lepaskan tombol untuk menjalankan teks.")
                                        .color(TEXT_SECONDARY),
                                );
                            }

                            ui.label(
                                egui::RichText::new(format!("Panjang teks: {} karakter", self.hold_text.chars().count()))
                                    .color(TEXT_PRIMARY),
                            );
                            if !self.run_queue.is_empty() {
                                ui.label(
                                    egui::RichText::new(format!("Antrean tersisa: {}", self.run_queue.len()))
                                        .color(TEXT_SECONDARY),
                                );
                            }
                            if !self.last_executed.is_empty() && self.last_executed == "help" {
                                ui.add_space(6.0);
                                ui.separator();
                                ui.label(
                                    egui::RichText::new(format!("Terakhir dijalankan: {}", self.last_executed))
                                        .strong()
                                        .size(18.0)
                                        .color(ACCENT),
                                );
                            }
                            ui.add_space(8.0);
                            ui.separator();
                            ui.label(egui::RichText::new("Riwayat Input").strong().color(ACCENT));
                            ui.add_space(4.0);
                            if self.log.is_empty() {
                                ui.label(egui::RichText::new("Belum ada riwayat.").color(TEXT_SECONDARY));
                            }
                            egui::ScrollArea::vertical().max_height(140.0).show(ui, |ui| {
                                for e in &self.log {
                                    ui.monospace(format!(
                                        "{}  {:<26} {}",
                                        bits_string(e.byte),
                                        e.label,
                                        e.byte
                                    ));
                                }
                            });
                        });
                    }
                    Mode::Morse => {
                        show_card(ui, "Mode Morse", |ui| {
                            ui.label(
                                egui::RichText::new("Tekan Spasi atau klik-tahan mouse: tekan pendek = titik, tekan panjang = garis.")
                                    .color(TEXT_SECONDARY)
                                    .size(14.0),
                            );
                            ui.label(
                                egui::RichText::new("Jeda 0,7 detik mengakhiri huruf; jeda 1,5 detik menambah spasi antar kata.")
                                    .color(TEXT_SECONDARY)
                                    .size(14.0),
                            );

                            ui.add_space(6.0);
                            let response =
                                ui.allocate_response(Vec2::new(300.0, 90.0), Sense::click_and_drag());
                            let pointer_down = response.is_pointer_button_down_on();
                            let space_down = ctx.input(|i| i.key_down(Key::Space));
                            let bind_down = self
                                .morse_bind_slots
                                .iter()
                                .zip(self.morse_bind_applied)
                                .filter(|(_, applied)| *applied)
                                .filter_map(|(k, _)| *k)
                                .any(|k| ctx.input(|i| i.key_down(k)));
                            self.update_morse_press(pointer_down || space_down || bind_down);

                            // Lamp morse dengan efek glow
                            let lamp_color = if self.morse_pressed {
                                Color32::from_rgb(255, 210, 40)
                            } else {
                                Color32::from_gray(45)
                            };
                            let painter = ui.painter_at(response.rect);
                            if self.morse_pressed {
                                painter.circle_filled(
                                    response.rect.center(),
                                    40.0,
                                    ACCENT_GLOW,
                                );
                            }
                            painter.circle_filled(response.rect.center(), 36.0, lamp_color);
                            painter.circle_stroke(
                                response.rect.center(),
                                37.0,
                                Stroke::new(2.0_f32, ACCENT),
                            );
                            painter.text(
                                response.rect.center(),
                                egui::Align2::CENTER_CENTER,
                                if self.morse_pressed { "NYALA" } else { "TEKAN" },
                                egui::FontId::proportional(16.0),
                                if self.morse_pressed { ACCENT_TEXT } else { TEXT_PRIMARY },
                            );

                            ui.add_space(12.0);
                            ui.separator();
                            ui.label(
                                egui::RichText::new(format!("Kode Morse: {}", self.morse_sequence))
                                    .strong()
                                    .size(19.0)
                                    .color(ACCENT),
                            );
                            ui.label(
                                egui::RichText::new(format!("Hasil: {}", self.morse_text))
                                    .strong()
                                    .size(22.0)
                                    .color(SUCCESS),
                            );
                            ui.horizontal(|ui| {
                                if ui.button("Selesaikan Huruf").clicked() {
                                    self.commit_morse_letter();
                                    self.morse_last_release = None;
                                }
                                if ui.button("Hapus Semua").clicked() {
                                    self.morse_sequence.clear();
                                    self.morse_text.clear();
                                    self.morse_last_release = None;
                                    self.morse_word_gap_committed = false;
                                }
                            });

                            ui.add_space(10.0);
                            ui.separator();

                            let kb_label = if self.show_keybind { "Sembunyikan Pengait Kunci" } else { "Tampilkan Pengait Kunci" };
                            if ui.button(kb_label).clicked() {
                                self.show_keybind = !self.show_keybind;
                            }

                            if self.show_keybind {
                                self.keybind_section(ui);
                            }

                            ui.add_space(10.0);
                            ui.separator();
                            ui.label(egui::RichText::new("Daftar Morse — Huruf (A–Z)").strong().color(ACCENT));
                            ui.add_space(6.0);
                            egui::Grid::new("morse_letters")
                                .num_columns(6)
                                .spacing([20.0, 6.0])
                                .show(ui, |ui| {
                                    for (index, (ch, code)) in MORSE_TABLE
                                        .iter()
                                        .filter(|(c, _)| c.is_ascii_alphabetic())
                                        .enumerate()
                                    {
                                        ui.label(egui::RichText::new(format!("{}", ch)).strong().color(TEXT_PRIMARY));
                                        ui.label(egui::RichText::new(format!("{:>5}", code)).monospace().color(SUCCESS));
                                        if (index + 1) % 6 == 0 {
                                            ui.end_row();
                                        }
                                    }
                                });

                            ui.add_space(10.0);
                            ui.separator();
                            ui.label(egui::RichText::new("Daftar Morse — Angka (0–9)").strong().color(ACCENT));
                            ui.add_space(6.0);
                            egui::Grid::new("morse_numbers")
                                .num_columns(6)
                                .spacing([20.0, 6.0])
                                .show(ui, |ui| {
                                    for (index, (ch, code)) in MORSE_TABLE
                                        .iter()
                                        .filter(|(c, _)| c.is_ascii_digit())
                                        .enumerate()
                                    {
                                        ui.label(egui::RichText::new(format!("{}", ch)).strong().color(TEXT_PRIMARY));
                                        ui.label(egui::RichText::new(format!("{:>5}", code)).monospace().color(SUCCESS));
                                        if (index + 1) % 6 == 0 {
                                            ui.end_row();
                                        }
                                    }
                                });

                            ui.add_space(10.0);
                            ui.separator();
                             ui.label(egui::RichText::new("Daftar Morse - Simbol & Tanda Baca").strong().color(ACCENT));
                            ui.add_space(6.0);
                            egui::Grid::new("morse_international")
                                .num_columns(6)
                                .spacing([20.0, 6.0])
                                .show(ui, |ui| {
                                    for (index, (ch, code)) in MORSE_INTERNATIONAL.iter().enumerate() {
                                        ui.label(egui::RichText::new(format!("{}", ch)).strong().color(TEXT_PRIMARY));
                                        ui.label(egui::RichText::new(format!("{:>5}", code)).monospace().color(SUCCESS));
                                        if (index + 1) % 6 == 0 {
                                            ui.end_row();
                                        }
                                    }
                                });
                        });
                    }
                }
            });

            if self.audio.is_none() {
                ui.colored_label(ERROR, "Perangkat audio tidak ditemukan (jalan tanpa suara).");
            }
            if self.gilrs.is_none() {
                ui.colored_label(ERROR, "Subsistem joystick tidak tersedia.");
            }
            });

        ctx.request_repaint(); // polling joystick + animasi lampu
    }
}

fn main() -> eframe::Result<()> {
    let opts = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1100.0, 900.0])
            .with_min_inner_size([800.0, 600.0])
            .with_title("Binary Morse"),
        ..Default::default()
    };
    eframe::run_native(
        "Binary Morse",
        opts,
        Box::new(|cc| {
        cc.egui_ctx.set_visuals(egui::Visuals::dark());
        let mut style = (*cc.egui_ctx.style()).clone();
        style.visuals.widgets.active.bg_fill = ACCENT;
        style.visuals.widgets.hovered.bg_fill = ACCENT;
        style.visuals.widgets.inactive.bg_fill = BG_CARD_HOVER;
        style.visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, ACCENT_TEXT);
        style.visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, ACCENT_TEXT);
        style.visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
        style.visuals.widgets.noninteractive.bg_fill = BG_CARD;
        style.visuals.window_fill = BG_DARK;
        style.visuals.panel_fill = BG_DARK;
        style.visuals.hyperlink_color = ACCENT;
        style.visuals.selection.bg_fill = ACCENT;
        style.visuals.selection.stroke = Stroke::new(1.0_f32, ACCENT_TEXT);
        style.spacing.button_padding = Vec2::new(12.0, 8.0);
        style.spacing.item_spacing = Vec2::new(10.0, 10.0);
        style.spacing.indent = 24.0;
        style.text_styles.get_mut(&egui::TextStyle::Body).unwrap().size = 14.0;
        style.text_styles.get_mut(&egui::TextStyle::Heading).unwrap().size = 20.0;
        style.text_styles.get_mut(&egui::TextStyle::Monospace).unwrap().size = 14.0;
        cc.egui_ctx.set_style(style);
        Ok(Box::new(App::new()))
    }),
    )
}
