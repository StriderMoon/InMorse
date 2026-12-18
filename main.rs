use eframe::egui::{self, Color32, Event, Key, PointerButton, Sense, Stroke, Vec2};
use gilrs::{EventType, Gilrs};
use rodio::{
    source::{SineWave, Source, Zero},
    OutputStream, OutputStreamHandle, Sink,
};
use std::{
    collections::{HashMap, VecDeque},
    time::{Duration, Instant},
};

// Pengaturan morse: bit "1" = dah (panjang), bit "0" = dit (pendek)
const DIT: f32 = 0.08;
const DAH: f32 = 0.24;
const GAP: f32 = 0.08;
const FREQ: f32 = 700.0;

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
    hold_active: bool,
    morse_pressed: bool,
    morse_press_started: Option<Instant>,
    morse_sequence: String,
    morse_text: String,
    morse_last_release: Option<Instant>,
    morse_word_gap_committed: bool,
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
            hold_active: false,
            morse_pressed: false,
            morse_press_started: None,
            morse_sequence: String::new(),
            morse_text: String::new(),
            morse_last_release: None,
            morse_word_gap_committed: false,
        }
    }

    fn handle_input(&mut self, label: String, byte: u8) {
        match self.mode {
            Mode::Direct => self.trigger(label, byte),
            Mode::HoldRelease => {}
            Mode::Morse => {}
        }
    }

    fn trigger(&mut self, label: String, byte: u8) {
        if let Some(a) = self.audio.as_mut() {
            a.play(byte);
        }
        self.log.push_front(LogEntry { label: label.clone(), byte });
        self.log.truncate(10);
        self.current = Some((label, byte, Instant::now()));
    }

    fn run_next(&mut self) {
        let Some(entry) = self.run_queue.pop_front() else {
            self.run_next_at = None;
            return;
        };
        let duration = bit_schedule(entry.byte)
            .last()
            .map(|(_, _, end)| end + GAP)
            .unwrap_or(0.0);
        self.trigger(entry.label, entry.byte);
        self.run_next_at = Some(Instant::now() + Duration::from_secs_f32(duration));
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
        if elapsed >= 0.7 && !self.morse_sequence.is_empty() {
            self.commit_morse_letter();
        }
        if elapsed >= 1.5
            && !self.morse_word_gap_committed
            && self.morse_text.chars().next().is_some()
            && !self.morse_text.ends_with(' ')
        {
            self.morse_text.push(' ');
            self.morse_word_gap_committed = true;
        }
    }

    fn poll_gamepad(&mut self) {
        let mut events = Vec::new();
        if let Some(g) = self.gilrs.as_mut() {
            while let Some(ev) = g.next_event() {
                events.push(ev.event);
            }
        }
        for ev in events {
            match ev {
                EventType::ButtonPressed(btn, code) => {
                    let id = code.into_u32();
                    self.handle_input(format!("Joystick tombol {:?}", btn), (id & 0xFF) as u8);
                }
                EventType::AxisChanged(axis, value, code) => {
                    let id = code.into_u32();
                    let active = value.abs() > 0.6;
                    let was = *self.axis_active.get(&id).unwrap_or(&false);
                    if active && !was {
                        self.handle_input(format!("Joystick axis {:?}", axis), (id & 0xFF) as u8);
                    }
                    self.axis_active.insert(id, active);
                }
                _ => {}
            }
        }
    }

    fn poll_keyboard_mouse(&mut self, ctx: &egui::Context) {
        let mut triggers: Vec<(String, u8)> = Vec::new();
        ctx.input(|i| {
            for e in &i.events {
                match e {
                    Event::Text(t) => {
                        if let Some(c) = t.chars().next() {
                            triggers.push((format!("Keyboard '{}'", c), (c as u32 & 0xFF) as u8));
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
                            triggers.push((format!("Keyboard {:?}", key), b));
                        }
                    }
                    Event::PointerButton { button, pressed: true, .. } => {
                        let (name, b) = match button {
                            PointerButton::Primary => ("Mouse kiri", 1),
                            PointerButton::Secondary => ("Mouse kanan", 2),
                            PointerButton::Middle => ("Mouse tengah", 3),
                            PointerButton::Extra1 => ("Mouse extra 1", 4),
                            PointerButton::Extra2 => ("Mouse extra 2", 5),
                        };
                        triggers.push((name.to_string(), b));
                    }
                    _ => {}
                }
            }
        });
        for (l, b) in triggers {
            self.handle_input(l, b);
        }
    }
}

