mod devices;
mod ui;

use devices::{InputState, PadTracker};
use eframe::egui::{self, Color32, Event, Key, PointerButton, Rect, Sense, Stroke, Vec2};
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

// Pengaturan morse: bit "1" = dah (panjang), bit "0" = dit (pendek)
const DIT: f32 = 0.08;
const DAH: f32 = 0.24;
const GAP: f32 = 0.08;
const FREQ: f32 = 700.0;

// Ambang tahan tombol telegraph untuk membedakan titik dan garis
const MORSE_LONG_PRESS_SECS: f32 = 0.18;

// Jeda minimum antara menekan tombol kustom agar titik tidak terbaca sebagai garis
const MORSE_CUSTOM_KEY_INTERVAL_SECS: f32 = 0.15;
// Jeda yang mengakhiri satu huruf morse
const MORSE_LETTER_GAP_SECS: f32 = 0.7;
// Jeda yang dianggap spasi antar kata morse
const MORSE_WORD_GAP_SECS: f32 = 1.5;
// Jumlah riwayat input yang ditampilkan
const HISTORY_LIMIT: usize = 10;
// Jeda antar pengulangan di mode loop
const LOOP_PAUSE_SECS: f32 = 0.8;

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
    morse_custom_keys: [Option<Key>; 3],
    morse_custom_buffers: [String; 3],
    morse_custom_keys_dah: [Option<Key>; 3],
    morse_custom_buffers_dah: [String; 3],
    morse_custom_pressed: [bool; 3],
    morse_custom_dah_pressed: [bool; 3],
    morse_last_custom_time: Option<Instant>,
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
            morse_custom_keys: [None, None, None],
            morse_custom_buffers: ["".to_string(), "".to_string(), "".to_string()],
            morse_custom_keys_dah: [None, None, None],
            morse_custom_buffers_dah: ["".to_string(), "".to_string(), "".to_string()],
            morse_custom_pressed: [false, false, false],
            morse_custom_dah_pressed: [false, false, false],
            morse_last_custom_time: None,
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

    /// Langsung menambahkan simbol Morse ke urutan tanpa melalui deteksi tekanan tombol.
    fn add_morse_symbol(&mut self, symbol: char) {
        self.morse_sequence.push(symbol);
        let secs = if symbol == '-' { DAH } else { DIT };
        if let Some(a) = self.audio.as_mut() {
            a.play_beep(secs);
        }
        self.morse_last_release = Some(Instant::now());
        self.morse_word_gap_committed = false;
    }

    /// Menjalankan teks hold-and-release dari awal (dipanggil saat tombol dilepas).
    fn start_hold_run(&mut self) {
        self.run_queue.clear();
        self.queue_hold_text();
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
        self.morse_custom_pressed = [false, false, false];
        self.morse_custom_dah_pressed = [false, false, false];
        self.morse_last_custom_time = None;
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
        .find(|(_, code)| *code == sequence)
        .map(|(ch, _)| *ch)
}
impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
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
                    ui.heading("Riwayat");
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
            ui.heading("Input Biner dan Morse");

            let mut selected_mode = self.mode;
            let mode_row = ui.horizontal(|ui| {
                ui.label("Mode:");
                ui.radio_value(&mut selected_mode, Mode::Direct, "Input langsung");
                ui.radio_value(&mut selected_mode, Mode::HoldRelease, "Hold and release");
                ui.radio_value(&mut selected_mode, Mode::Morse, "Mode morse");
                ui.separator();
                ui.checkbox(&mut self.history_visible, "Tampilkan riwayat");
            });
            self.mode_area = mode_row.response.rect;
            if selected_mode != self.mode {
                self.reset_for_mode(selected_mode);
            }

            ui.separator();

            match self.mode {
                    Mode::Direct => {
                        ui.label("Tekan keyboard, klik mouse, atau gerakkan joystick.");
                        ui.label("Input diproses segera.");
                        ui.add_space(8.0);
                    }
                Mode::HoldRelease => {
                    ui.label(
                        "Tulis teks di bawah, lalu tahan tombol Release dan lepaskan \
                         untuk mulai menjalankan morse. Aktifkan loop agar input diulang \
                         terus sampai menekan tombol Berhenti.",
                    );
                    ui.add(
                        egui::TextEdit::singleline(&mut self.hold_text)
                            .hint_text("Tulis teks di sini")
                            .desired_width(380.0),
                    );
                    ui.checkbox(&mut self.loop_enabled, "Loop (ulang terus sampai Berhenti)");
                    ui.add_space(8.0);

                    let response =
                        ui.allocate_response(Vec2::new(300.0, 76.0), Sense::click_and_drag());
                    let down = response.is_pointer_button_down_on();
                    if down && !self.hold_holding {
                        self.hold_holding = true;
                    }
                    if !down && self.hold_holding {
                        self.hold_holding = false;
                        self.start_hold_run();
                    }

                    let bg = if self.hold_holding {
                        Color32::from_rgb(190, 60, 60)
                    } else {
                        Color32::from_rgb(70, 130, 80)
                    };
                    let painter = ui.painter_at(response.rect);
                    painter.rect_filled(response.rect, 10.0, bg);
                    painter.text(
                        response.rect.center(),
                        egui::Align2::CENTER_CENTER,
                        if self.hold_holding {
                            "MENAHAN..."
                        } else {
                            "TAHAN & LEPAS UNTUK JALANKAN"
                        },
                        egui::FontId::proportional(15.0),
                        Color32::WHITE,
                    );

                    ui.add_space(8.0);
                    if self.looping {
                        ui.horizontal(|ui| {
                            ui.colored_label(
                                Color32::from_rgb(120, 220, 160),
                                "Mode loop: teks diulang terus.",
                            );
                            if ui.button("Berhenti").clicked() {
                                self.stop_loop();
                            }
                        });
                    } else if self.hold_holding {
                        ui.colored_label(
                            Color32::from_rgb(230, 140, 140),
                            "Menahan: morse belum dijalankan. Lepaskan tombol untuk menjalankan.",
                        );
                    } else if self.run_next_at.is_some() || !self.run_queue.is_empty() {
                        ui.label("Menjalankan teks...");
                    } else {
                        ui.label("Siap. Tahan tombol lalu lepaskan untuk menjalankan teks.");
                    }

                    ui.label(format!(
                        "Teks ({} karakter): {}",
                        self.hold_text.chars().count(),
                        self.hold_text
                    ));
                    if !self.run_queue.is_empty() {
                        ui.label(format!("Sisa antrean: {}", self.run_queue.len()));
                    }
                }
                    Mode::Morse => {
                    ui.label(
                        "Tekan Space bar atau klik-tahan mouse: pendek = titik, panjang = garis.",
                    );
                    ui.label(
                        "Jeda 0.7 detik mengakhiri huruf; jeda 1.5 detik menambah spasi.",
                    );

                    ui.add_space(6.0);
                    ui.label(egui::RichText::new("bind key dot").strong());
                    ui.add_space(2.0);
                    for i in 0..3 {
                        ui.horizontal(|ui| {
                            ui.label(format!("Slot {}:", i + 1));
                            ui.text_edit_singleline(&mut self.morse_custom_buffers[i]);
                            // Batasi hanya 1 karakter (huruf atau angka)
                            if self.morse_custom_buffers[i].len() > 1 {
                                self.morse_custom_buffers[i].truncate(1);
                            }
                            if ui.button("Hapus").clicked() {
                                self.morse_custom_keys[i] = None;
                                self.morse_custom_buffers[i].clear();
                            }
                        });
                    }

                    ui.add_space(6.0);
                    ui.label(egui::RichText::new("bind key dash").strong());
                    ui.add_space(2.0);
                    for i in 0..3 {
                        ui.horizontal(|ui| {
                            ui.label(format!("Slot {}:", i + 1));
                            ui.text_edit_singleline(&mut self.morse_custom_buffers_dah[i]);
                            // Batasi hanya 1 karakter (huruf atau angka)
                            if self.morse_custom_buffers_dah[i].len() > 1 {
                                self.morse_custom_buffers_dah[i].truncate(1);
                            }
                            if ui.button("Hapus").clicked() {
                                self.morse_custom_keys_dah[i] = None;
                                self.morse_custom_buffers_dah[i].clear();
                            }
                        });
                    }

                    ui.add_space(6.0);
                    if ui.button("Apply semua kunci").clicked() {
                        for i in 0..3 {
                            if !self.morse_custom_buffers[i].is_empty() {
                                self.morse_custom_keys[i] = parse_custom_key(&self.morse_custom_buffers[i]);
                            }
                            if !self.morse_custom_buffers_dah[i].is_empty() {
                                self.morse_custom_keys_dah[i] = parse_custom_key(&self.morse_custom_buffers_dah[i]);
                            }
                        }
                    }

                    let response =
                        ui.allocate_response(Vec2::new(260.0, 80.0), Sense::click_and_drag());
                    let pointer_down = response.is_pointer_button_down_on();
                    let space_down = ctx.input(|i| i.key_down(Key::Space));
                    let custom_down = self.morse_custom_keys.iter().any(|&key| {
                        key.is_some_and(|k| ctx.input(|i| i.key_down(k)))
                    });

                    // Tombol pendek (titik) via custom key - trigger sekali saat ditekan
                    let now = Instant::now();
                    let can_trigger = self.morse_last_custom_time.map_or(true, |t| {
                        now.duration_since(t).as_secs_f32() >= MORSE_CUSTOM_KEY_INTERVAL_SECS
                    });
                    for i in 0..3 {
                        if let Some(key) = self.morse_custom_keys[i] {
                            let is_down = ctx.input(|i| i.key_down(key));
                            if is_down && !self.morse_custom_pressed[i] && !self.morse_pressed && can_trigger {
                                self.add_morse_symbol('.');
                                self.morse_last_custom_time = Some(now);
                            }
                            self.morse_custom_pressed[i] = is_down;
                        }
                    }
                    // Tombol panjang (garis) via custom key - trigger sekali saat ditekan
                    for i in 0..3 {
                        if let Some(key) = self.morse_custom_keys_dah[i] {
                            let is_down = ctx.input(|i| i.key_down(key));
                            if is_down && !self.morse_custom_dah_pressed[i] && !self.morse_pressed && can_trigger {
                                self.add_morse_symbol('-');
                                self.morse_last_custom_time = Some(now);
                            }
                            self.morse_custom_dah_pressed[i] = is_down;
                        }
                    }

                    self.update_morse_press(pointer_down || space_down || custom_down);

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

                    ui.add_space(10.0);
                    ui.separator();
                    ui.label("Daftar Morse:");

                    // Huruf
                    ui.label(egui::RichText::new("Huruf:").strong());
                    egui::Grid::new("morse_table_huruf")
                        .num_columns(3)
                        .spacing([18.0, 4.0])
                        .show(ui, |ui| {
                            let mut col = 0;
                            for (ch, code) in MORSE_TABLE.iter() {
                                if ch.is_ascii_alphabetic() {
                                    ui.monospace(format!("{}", ch));
                                    ui.monospace(format!("{:>5}", code));
                                    col += 1;
                                    if col % 3 == 0 {
                                        ui.end_row();
                                    }
                                }
                            }
                        });

                    ui.add_space(6.0);

                    // Angka
                    ui.label(egui::RichText::new("Angka:").strong());
                    egui::Grid::new("morse_table_angka")
                        .num_columns(3)
                        .spacing([18.0, 4.0])
                        .show(ui, |ui| {
                            let mut col = 0;
                            for (ch, code) in MORSE_TABLE.iter() {
                                if ch.is_ascii_digit() {
                                    ui.monospace(format!("{}", ch));
                                    ui.monospace(format!("{:>5}", code));
                                    col += 1;
                                    if col % 3 == 0 {
                                        ui.end_row();
                                    }
                                }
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

            }

            if self.mode == Mode::Direct {
                // Nama device joystick di baris paling atas kanan
                if let Some(pad) = self.pads.active_pad() {
                    ui.horizontal(|ui| {
                        ui.with_layout(egui::Layout::top_down(egui::Align::Max), |ui| {
                            ui.label(
                                egui::RichText::new(format!(
                                    "Jenis: {}  ({})",
                                    pad.kind.label(),
                                    pad.name
                                ))
                                .strong()
                                .color(egui::Color32::from_rgb(255, 210, 40)),
                            );
                        });
                    });
                }

                ui.add_space(6.0);
                ui.separator();

                let has_joystick = !self.pads.pads().is_empty();
                let panel_w = ((ui.available_width() - 24.0) * 0.60).max(150.0);
                let right_w = ((ui.available_width() - 24.0) * 0.40).max(100.0);
                let panel_h = 300.0;

                ui.horizontal(|ui| {
                    // Panel 1: Keyboard (lebih lebar)
                    let (kbd_rect, _) = ui.allocate_exact_size(
                        Vec2::new(panel_w, panel_h),
                        Sense::hover(),
                    );
                    ui.add_space(4.0);
                    keyboard_view::show(ui, &self.input, kbd_rect);

                    ui.add_space(12.0);

                    // Panel 2: Mouse dan Joystick di sebelah kanan, posisi sama (samping kiri-kanan, tinggi penuh)
                    let right_panel_h = panel_h;
                    let half_w = ((right_w - 12.0) / 2.0).max(80.0);

                    ui.vertical(|ui| {
                        ui.set_min_width(right_w);
                        ui.set_max_width(right_w);

                        ui.horizontal(|ui| {
                            ui.add_space(4.0);
                            let (mouse_rect, _) = ui.allocate_exact_size(
                                Vec2::new(half_w, right_panel_h),
                                Sense::hover(),
                            );
                            mouse_view::show(ui, &self.input, mouse_rect);

                            ui.add_space(12.0);

                            if has_joystick {
                                let (joy_rect, _) = ui.allocate_exact_size(
                                    Vec2::new(half_w, right_panel_h),
                                    Sense::hover(),
                                );
                                joystick_view::show(ui, &self.pads, joy_rect);
                            }
                        });
                    });
                });

                ui.add_space(6.0);

                if self.pads.pads().len() > 1 {
                    ui.label("Pilih joystick aktif:");
                    let mut activate_id: Option<usize> = None;
                    for pad in self.pads.pads() {
                        let is_active = Some(pad.id) == self.pads.active_pad().map(|p| p.id);
                        let label = format!("{} {}", if is_active { "●" } else { "○" }, pad.name);
                        if ui.selectable_label(is_active, label).clicked() {
                            activate_id = Some(pad.id);
                        }
                    }
                    if let Some(id) = activate_id {
                        self.pads.set_active(id);
                    }
                }
            }

            if self.audio.is_none() {
                ui.colored_label(Color32::LIGHT_RED, "Perangkat audio tidak ditemukan (tanpa suara).");
            }
            if self.gilrs.is_none() {
                ui.colored_label(Color32::LIGHT_RED, "Subsistem joystick tidak tersedia.");
            }
            });
        });

        ctx.request_repaint(); // polling joystick + animasi lampu
    }
}