fn bits_string(byte: u8) -> String {
    format!("{:08b}", byte)
}

fn morse_decode(sequence: &str) -> Option<char> {
    match sequence {
        ".-" => Some('A'),
        "-..." => Some('B'),
        "-.-." => Some('C'),
        "-.." => Some('D'),
        "." => Some('E'),
        "..-." => Some('F'),
        "--." => Some('G'),
        "...." => Some('H'),
        ".." => Some('I'),
        ".---" => Some('J'),
        "-.-" => Some('K'),
        ".-.." => Some('L'),
        "--" => Some('M'),
        "-." => Some('N'),
        "---" => Some('O'),
        ".--." => Some('P'),
        "--.-" => Some('Q'),
        ".-." => Some('R'),
        "..." => Some('S'),
        "-" => Some('T'),
        "..-" => Some('U'),
        "...-" => Some('V'),
        ".--" => Some('W'),
        "-..-" => Some('X'),
        "-.--" => Some('Y'),
        "--.." => Some('Z'),
        "-----" => Some('0'),
        ".----" => Some('1'),
        "..---" => Some('2'),
        "...--" => Some('3'),
        "....-" => Some('4'),
        "....." => Some('5'),
        "-...." => Some('6'),
        "--..." => Some('7'),
        "---.." => Some('8'),
        "----." => Some('9'),
        _ => None,
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if self.mode != Mode::Morse {
            self.poll_gamepad();
            self.poll_keyboard_mouse(ctx);
        }

        if self.mode == Mode::Collect {
            if let Some(next_at) = self.run_next_at {
                if Instant::now() >= next_at {
                    self.run_next_at = None;
                    self.run_next();
                }
            }
        }
        if self.mode == Mode::Morse {
            self.update_morse_timing();
        }

        egui::CentralPanel::default().show(ctx, |ui| {
            ui.heading("Input Biner dan Morse");

            let mut selected_mode = self.mode;
            ui.horizontal(|ui| {
                ui.label("Mode:");
                ui.radio_value(&mut selected_mode, Mode::Direct, "Input langsung");
                ui.radio_value(
                    &mut selected_mode,
                    Mode::Collect,
                    "Kumpulkan lalu jalankan",
                );
                ui.radio_value(&mut selected_mode, Mode::Morse, "Mode morse");
            });
            if selected_mode != self.mode {
                self.mode = selected_mode;
                self.run_queue.clear();
                self.run_next_at = None;
                self.morse_pressed = false;
                self.morse_press_started = None;
            }

            ui.separator();

            match self.mode {
                Mode::Direct => {
                    ui.label("Tekan keyboard, klik mouse, atau gerakkan joystick.");
                    ui.label("Input diproses segera.");
                }
                Mode::Collect => {
                    ui.label("Input dikumpulkan. Tekan Jalankan setelah selesai memasukkan.");
                    ui.label(format!("Input terkumpul: {}", self.pending.len()));
                    for (index, entry) in self.pending.iter().enumerate() {
                        ui.monospace(format!(
                            "{}. {}  {:08b} ({})",
                            index + 1,
                            entry.label,
                            entry.byte,
                            entry.byte
                        ));
                    }
                    ui.horizontal(|ui| {
                        if ui.button("Jalankan input terkumpul").clicked() {
                            self.run_queue.extend(self.pending.drain(..));
                            if self.run_next_at.is_none() && !self.run_queue.is_empty() {
                                self.run_next_at = Some(Instant::now());
                            }
                        }
                        if ui.button("Hapus input terkumpul").clicked() {
                            self.pending.clear();
                        }
                    });
                }
                Mode::Morse => {
                    ui.label("Tahan tombol telegraph: pendek = titik, panjang = garis.");
                    ui.label("Jeda 0.7 detik mengakhiri huruf; jeda 1.5 detik menambah spasi.");

                    let response =
                        ui.allocate_response(Vec2::new(220.0, 80.0), Sense::click_and_drag());
                    let pointer_down = ctx.input(|i| i.pointer.primary_down());
                    let hovered = response.hovered();
                    let now = Instant::now();

                    if hovered && pointer_down && !self.morse_pressed {
                        self.morse_pressed = true;
                        self.morse_press_started = Some(now);
                        self.morse_last_release = None;
                        self.morse_word_gap_committed = false;
                    }

                    if self.morse_pressed && (!pointer_down || !hovered) {
                        if let Some(started) = self.morse_press_started {
                            let symbol = if started.elapsed().as_secs_f32() >= 0.18 {
                                '-'
                            } else {
                                '.'
                            };
                            self.morse_sequence.push(symbol);
                        }
                        self.morse_pressed = false;
                        self.morse_press_started = None;
                        self.morse_last_release = Some(now);
                        self.morse_word_gap_committed = false;
                    }

                    let lamp_color = if self.morse_pressed {
                        Color32::from_rgb(255, 210, 40)
                    } else {
                        Color32::from_gray(55)
                    };
                    let painter = ui.painter_at(response.rect);
                    painter.circle_filled(response.rect.center(), 34.0, lamp_color);
                    painter.text(
                        response.rect.center(),
                        egui::Align2::CENTER_CENTER,
                        if self.morse_pressed { "NYALA" } else { "TAHAN" },
                        egui::FontId::proportional(15.0),
                        Color32::WHITE,
                    );

                    ui.add_space(12.0);
                    ui.monospace(format!("Urutan saat ini: {}", self.morse_sequence));
                    ui.label(format!("Hasil Morse: {}", self.morse_text));
                    ui.horizontal(|ui| {
                        if ui.button("Selesai huruf").clicked() {
                            self.commit_morse_letter();
                            self.morse_last_release = None;
                        }
                        if ui.button("Hapus hasil").clicked() {
                            self.morse_sequence.clear();
                            self.morse_text.clear();
                            self.morse_last_release = None;
                            self.morse_word_gap_committed = false;
                        }
                    });
                }
            }

            if self.mode != Mode::Morse {
                let (label, byte, started) = match &self.current {
                    Some((l, b, t)) => (l.clone(), *b, Some(*t)),
                    None => ("(belum ada input)".to_string(), 0u8, None),
                };

                ui.label(egui::RichText::new(&label).size(20.0));
                ui.label(
                    egui::RichText::new(format!(
                        "Biner: {}    Desimal: {}    Hex: 0x{:02X}",
                        bits_string(byte),
                        byte,
                        byte
                    ))
                    .monospace()
                    .size(18.0),
                );
                ui.add_space(12.0);

                let sounding: Option<usize> = started.and_then(|s| {
                    let t = s.elapsed().as_secs_f32();
                    bit_schedule(byte)
                        .iter()
                        .position(|(_, a, b)| t >= *a && t < *b)
                });

                let (rect, _) =
                    ui.allocate_exact_size(Vec2::new(8.0 * 64.0, 70.0), Sense::hover());
                let painter = ui.painter_at(rect);
                for i in 0..8 {
                    let bit = (byte >> (7 - i)) & 1 == 1;
                    let center =
                        rect.left_center() + Vec2::new(32.0 + i as f32 * 64.0, 0.0);
                    if bit {
                        painter.circle_filled(
                            center,
                            30.0,
                            Color32::from_rgba_unmultiplied(255, 200, 0, 70),
                        );
                        painter.circle_filled(center, 22.0, Color32::from_rgb(255, 210, 40));
                    } else {
                        painter.circle_filled(center, 22.0, Color32::from_gray(45));
                    }
                    if sounding == Some(i) {
                        painter.circle_stroke(
                            center,
                            27.0,
                            Stroke::new(3.0_f32, Color32::WHITE),
                        );
                    }
                    painter.text(
                        center + Vec2::new(0.0, 40.0),
                        egui::Align2::CENTER_CENTER,
                        if bit { "1" } else { "0" },
                        egui::FontId::monospace(14.0),
                        Color32::GRAY,
                    );
                }

                ui.add_space(20.0);
                ui.separator();
                ui.label("Riwayat:");
                for e in &self.log {
                    ui.monospace(format!(
                        "{}  {:<26} {}",
                        bits_string(e.byte),
                        e.label,
                        e.byte
                    ));
                }
            }

            if self.audio.is_none() {
                ui.colored_label(Color32::LIGHT_RED, "Perangkat audio tidak ditemukan (tanpa suara).");
            }
            if self.gilrs.is_none() {
                ui.colored_label(Color32::LIGHT_RED, "Subsistem joystick tidak tersedia.");
            }
        });

        ctx.request_repaint(); // polling joystick + animasi lampu
    }
}

fn main() -> eframe::Result<()> {
    let opts = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([620.0, 520.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Binary Morse",
        opts,
        Box::new(|_cc| Ok(Box::new(App::new()))),
    )
}