/// Parse string satu karakter menjadi egui::Key. Hanya huruf atau angka tunggal.
fn parse_custom_key(s: &str) -> Option<Key> {
    let c = s.trim().chars().next()?;
    match c.to_ascii_uppercase() {
        '0' => Some(Key::Num0),
        '1' => Some(Key::Num1),
        '2' => Some(Key::Num2),
        '3' => Some(Key::Num3),
        '4' => Some(Key::Num4),
        '5' => Some(Key::Num5),
        '6' => Some(Key::Num6),
        '7' => Some(Key::Num7),
        '8' => Some(Key::Num8),
        '9' => Some(Key::Num9),
        'A' => Some(Key::A),
        'B' => Some(Key::B),
        'C' => Some(Key::C),
        'D' => Some(Key::D),
        'E' => Some(Key::E),
        'F' => Some(Key::F),
        'G' => Some(Key::G),
        'H' => Some(Key::H),
        'I' => Some(Key::I),
        'J' => Some(Key::J),
        'K' => Some(Key::K),
        'L' => Some(Key::L),
        'M' => Some(Key::M),
        'N' => Some(Key::N),
        'O' => Some(Key::O),
        'P' => Some(Key::P),
        'Q' => Some(Key::Q),
        'R' => Some(Key::R),
        'S' => Some(Key::S),
        'T' => Some(Key::T),
        'U' => Some(Key::U),
        'V' => Some(Key::V),
        'W' => Some(Key::W),
        'X' => Some(Key::X),
        'Y' => Some(Key::Y),
        'Z' => Some(Key::Z),
        _ => None,
    }
}

fn main() -> eframe::Result<()> {
    let opts = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([1060.0, 860.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Binary Morse",
        opts,
        Box::new(|_cc| Ok(Box::new(App::new()))),
    )
}
