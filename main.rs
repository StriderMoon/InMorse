mod devices;
mod ui;

use devices::{InputState, PadTracker};
use eframe::egui::{
    self, Color32, Event, Key, PointerButton, Pos2, Rect, Sense, Stroke, Vec2,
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
const BG_DARK: Color32 = Color32::from_rgb(10, 12, 16);
const BG_CARD: Color32 = Color32::from_rgb(18, 22, 28);
const BG_CARD_HOVER: Color32 = Color32::from_rgb(26, 32, 40);
const ACCENT: Color32 = Color32::from_rgb(255, 196, 54);
const ACCENT_TEXT: Color32 = Color32::from_rgb(10, 12, 16);
const ORANGE: Color32 = Color32::from_rgb(255, 140, 0);
const ORANGE_DARK: Color32 = Color32::from_rgb(204, 102, 0);
const SUCCESS: Color32 = Color32::from_rgb(120, 220, 160);
const YELLOW: Color32 = Color32::from_rgb(255, 215, 0);
const WARNING: Color32 = Color32::from_rgb(255, 160, 60);
const ERROR: Color32 = Color32::from_rgb(255, 90, 90);
const GRAY: Color32 = Color32::from_rgb(120, 130, 145);
const TEXT_PRIMARY: Color32 = Color32::from_rgb(230, 234, 242);
const TEXT_SECONDARY: Color32 = Color32::from_rgb(150, 160, 175);
const BORDER: Color32 = Color32::from_rgb(70, 80, 95);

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
    MainMenu,
    Direct,
    HoldRelease,
    Morse,
    Game,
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
    show_keybind: bool,
    game_show_keybind: bool,
    last_executed: String,
    // Game state (Artillery Morse)
    game_started: bool,
    game_start_time: Option<Instant>,
    game_enemy_count: usize,
    game_enemies: Vec<(u8, u8, u8, u8)>, // (large_row, large_col, small_row, small_col) 0-indexed
    game_dead_enemies: Vec<(u8, u8, u8, u8)>,
    game_misses: Vec<(u8, u8, u8, u8)>,
    game_over: bool,
    game_message: String,
    game_coord_text: String,
    game_morse_sequence: String,
    game_morse_pressed: bool,
    game_morse_press_started: Option<Instant>,
    game_morse_last_release: Option<Instant>,
    game_guide_hx: f32,
    game_guide_vy: f32,
    game_final_elapsed: Option<f32>,
}

/// Bungkus konten di dalam kartu dengan latar gelap dan sudut tajam.
fn show_card<F: FnOnce(&mut egui::Ui)>(ui: &mut egui::Ui, title: &str, f: F) {
    let rect = ui.max_rect();
    let painter = ui.painter();
    let corner_len = 8.0;
    let stroke = Stroke::new(1.5_f32, ACCENT);
    // Corner brackets
    let corners = [
        (Pos2::new(rect.left(), rect.top()), Pos2::new(rect.left() + corner_len, rect.top()), Pos2::new(rect.left(), rect.top() + corner_len)),
        (Pos2::new(rect.right(), rect.top()), Pos2::new(rect.right() - corner_len, rect.top()), Pos2::new(rect.right(), rect.top() + corner_len)),
        (Pos2::new(rect.left(), rect.bottom()), Pos2::new(rect.left() + corner_len, rect.bottom()), Pos2::new(rect.left(), rect.bottom() - corner_len)),
        (Pos2::new(rect.right(), rect.bottom()), Pos2::new(rect.right() - corner_len, rect.bottom()), Pos2::new(rect.right(), rect.bottom() - corner_len)),
    ];
    for (center, h, v) in corners {
        painter.line_segment([center, h], stroke);
        painter.line_segment([center, v], stroke);
    }
    egui::Frame::none()
        .fill(BG_CARD)
        .rounding(egui::Rounding::same(2.0))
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
            mode: Mode::MainMenu,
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
            show_keybind: false,
            game_show_keybind: false,
            last_executed: String::new(),
            game_started: false,
            game_start_time: None,
            game_enemy_count: 3,
            game_enemies: spawn_initial_enemies(3),
            game_dead_enemies: Vec::new(),
            game_misses: Vec::new(),
            game_over: false,
            game_message: String::new(),
            game_coord_text: String::new(),
            game_morse_sequence: String::new(),
            game_morse_pressed: false,
            game_morse_press_started: None,
            game_morse_last_release: None,
            game_guide_hx: 0.0,
            game_guide_vy: 0.0,
            game_final_elapsed: None,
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

    /// Proses tembakan pemain dalam mode game: cek koin, hit/miss, gerakkan musuh jika miss.
    fn process_game_shot(&mut self) {
        let coord = self.game_coord_text.trim();
        let target = match parse_game_coordinate(coord) {
            Some(t) => t,
            None => {
                self.game_coord_text.clear();
                self.game_morse_sequence.clear();
                return;
            }
        };
        self.game_coord_text.clear();
        self.game_morse_sequence.clear();

        let (tlr, tlc, tsr, tsc) = target;
        let mut hit = false;
        if let Some(idx) = self.game_enemies.iter().position(|e| *e == (tlr, tlc, tsr, tsc)) {
            let dead = self.game_enemies.remove(idx);
            self.game_dead_enemies.push(dead);
            hit = true;
        }

        if hit {
            self.game_message = format!(
                "DIRECT HIT! Enemy at X:{}-{} Y:{}-{} NEUTRALIZED.",
                (b'A' + tlr) as char, tsr, (b'A' + tlc) as char, tsc
            );
        } else {
            self.game_misses.push((tlr, tlc, tsr, tsc));
            self.game_message = format!(
                "MISS! Coordinates X:{}-{} Y:{}-{}! Enemy repositioned.",
                (b'A' + tlr) as char, tsr, (b'A' + tlc) as char, tsc
            );
            // Gerakkan setiap musuh secara acak
            use std::collections::HashSet;
            let mut seed: u32 = 98765;
            let mut moved: Vec<(u8, u8, u8, u8)> = Vec::new();
            let mut seen: HashSet<(u8, u8, u8, u8)> = HashSet::new();
            for (lr, lc, sr, sc) in &self.game_enemies {
                seed = seed.wrapping_mul(1103515245).wrapping_add(12345);
                let nlr = (*lr + (seed % 3) as u8) % 9;
                seed = seed.wrapping_mul(1103515245).wrapping_add(12345);
                let nlc = (*lc + (seed % 3) as u8) % 9;
                seed = seed.wrapping_mul(1103515245).wrapping_add(12345);
                let nsr = (*sr + (seed % 3) as u8) % 10;
                seed = seed.wrapping_mul(1103515245).wrapping_add(12345);
                let nsc = (*sc + (seed % 3) as u8) % 10;
                let mut newpos = (nlr, nlc, nsr, nsc);
                if !seen.insert(newpos) {
                    // Tabrakan: cari posisi kosong
                    for attempt in 0..20 {
                        seed = seed.wrapping_mul(1103515245).wrapping_add(12345);
                        let alt = (
                            (*lr + attempt as u8) % 9,
                            (*lc + attempt as u8) % 9,
                            (*sr + attempt as u8) % 10,
                            (*sc + attempt as u8) % 10,
                        );
                        if seen.insert(alt) {
                            newpos = alt;
                            break;
                        }
                    }
                }
                moved.push(newpos);
            }
            self.game_enemies = moved;
        }

        if self.game_enemies.is_empty() {
            self.game_over = true;
            self.game_started = false;
            if let Some(start) = self.game_start_time {
                self.game_final_elapsed = Some(start.elapsed().as_secs_f32());
            }
            self.game_message = "ALL ENEMIES NEUTRALIZED! MISSION ACCOMPLISHED.".to_string();
        }
    }

    /// Tampilan menu utama untuk memilih mode aplikasi.
    fn show_main_menu(&mut self, ui: &mut egui::Ui) {
        show_card(ui, "TERMINAL", |ui| {
            ui.add_space(8.0);
            ui.label(
                egui::RichText::new("TERMINAL")
                    .strong()
                    .size(24.0)
                    .color(ACCENT),
            );
            ui.add_space(16.0);
            ui.set_min_width(320.0);
            ui.vertical_centered(|ui| {
                if ui
                    .add(
                        egui::Button::new(
                            egui::RichText::new("DIRECT INPUT").strong().size(16.0).color(ORANGE),
                        )
                        .min_size(Vec2::new(260.0, 40.0)),
                    )
                    .clicked()
                {
                    self.reset_for_mode(Mode::Direct);
                }
                ui.add_space(8.0);
                if ui
                    .add(
                        egui::Button::new(
                            egui::RichText::new("HOLD & RELEASE").strong().size(16.0).color(ORANGE),
                        )
                        .min_size(Vec2::new(260.0, 40.0)),
                    )
                    .clicked()
                {
                    self.reset_for_mode(Mode::HoldRelease);
                }
                ui.add_space(8.0);
                if ui
                    .add(
                        egui::Button::new(egui::RichText::new("MORSE CODE").strong().size(16.0).color(ORANGE))
                            .min_size(Vec2::new(260.0, 40.0)),
                    )
                    .clicked()
                {
                    self.reset_for_mode(Mode::Morse);
                }
                ui.add_space(8.0);
                if ui
                    .add(
                        egui::Button::new(
                            egui::RichText::new("ARTILLERY MORSE").strong().size(16.0).color(ORANGE),
                        )
                        .min_size(Vec2::new(260.0, 40.0)),
                    )
                    .clicked()
                {
                    self.reset_for_mode(Mode::Game);
                }
                ui.add_space(16.0);
                ui.label(
                    egui::RichText::new("SELECT MODULE")
                        .color(TEXT_SECONDARY)
                        .size(13.0),
                );
            });
        });
    }

    /// Tampilan mode Game (Artillery Morse) tanpa ScrollArea agar muat di satu layar.
    fn show_game(&mut self, ctx: &egui::Context, ui: &mut egui::Ui) {
        show_card(ui, "Artillery Morse — Target Musuh", |ui| {
            if self.game_over {
                ui.label(
                    egui::RichText::new("SEMUA MUSUH TERHANCUR")
                        .strong()
                        .size(24.0)
                        .color(SUCCESS),
                );
                ui.label(
                    egui::RichText::new(&self.game_message)
                        .size(16.0)
                        .color(TEXT_PRIMARY),
                );
                if let Some(elapsed) = self.game_final_elapsed {
                    ui.label(
                        egui::RichText::new(format!("TOTAL TIME: {:.1} SEC", elapsed))
                            .size(14.0)
                            .color(TEXT_SECONDARY),
                    );
                } else if let Some(start) = self.game_start_time {
                    let elapsed = start.elapsed().as_secs_f32();
                    ui.label(
                        egui::RichText::new(format!("TOTAL TIME: {:.1} SEC", elapsed))
                            .size(14.0)
                            .color(TEXT_SECONDARY),
                    );
                }
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    if ui.button("RESTART").clicked() {
                        self.game_started = true;
                        self.game_start_time = Some(Instant::now());
                        self.game_enemies = spawn_initial_enemies(self.game_enemy_count);
                        self.game_over = false;
                        self.game_message = String::new();
                        self.game_coord_text = String::new();
                        self.game_morse_sequence = String::new();
                        self.game_final_elapsed = None;
                    }
                    if ui.button("REPOSITION ENEMIES").clicked() {
                        self.game_enemies = spawn_initial_enemies(self.game_enemy_count);
                        self.game_message = String::new();
                    }
                    if ui.button("EXIT GAME").clicked() {
                        self.mode = Mode::Direct;
                        self.game_over = false;
                    }
                });
                return;
            }

            if !self.game_started {
                ui.label(
                    egui::RichText::new("Artillery Morse — Target Musuh")
                        .strong()
                        .color(ACCENT)
                        .size(18.0),
                );
                ui.add_space(8.0);
                ui.label("Jumlah musuh:");
                ui.add(
                    egui::DragValue::new(&mut self.game_enemy_count)
                        .range(1..=50)
                        .speed(1.0),
                );
                ui.add_space(12.0);
                if ui.button("INITIATE").clicked() {
                    self.game_started = true;
                    self.game_start_time = Some(Instant::now());
                    self.game_enemies = spawn_initial_enemies(self.game_enemy_count);
                    self.game_dead_enemies.clear();
                    self.game_misses.clear();
                    self.game_message = String::new();
                    self.game_coord_text = String::new();
                    self.game_morse_sequence = String::new();
                }
                ui.add_space(12.0);
                ui.label(
                    egui::RichText::new("Ketik koordinat 4 karakter dengan Morse, input akan dikirim otomatis.")
                        .color(TEXT_SECONDARY)
                        .size(12.0),
                );
                return;
            }

            // Tombol keluar game di kiri atas layar saat permainan berlangsung.
            ui.horizontal(|ui| {
                if ui.button("EXIT TO MENU").clicked() {
                    self.mode = Mode::MainMenu;
                    self.game_over = false;
                    self.game_started = false;
                    self.game_start_time = None;
                    self.game_final_elapsed = None;
                    self.game_message = String::new();
                }
            });
            ui.add_space(8.0);

            if let Some(start) = self.game_start_time {
                let elapsed = start.elapsed().as_secs_f32();
                ui.label(
                        egui::RichText::new(format!("TIME: {:.1} SEC", elapsed))
                        .strong()
                        .color(ACCENT),
                );
                ui.add_space(6.0);
            }

            // Petunjuk
            ui.label(
                egui::RichText::new("Enter fire coordinate using Morse code.")
                    .color(TEXT_SECONDARY)
                    .size(14.0),
            );
            ui.label(
                egui::RichText::new("Format: 4 chars ([ROW BIG A-I][ROW SMALL 0-9][COL BIG A-I][COL SMALL 0-9]), e.g. A4H3")
                    .color(TEXT_SECONDARY)
                    .size(12.0)
                    .italics(),
            );
            ui.label(
                egui::RichText::new(format!("ENEMIES REMAINING: {}", self.game_enemies.len()))
                    .strong()
                    .color(if self.game_enemies.len() <= 1 { WARNING } else { TEXT_PRIMARY }),
            );
            if !self.game_message.is_empty() {
                ui.label(
                    egui::RichText::new(&self.game_message)
                        .size(14.0)
                        .color(if self.game_message.contains("Tembakan") && self.game_message.contains("tepat") { SUCCESS } else { WARNING }),
                );
            }
            ui.horizontal(|ui| {
            if ui.button("END GAME").clicked() {
                self.game_over = true;
                self.game_started = false;
                if let Some(start) = self.game_start_time {
                    self.game_final_elapsed = Some(start.elapsed().as_secs_f32());
                }
                self.game_message = "Game ended by player.".to_string();
            }
            });
            ui.add_space(8.0);

            ui.add_space(12.0);
            ui.separator();
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(
                        egui::RichText::new("Battle Map 9x9 (Each Cell Contains 10x10 Grid)")
                            .strong()
                            .color(ACCENT),
                    );
                    ui.add_space(6.0);

                    // Render peta 9x9 besar, masing-masing berisi grid kecil 10x10.
                    // Label huruf/angka diletakkan di luar grid (atas dan kiri).
                    let cell_size = 7.0;
                    let large_cell_size = cell_size * 10.0;
                    let gap = 3.0;
                    let total_size = large_cell_size * 9.0 + gap * 8.0;
                    let margin = 16.0;
                    let label_space = 16.0;

                    let (map_rect, _) = ui.allocate_exact_size(
                        Vec2::new(
                            total_size + margin * 2.0,
                            total_size + label_space + margin,
                        ),
                        Sense::hover(),
                    );
                    let painter = ui.painter_at(map_rect);
                    let grid_left = map_rect.left() + margin;
                    let grid_top = map_rect.top() + label_space + margin;

                    for lc in 0..9u8 {
                        let cx =
                            grid_left + lc as f32 * (large_cell_size + gap) + large_cell_size / 2.0;
                        painter.text(
                            Pos2::new(cx, map_rect.top() + 10.0),
                            egui::Align2::CENTER_TOP,
                            format!("{}", (b'A' + lc) as char),
                            egui::FontId::proportional(10.0),
                            ORANGE,
                        );
                    }
                    for lr in 0..9u8 {
                        let cy = grid_top
                            + lr as f32 * (large_cell_size + gap)
                            + large_cell_size / 2.0;
                        let letter = (b'A' + lr) as char;
                        painter.text(
                            Pos2::new(map_rect.left() + 10.0, cy),
                            egui::Align2::LEFT_CENTER,
                            letter.to_string(),
                            egui::FontId::proportional(10.0),
                            ORANGE,
                        );
                    }

                    for lr in 0..9u8 {
                        for lc in 0..9u8 {
                            let large_x = grid_left + lc as f32 * (large_cell_size + gap);
                            let large_y = grid_top + lr as f32 * (large_cell_size + gap);
                            painter.rect_stroke(
                                Rect::from_min_size(
                                    Pos2::new(large_x, large_y),
                                    Vec2::splat(large_cell_size),
                                ),
                                2.0,
                                Stroke::new(1.0_f32, ORANGE),
                            );

                            for sr in 0..10u8 {
                                for sc in 0..10u8 {
                                    let rect = small_cell_rect(large_x, large_y, cell_size, sr, sc);
                                    painter.rect_stroke(rect, 0.0, Stroke::new(0.5_f32, ORANGE_DARK));
                                }
                            }

                            for sr in 0..10u8 {
                                painter.text(
                                    Pos2::new(
                                        large_x + 1.0,
                                        large_y + (sr as f32 + 0.5) * cell_size,
                                    ),
                                    egui::Align2::LEFT_CENTER,
                                    (sr).to_string(),
                                    egui::FontId::proportional(6.0),
                                    ORANGE_DARK,
                                );
                            }
                            for sc in 0..10u8 {
                                painter.text(
                                    Pos2::new(
                                        large_x + (sc as f32 + 0.5) * cell_size,
                                        large_y + 1.0,
                                    ),
                                    egui::Align2::CENTER_TOP,
                                    (sc).to_string(),
                                    egui::FontId::proportional(6.0),
                                    ORANGE_DARK,
                                );
                            }

                            for (elr, elc, esr, esc) in &self.game_enemies {
                                if *elr == lr && *elc == lc {
                                    let center =
                                        enemy_center(large_x, large_y, cell_size, *esr, *esc);
                                    painter.circle_filled(center, cell_size / 2.5, ERROR);
                                }
                            }
                            for (dlr, dlc, dsr, dsc) in &self.game_dead_enemies {
                                if *dlr == lr && *dlc == lc {
                                    let center =
                                        enemy_center(large_x, large_y, cell_size, *dsr, *dsc);
                                    painter.circle_filled(center, cell_size / 2.5, GRAY);
                                }
                            }
                            for (mlr, mlc, msr, msc) in &self.game_misses {
                                if *mlr == lr && *mlc == lc {
                                    let center =
                                        enemy_center(large_x, large_y, cell_size, *msr, *msc);
                                    let r = cell_size / 2.0;
                                    painter.line_segment(
                                        [
                                            Pos2::new(center.x - r, center.y - r),
                                            Pos2::new(center.x + r, center.y + r),
                                        ],
                                        Stroke::new(1.5_f32, ERROR),
                                    );
                                    painter.line_segment(
                                        [
                                            Pos2::new(center.x - r, center.y + r),
                                            Pos2::new(center.x + r, center.y - r),
                                        ],
                                        Stroke::new(1.5_f32, ERROR),
                                    );
                                }
                            }
                        }
                    }

                    // Garis penunjuk koordinat yang sedang dimasukkan (animasi dari tepi grid menuju koordinat).
                    let line_color = Color32::WHITE;
                    let coord_text = self.game_coord_text.as_str();
                    let (h_seg, v_seg, dot) = coordinate_guides(
                        coord_text,
                        grid_left,
                        grid_top,
                        large_cell_size,
                        cell_size,
                        gap,
                    );

                    // Ujung garis bergerak dari tepi grid menuju koordinat yang dimasukkan.
                    let target_hx = h_seg.as_ref().map(|(_, e)| e.x).unwrap_or(grid_left);
                    let target_vy = v_seg.as_ref().map(|(_, e)| e.y).unwrap_or(grid_top);
                    if h_seg.is_none() {
                        self.game_guide_hx = target_hx;
                    } else {
                        self.game_guide_hx += (target_hx - self.game_guide_hx) * 0.25;
                    }
                    if v_seg.is_none() {
                        self.game_guide_vy = target_vy;
                    } else {
                        self.game_guide_vy += (target_vy - self.game_guide_vy) * 0.25;
                    }

                    if let Some((start, _)) = h_seg {
                        painter.line_segment(
                            [start, Pos2::new(self.game_guide_hx, start.y)],
                            Stroke::new(1.5_f32, line_color),
                        );
                    }
                    if let Some((start, _)) = v_seg {
                        painter.line_segment(
                            [start, Pos2::new(start.x, self.game_guide_vy)],
                            Stroke::new(1.5_f32, line_color),
                        );
                    }
                    if let Some(point) = dot {
                        painter.circle_filled(point, 3.0, line_color);
                    }

                    ui.add_space(8.0);
                    ui.label(
                        egui::RichText::new("COORDINATE: 4 chars ([ROW BIG A-I][ROW SMALL 0-9][COL BIG A-I][COL SMALL 0-9])")
                            .size(11.0)
                            .color(TEXT_SECONDARY),
                    );
                    ui.label(
                        egui::RichText::new("e.g. A4H3 → X:A,4 (row), Y:H,3 (col)")
                            .size(11.0)
                            .color(TEXT_SECONDARY),
                    );
                });

                ui.add_space(12.0);
                ui.vertical(|ui| {
                    ui.add_space(16.0);
                    ui.label(
                        egui::RichText::new("COORDINATE INPUT").strong().color(ACCENT).size(15.0),
                    );
                    ui.add_space(6.0);

                    ui.label(
                        egui::RichText::new("CURRENT MORSE:").strong().color(ACCENT),
                    );
                    let game_space_down = ctx.input(|i| i.key_down(Key::Space));
                    let game_bind_down = self
                        .morse_bind_slots
                        .iter()
                        .zip(self.morse_bind_applied)
                        .filter(|(_, applied)| *applied)
                        .filter_map(|(k, _)| *k)
                        .any(|k| ctx.input(|i| i.key_down(k)));
                    update_game_morse_press(
                        game_space_down || game_bind_down,
                        &mut self.game_morse_pressed,
                        &mut self.game_morse_press_started,
                        &mut self.game_morse_sequence,
                        &mut self.game_morse_last_release,
                        &mut self.audio,
                    );

                    let chars: Vec<char> = self.game_coord_text.chars().collect();
                    let get = |i: usize| chars.get(i).copied().unwrap_or('_');
                    let c0 = get(0);
                    let c1 = get(1);
                    let c2 = get(2);
                    let c3 = get(3);
                    let char_color = |ch: char| -> Color32 {
                        if ch == '?' {
                            ERROR
                        } else if ch == '_' {
                            SUCCESS
                        } else {
                            YELLOW
                        }
                    };
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new("COORDINATES: ")
                                .strong()
                                .size(18.0)
                                .color(SUCCESS),
                        );
                        ui.label(
                            egui::RichText::new("X:")
                                .strong()
                                .size(18.0)
                                .color(SUCCESS),
                        );
                        ui.label(
                            egui::RichText::new(c0.to_string())
                                .strong()
                                .size(18.0)
                                .color(char_color(c0)),
                        );
                        ui.label(
                            egui::RichText::new(",")
                                .strong()
                                .size(18.0)
                                .color(SUCCESS),
                        );
                        ui.label(
                            egui::RichText::new(c1.to_string())
                                .strong()
                                .size(18.0)
                                .color(char_color(c1)),
                        );
                        ui.label(
                            egui::RichText::new(" Y:")
                                .strong()
                                .size(18.0)
                                .color(SUCCESS),
                        );
                        ui.label(
                            egui::RichText::new(c2.to_string())
                                .strong()
                                .size(18.0)
                                .color(char_color(c2)),
                        );
                        ui.label(
                            egui::RichText::new(",")
                                .strong()
                                .size(18.0)
                                .color(SUCCESS),
                        );
                        ui.label(
                            egui::RichText::new(c3.to_string())
                                .strong()
                                .size(18.0)
                                .color(char_color(c3)),
                        );
                    });
                    if !self.game_morse_sequence.is_empty() {
                        let morse_color = if morse_decode(&self.game_morse_sequence).is_some() {
                            SUCCESS
                        } else {
                            ERROR
                        };
                        ui.label(
                            egui::RichText::new(format!("Morse: {}", self.game_morse_sequence))
                                .monospace()
                                .size(16.0)
                                .color(morse_color),
                        );
                    }
                    ui.horizontal(|ui| {
                        if ui.button("CLEAR COORDINATE").clicked() {
                            self.game_morse_sequence.clear();
                            self.game_coord_text.clear();
                            self.game_morse_last_release = None;
                        }
                    });

                    ui.add_space(12.0);
                    ui.separator();

                    show_morse_list(ui, "game", 3);
                    ui.add_space(8.0);
                    if ui.button("REPOSITION ENEMIES").clicked() {
                        self.game_enemies = spawn_initial_enemies(self.game_enemy_count);
                        self.game_message = String::new();
                    }
                });
            });

            ui.add_space(10.0);
            ui.separator();
            let kb_game_label = if self.game_show_keybind {
                "HIDE KEYBINDS"
            } else {
                "SHOW KEYBINDS"
            };
            if ui.button(kb_game_label).clicked() {
                self.game_show_keybind = !self.game_show_keybind;
            }
            if self.game_show_keybind {
                self.keybind_section(ui);
            }
        });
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
                ui.label("Three key slots. Fill each slot with one key, then press APPLY to enable them as Morse input.");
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
                        ui.colored_label(WARNING, "Press key...");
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
                        egui::RichText::new("Waiting for key...").color(WARNING)
                    } else if applied {
                        egui::RichText::new("Active").color(SUCCESS)
                    } else {
                        egui::RichText::new("Not applied").color(TEXT_SECONDARY)
                    });
                    ui.end_row();
                }
            });
        ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui.button("APPLY").clicked() {
                for slot in 0..3 {
                    self.morse_bind_applied[slot] = self.morse_bind_slots[slot].is_some();
                }
            }
            ui.label(egui::RichText::new("Short press = dot, long press = dash.")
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
        if mode == Mode::Game {
            self.game_over = false;
            self.game_started = false;
            self.game_start_time = None;
            self.game_final_elapsed = None;
            self.game_message = String::new();
            self.game_coord_text = String::new();
            self.game_morse_sequence = String::new();
            self.game_dead_enemies.clear();
            self.game_misses.clear();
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
                        format!("Joystick button {:?}", btn),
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

fn show_morse_list(ui: &mut egui::Ui, id: &str, columns: usize) {
    ui.label(egui::RichText::new("MORSE CODE — LETTERS (A–Z)").strong().color(ACCENT).size(13.0));
    ui.add_space(4.0);
    egui::Grid::new(format!("{id}_letters"))
        .num_columns(columns)
        .spacing([12.0, 4.0])
        .show(ui, |ui| {
            for (index, (ch, code)) in MORSE_TABLE
                .iter()
                .filter(|(c, _)| c.is_ascii_alphabetic())
                .enumerate()
            {
                ui.label(egui::RichText::new(format!("{}", ch)).strong().size(12.0).color(TEXT_PRIMARY));
                ui.label(egui::RichText::new(format!("{:>4}", code)).monospace().size(12.0).color(SUCCESS));
                if (index + 1) % columns == 0 {
                    ui.end_row();
                }
            }
        });

    ui.add_space(8.0);
    ui.label(egui::RichText::new("MORSE CODE — NUMBERS (0–9)").strong().color(ACCENT).size(13.0));
    ui.add_space(4.0);
    egui::Grid::new(format!("{id}_numbers"))
        .num_columns(columns)
        .spacing([12.0, 4.0])
        .show(ui, |ui| {
            for (index, (ch, code)) in MORSE_TABLE
                .iter()
                .filter(|(c, _)| c.is_ascii_digit())
                .enumerate()
            {
                ui.label(egui::RichText::new(format!("{}", ch)).strong().size(12.0).color(TEXT_PRIMARY));
                ui.label(egui::RichText::new(format!("{:>4}", code)).monospace().size(12.0).color(SUCCESS));
                if (index + 1) % columns == 0 {
                    ui.end_row();
                }
            }
        });

    ui.add_space(8.0);
    ui.label(egui::RichText::new("MORSE CODE — SYMBOLS & PUNCTUATION").strong().color(ACCENT).size(13.0));
    ui.add_space(4.0);
    egui::Grid::new(format!("{id}_international"))
        .num_columns(columns)
        .spacing([12.0, 4.0])
        .show(ui, |ui| {
            for (index, (ch, code)) in MORSE_INTERNATIONAL.iter().enumerate() {
                ui.label(egui::RichText::new(format!("{}", ch)).strong().size(12.0).color(TEXT_PRIMARY));
                ui.label(egui::RichText::new(format!("{:>4}", code)).monospace().size(12.0).color(SUCCESS));
                if (index + 1) % columns == 0 {
                    ui.end_row();
                }
            }
        });
}

fn key_display(key: Key) -> String {
    let s = format!("{:?}", key);
    s.strip_prefix("Key::").unwrap_or(&s).to_string()
}

/// Hasilkan posisi musuh awal secara acak dengan jumlah yang ditentukan.
fn spawn_initial_enemies(count: usize) -> Vec<(u8, u8, u8, u8)> {
    use std::collections::HashSet;
    use std::time::{SystemTime, UNIX_EPOCH};
    let mut enemies: Vec<(u8, u8, u8, u8)> = Vec::new();
    let mut seen: HashSet<(u8, u8, u8, u8)> = HashSet::new();
    let seed = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u32)
        .unwrap_or(12345);
    let mut seed = seed;
    while enemies.len() < count {
        seed = seed.wrapping_mul(1103515245).wrapping_add(12345);
        let lr = ((seed >> 16) % 9) as u8;
        seed = seed.wrapping_mul(1103515245).wrapping_add(12345);
        let lc = ((seed >> 16) % 9) as u8;
        seed = seed.wrapping_mul(1103515245).wrapping_add(12345);
        let sr = ((seed >> 16) % 10) as u8;
        seed = seed.wrapping_mul(1103515245).wrapping_add(12345);
        let sc = ((seed >> 16) % 10) as u8;
        let pos = (lr, lc, sr, sc);
        if seen.insert(pos) {
            enemies.push(pos);
        }
    }
    enemies
}

/// Parse koordinat dalam format 4 karakter mentah:
/// [BarisBesar A-I][BarisKecil 0-9][KolomBesar A-I][KolomKecil 0-9]
/// Contoh: "A4H3" = baris besar A, baris kecil 4, kolom besar H, kolom kecil 3.
/// X = (baris besar, baris kecil), Y = (kolom besar, kolom kecil).
/// Semua indeks dikembalikan 0-based.
fn parse_game_coordinate(s: &str) -> Option<(u8, u8, u8, u8)> {
    let s = s.trim();
    if s.chars().count() != 4 {
        return None;
    }
    let lc = parse_col_large(s)?;
    let lr = parse_row_large(s)?;
    let sr = parse_row_small(s)?;
    let sc = parse_col_small(s)?;
    Some((lr, lc, sr, sc))
}

/// Parse baris besar dari chars[0] (huruf A-I) → 0-based.
fn parse_row_large(s: &str) -> Option<u8> {
    let chars: Vec<char> = s.trim().chars().collect();
    let ch = chars.first().copied()?;
    if ('A'..='I').contains(&ch) {
        Some(ch as u8 - b'A')
    } else {
        None
    }
}

/// Parse baris kecil dari chars[1] (0-9).
fn parse_row_small(s: &str) -> Option<u8> {
    let chars: Vec<char> = s.trim().chars().collect();
    let ch = chars.get(1).copied()?;
    let sr = ch.to_digit(10)? as u8;
    if sr > 9 {
        return None;
    }
    Some(sr)
}

/// Parse kolom besar dari chars[2] (huruf A-I) → 0-based.
fn parse_col_large(s: &str) -> Option<u8> {
    let chars: Vec<char> = s.trim().chars().collect();
    let ch = chars.get(2).copied()?;
    if ('A'..='I').contains(&ch) {
        Some(ch as u8 - b'A')
    } else {
        None
    }
}

/// Parse kolom kecil dari chars[3] (0-9).
fn parse_col_small(s: &str) -> Option<u8> {
    let chars: Vec<char> = s.trim().chars().collect();
    let ch = chars.get(3).copied()?;
    let sc = ch.to_digit(10)? as u8;
    if sc > 9 {
        return None;
    }
    Some(sc)
}

/// Parse baris X: baris besar (chars[0]) dan baris kecil (chars[1]).
/// Mengembalikan `(baris_besar, Option<baris_kecil>)`; `None` bila baris besar
/// belum valid. `baris_kecil` kosong selama belum ada input di chars[1].
fn horizontal_row(s: &str) -> Option<(u8, Option<u8>)> {
    let lr = parse_row_large(s)?;
    let sr = parse_row_small(s);
    Some((lr, sr))
}

/// Parse kolom Y: kolom besar (chars[2]) dan kolom kecil (chars[3]).
/// Mengembalikan `(kolom_besar, Option<kolom_kecil>)`; `None` bila kolom besar
/// belum valid. `kolom_kecil` kosong selama belum ada input di chars[3].
fn vertical_col(s: &str) -> Option<(u8, Option<u8>)> {
    let lc = parse_col_large(s)?;
    let sc = parse_col_small(s);
    Some((lc, sc))
}

type GuideSegment = (Pos2, Pos2);
type GuideOutput = (Option<GuideSegment>, Option<GuideSegment>, Option<Pos2>);

/// Menghitung garis penunjuk koordinat pada peta game.
/// X = baris (chars[0], chars[1]) menghasilkan garis horizontal;
/// Y = kolom (chars[2], chars[3]) menghasilkan garis vertikal.
/// Mengembalikan (garis horizontal, garis vertikal, titik perpotongan).
/// Garis bergerak dari tepi grid ke koordinat yang dimasukkan:
/// horizontal dari tepi kiri, vertikal dari tepi atas, bertemu di titik.
/// Titik perpotongan hanya muncul bila semua 4 karakter valid.
fn coordinate_guides(
    coord: &str,
    grid_left: f32,
    grid_top: f32,
    large_cell_size: f32,
    cell_size: f32,
    gap: f32,
) -> GuideOutput {
    let right_edge = grid_left + 9.0 * (large_cell_size + gap) - gap;
    let bottom_edge = grid_top + 9.0 * (large_cell_size + gap) - gap;

    let horizontal = if let Some((lr, sr)) = horizontal_row(coord) {
        let hy = match sr {
            Some(sr) => grid_top
                + lr as f32 * (large_cell_size + gap)
                + sr as f32 * cell_size
                + cell_size / 2.0,
            None => grid_top
                + lr as f32 * (large_cell_size + gap)
                + large_cell_size / 2.0,
        };
        let x_end = match vertical_col(coord) {
            Some((lc, sc)) => match sc {
                Some(sc) => grid_left
                    + lc as f32 * (large_cell_size + gap)
                    + sc as f32 * cell_size
                    + cell_size / 2.0,
                None => grid_left
                    + lc as f32 * (large_cell_size + gap)
                    + large_cell_size / 2.0,
            },
            None => right_edge,
        };
        Some((Pos2::new(grid_left, hy), Pos2::new(x_end, hy)))
    } else {
        None
    };

    let vertical = if let Some((lc, sc)) = vertical_col(coord) {
        let vx = match sc {
            Some(sc) => grid_left
                + lc as f32 * (large_cell_size + gap)
                + sc as f32 * cell_size
                + cell_size / 2.0,
            None => grid_left
                + lc as f32 * (large_cell_size + gap)
                + large_cell_size / 2.0,
        };
        let y_end = match horizontal_row(coord) {
            Some((lr, sr)) => match sr {
                Some(sr) => grid_top
                    + lr as f32 * (large_cell_size + gap)
                    + sr as f32 * cell_size
                    + cell_size / 2.0,
                None => grid_top
                    + lr as f32 * (large_cell_size + gap)
                    + large_cell_size / 2.0,
            },
            None => bottom_edge,
        };
        Some((Pos2::new(vx, grid_top), Pos2::new(vx, y_end)))
    } else {
        None
    };

    let intersection = match (horizontal_row(coord), vertical_col(coord)) {
        (Some((lr, Some(sr))), Some((lc, Some(sc)))) => {
            let vx = grid_left + lc as f32 * (large_cell_size + gap)
                + sc as f32 * cell_size
                + cell_size / 2.0;
            let hy = grid_top + lr as f32 * (large_cell_size + gap)
                + sr as f32 * cell_size
                + cell_size / 2.0;
            Some(Pos2::new(vx, hy))
        }
        _ => None,
    };

    (horizontal, vertical, intersection)
}

/// Pusat musuh dalam sel kecil: `esr` = baris kecil, `esc` = kolom kecil.
fn enemy_center(
    large_x: f32,
    large_y: f32,
    cell_size: f32,
    esr: u8,
    esc: u8,
) -> Pos2 {
    Pos2::new(
        large_x + esc as f32 * cell_size + cell_size / 2.0,
        large_y + esr as f32 * cell_size + cell_size / 2.0,
    )
}

/// Persegi kecil pada grid 10x10 dalam satu sel besar.
/// `sr` = baris kecil, `sc` = kolom kecil.
fn small_cell_rect(
    large_x: f32,
    large_y: f32,
    cell_size: f32,
    sr: u8,
    sc: u8,
) -> Rect {
    Rect::from_min_size(
        Pos2::new(
            large_x + sc as f32 * cell_size,
            large_y + sr as f32 * cell_size,
        ),
        Vec2::splat(cell_size),
    )
}

/// Commit urutan Morse saat ini ke teks koordinat game.
/// Jika karakter terakhir adalah "?" (morse tidak valid), ganti dengan nilai baru
/// sehingga pemain bisa memperbaiki input tanpa menghapus semua.
fn commit_game_morse_letter(seq: &str, text: &mut String) {
    if seq.is_empty() {
        return;
    }
    // Ganti "?" terakhir bila ada, agar pemain bisa memperbaiki input yang salah.
    if text.ends_with('?') {
        text.pop();
    }
    if text.len() >= 4 {
        return;
    }
    let decoded = morse_decode(seq).unwrap_or('?');
    text.push(decoded);
}

/// Proses tekan tombol Morse untuk mode game (terpisah dari mode Morse biasa).
fn update_game_morse_press(
    down: bool,
    pressed: &mut bool,
    press_started: &mut Option<Instant>,
    sequence: &mut String,
    last_release: &mut Option<Instant>,
    audio: &mut Option<Audio>,
) {
    let now = Instant::now();
    if down && !*pressed {
        *pressed = true;
        *press_started = Some(now);
        *last_release = None;
        if let Some(a) = audio.as_mut() {
            a.start_tone();
        }
    } else if !down && *pressed {
        let mut beep: Option<f32> = None;
        if let Some(started) = *press_started {
            let is_dah = started.elapsed().as_secs_f32() >= MORSE_LONG_PRESS_SECS;
            sequence.push(if is_dah { '-' } else { '.' });
            beep = Some(if is_dah { DAH } else { DIT });
        }
        if let Some(a) = audio.as_mut() {
            a.stop_tone();
            if let Some(secs) = beep {
                a.play_beep(secs);
            }
        }
        *pressed = false;
        *press_started = None;
        *last_release = Some(now);
    }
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

                if self.mode == Mode::Game {
                    // Timing untuk input Morse game (commit huruf setelah jeda).
                    if let Some(released_at) = self.game_morse_last_release {
                        let elapsed = released_at.elapsed().as_secs_f32();
                        if elapsed >= MORSE_LETTER_GAP_SECS
                            && !self.game_morse_sequence.is_empty()
                        {
                            commit_game_morse_letter(
                                &self.game_morse_sequence,
                                &mut self.game_coord_text,
                            );
                            self.game_morse_sequence.clear();
                            self.game_morse_last_release = None;
                            // Hanya tembak bila koordinat 4 karakter sudah lengkap.
                            if self.game_coord_text.len() >= 4 {
                                self.process_game_shot();
                            }
                        }
                    }
                }

        if self.history_visible {
            let history_panel = egui::SidePanel::right("history_panel")
                .resizable(false)
                .exact_width(320.0)
                .show(ctx, |ui| {
                    ui.heading("INPUT HISTORY");
                    ui.separator();
                    if self.log.is_empty() {
                        ui.label("NO HISTORY RECORDED");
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
            // Latar grid industrial (Endfield)
            let panel_rect = ui.max_rect();
            let painter = ui.painter();
            let grid_size = 40.0;
            let grid_color = Color32::from_rgba_unmultiplied(70, 80, 95, 25);
            let mut x = panel_rect.left();
            while x <= panel_rect.right() {
                painter.line_segment(
                    [Pos2::new(x, panel_rect.top()), Pos2::new(x, panel_rect.bottom())],
                    Stroke::new(1.0_f32, grid_color),
                );
                x += grid_size;
            }
            let mut y = panel_rect.top();
            while y <= panel_rect.bottom() {
                painter.line_segment(
                    [Pos2::new(panel_rect.left(), y), Pos2::new(panel_rect.right(), y)],
                    Stroke::new(1.0_f32, grid_color),
                );
                y += grid_size;
            }
            if self.mode == Mode::MainMenu {
                self.show_main_menu(ui);
            } else if self.mode == Mode::Game {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    self.show_game(ctx, ui);
                });
            } else {
                // Header aplikasi
                egui::Frame::none()
                    .fill(BG_CARD)
                    .inner_margin(16.0)
                    .rounding(egui::Rounding::same(2.0))
                    .stroke(egui::Stroke::new(1.0_f32, BORDER))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new("ENDFIELD TERMINAL")
                                .strong()
                                .size(28.0)
                                .color(ACCENT),
                            );
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                ui.checkbox(&mut self.history_visible, "SHOW HISTORY");
                            });
                        });
                        ui.add_space(8.0);
                        ui.label(
                            egui::RichText::new("Input, output, dan perangkat diukur dalam biner dan morse.")
                                .color(SUCCESS)
                                .size(14.0)
                                .italics(),
                        );
                    });

                ui.add_space(10.0);

                // Toggle pemilih mode
                ui.horizontal(|ui| {
                    if ui.button("Kembali ke Menu").clicked() {
                        self.reset_for_mode(Mode::MainMenu);
                    }
                });

                ui.add_space(10.0);

                match self.mode {
                    Mode::Direct => {
                        egui::ScrollArea::vertical().show(ui, |ui| {
                            // Tampilan biner saat ini (Input Terkini)
                            show_card(ui, "INPUT TERKINI", |ui| {
                                let (label, byte, started) = match &self.current {
                                    Some((l, b, t)) => (l.clone(), *b, Some(*t)),
                                    None => ("(NO INPUT)".to_string(), 0u8, None),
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

                            show_card(ui, "DIRECT INPUT", |ui| {
                                ui.label(
                                    egui::RichText::new("Press keyboard keys, click mouse, or move joystick. Input is processed immediately.")
                                        .color(SUCCESS)
                                        .size(13.0),
                                );
                            ui.add_space(8.0);

                            let panel_h = 260.0;
                            let total_w = (ui.available_width() - 24.0).max(300.0);
                            let kbd_w = (total_w * 0.45).max(250.0);
                            let rest_w = ((total_w - kbd_w - 36.0) / 2.0).max(100.0);

                            let mut selected_pad: Option<usize> = None;
                            ui.horizontal(|ui| {
                                ui.vertical(|ui| {
                                     ui.label(egui::RichText::new("KEYBOARD").strong().color(ACCENT));
                                    let (kbd_rect, _) = ui.allocate_exact_size(
                                        Vec2::new(kbd_w, panel_h),
                                        Sense::hover(),
                                    );
                                    keyboard_view::show(ui, &self.input, kbd_rect);
                                });
                                ui.add_space(12.0);
                                ui.vertical(|ui| {
                                    ui.label(egui::RichText::new("MOUSE").strong().color(ACCENT));
                                    let (mouse_rect, _) = ui.allocate_exact_size(
                                        Vec2::new(rest_w, panel_h),
                                        Sense::hover(),
                                    );
                                    mouse_view::show(ui, &self.input, mouse_rect);
                                });
                                ui.add_space(12.0);
                                ui.vertical(|ui| {
                                    ui.label(egui::RichText::new("JOYSTICK").strong().color(ACCENT));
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
                    });
                    }
                    Mode::HoldRelease => {
                        egui::ScrollArea::vertical().show(ui, |ui| {
                            show_card(ui, "HOLD AND RELEASE", |ui| {
                                ui.label(
                                    egui::RichText::new("Type text below, then hold and release to run Morse. Enable loop to repeat text until STOP button is pressed.")
                                        .color(TEXT_SECONDARY)
                                        .size(13.0),
                                );
                                ui.add_space(6.0);
                                ui.add(
                                        egui::TextEdit::singleline(&mut self.hold_text)
                                        .hint_text("Type text here")
                                        .desired_width(400.0),
                                );
                                ui.checkbox(&mut self.loop_enabled, "Loop (repeat until Stop)");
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
                                        "HOLD..."
                                    } else {
                                        "EXECUTE"
                                    },
                                    egui::FontId::proportional(15.0),
                                    Color32::WHITE,
                                );

                                ui.add_space(8.0);
                                if self.looping {
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            egui::RichText::new("Loop active: text repeats continuously.")
                                                .color(SUCCESS)
                                                .strong(),
                                        );
                                        if ui.button("STOP").clicked() {
                                            self.stop_loop();
                                        }
                                    });
                                } else if self.hold_holding {
                                    ui.label(
                                        egui::RichText::new("Holding: release button to run text.")
                                            .color(WARNING)
                                            .strong(),
                                    );
                                } else if self.run_next_at.is_some() || !self.run_queue.is_empty() {
                                    ui.label(
                                        egui::RichText::new("Running...")
                                            .color(ACCENT)
                                            .strong(),
                                    );
                                } else {
                                    ui.label(
                                        egui::RichText::new("Ready. Hold and release button to run text.")
                                            .color(TEXT_SECONDARY),
                                    );
                                }

                                ui.label(
                                    egui::RichText::new(format!("Text length: {} chars", self.hold_text.chars().count()))
                                        .color(TEXT_PRIMARY),
                                );
                                if !self.run_queue.is_empty() {
                                    ui.label(
                                        egui::RichText::new(format!("Queue remaining: {}", self.run_queue.len()))
                                            .color(TEXT_SECONDARY),
                                    );
                                }
                                if !self.last_executed.is_empty() && self.last_executed == "help" {
                                    ui.add_space(6.0);
                                    ui.separator();
                                    ui.label(
                                        egui::RichText::new(format!("Last executed: {}", self.last_executed))
                                            .strong()
                                            .size(18.0)
                                            .color(ACCENT),
                                    );
                                }
                                ui.add_space(8.0);
                                ui.separator();
                                ui.label(egui::RichText::new("INPUT HISTORY").strong().color(ACCENT));
                                ui.add_space(4.0);
                                if self.log.is_empty() {
                                    ui.label(egui::RichText::new("NO RECORDS").color(TEXT_SECONDARY));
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
                        });
                    }
                    Mode::Morse => {
                        egui::ScrollArea::vertical().show(ui, |ui| {
                            show_card(ui, "MORSE CODE", |ui| {
                                ui.label(
                                    egui::RichText::new("Press Space or hold mouse: short press = dot, long press = dash.")
                                        .color(TEXT_SECONDARY)
                                        .size(13.0),
                                );
                                ui.label(
                                    egui::RichText::new("0.7s gap ends a letter; 1.5s gap adds a space between words.")
                                        .color(TEXT_SECONDARY)
                                        .size(13.0),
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
                                    if self.morse_pressed { "ON" } else { "PRESS" },
                                    egui::FontId::proportional(16.0),
                                    if self.morse_pressed { ACCENT_TEXT } else { TEXT_PRIMARY },
                                );

                                ui.add_space(12.0);
                                ui.separator();
                                ui.label(
                                    egui::RichText::new(format!("MORSE CODE: {}", self.morse_sequence))
                                        .strong()
                                        .size(19.0)
                                        .color(ACCENT),
                                );
                                ui.label(
                                    egui::RichText::new(format!("RESULT: {}", self.morse_text))
                                        .strong()
                                        .size(22.0)
                                        .color(SUCCESS),
                                );
                                ui.horizontal(|ui| {
                                    if ui.button("FINISH LETTER").clicked() {
                                        self.commit_morse_letter();
                                        self.morse_last_release = None;
                                    }
                                    if ui.button("CLEAR ALL").clicked() {
                                        self.morse_sequence.clear();
                                        self.morse_text.clear();
                                        self.morse_last_release = None;
                                        self.morse_word_gap_committed = false;
                                    }
                                });

                                ui.add_space(10.0);
                                ui.separator();

                                let kb_label = if self.show_keybind { "HIDE BINDS" } else { "SHOW BINDS" };
                                if ui.button(kb_label).clicked() {
                                    self.show_keybind = !self.show_keybind;
                                }

                                if self.show_keybind {
                                    self.keybind_section(ui);
                                }

                                ui.add_space(10.0);
                                ui.separator();
                                show_morse_list(ui, "morse", 6);
                            });
                        });
                    }
                    Mode::Game => { self.show_game(ctx, ui); }
                    _ => {}
                }
            }
        if self.audio.is_none() {
            ui.colored_label(ERROR, "Audio device not found (running without sound).");
        }
        if self.gilrs.is_none() {
            ui.colored_label(ERROR, "Joystick subsystem unavailable.");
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
        style.spacing.button_padding = Vec2::new(10.0, 6.0);
        style.spacing.item_spacing = Vec2::new(8.0, 8.0);
        style.spacing.indent = 16.0;
        style.visuals.widgets.active.rounding = egui::Rounding::same(2.0);
        style.visuals.widgets.hovered.rounding = egui::Rounding::same(2.0);
        style.visuals.widgets.inactive.rounding = egui::Rounding::same(2.0);
        style.visuals.widgets.noninteractive.rounding = egui::Rounding::same(2.0);
        style.text_styles.get_mut(&egui::TextStyle::Body).unwrap().size = 14.0;
        style.text_styles.get_mut(&egui::TextStyle::Heading).unwrap().size = 20.0;
        style.text_styles.get_mut(&egui::TextStyle::Monospace).unwrap().size = 14.0;
        cc.egui_ctx.set_style(style);
        Ok(Box::new(App::new()))
    }),
    )
}

#[cfg(test)]
mod coordinate_tests {
    use super::{
        coordinate_guides, enemy_center, horizontal_row, parse_col_large, parse_col_small,
        parse_game_coordinate, parse_row_large, parse_row_small, small_cell_rect, vertical_col,
    };
    use eframe::egui::Pos2;

    #[test]
    fn parses_full_coordinate() {
        assert_eq!(parse_game_coordinate("A4H3"), Some((0, 7, 4, 3)));
    }

    #[test]
    fn parses_full_coordinate_boundaries() {
        assert_eq!(parse_game_coordinate("I0I9"), Some((8, 8, 0, 9)));
    }

    #[test]
    fn rejects_invalid_coordinates() {
        assert_eq!(parse_game_coordinate("AH4"), None);
        assert_eq!(parse_game_coordinate("A4H3X"), None);
        assert_eq!(parse_game_coordinate("JH43"), None);
        assert_eq!(parse_game_coordinate("A4HJ"), None);
        assert_eq!(parse_game_coordinate("AAA3"), None);
        assert_eq!(parse_game_coordinate("A4HG"), None);
        assert_eq!(parse_game_coordinate("A043"), None);
    }

    #[test]
    fn parses_partial_helpers() {
        assert_eq!(parse_row_large("A4"), Some(0));
        assert_eq!(parse_row_large("H4"), Some(7));
        assert_eq!(parse_row_small("A4"), Some(4));
        assert_eq!(parse_row_small("AH"), None);
        assert_eq!(parse_col_large("A4H"), Some(7));
        assert_eq!(parse_col_large("A4"), None);
        assert_eq!(parse_col_small("A4H3"), Some(3));
        assert_eq!(parse_col_small("A4H"), None);
        assert_eq!(parse_row_large("A"), Some(0));
        assert_eq!(parse_row_small("A"), None);
        assert_eq!(parse_col_large("A"), None);
        assert_eq!(parse_col_small("A"), None);

        assert_eq!(horizontal_row("A4"), Some((0, Some(4))));
        assert_eq!(horizontal_row("A"), Some((0, None)));
        assert_eq!(horizontal_row("A4H"), Some((0, Some(4))));
        assert_eq!(vertical_col("A4H"), Some((7, None)));
        assert_eq!(vertical_col("A4H3"), Some((7, Some(3))));
        assert_eq!(vertical_col("A4"), None);
    }

    #[test]
    fn guides_full_coordinate() {
        let (h, v, dot) = coordinate_guides("A4H3", 100.0, 200.0, 80.0, 8.0, 4.0);
        assert_eq!(h, Some((Pos2::new(100.0, 236.0), Pos2::new(716.0, 236.0))));
        assert_eq!(v, Some((Pos2::new(716.0, 200.0), Pos2::new(716.0, 236.0))));
        assert_eq!(dot, Some(Pos2::new(716.0, 236.0)));
    }

    #[test]
    fn guides_partial_x_spans_width() {
        let (h, v, dot) = coordinate_guides("A4", 100.0, 200.0, 80.0, 8.0, 4.0);
        assert_eq!(h, Some((Pos2::new(100.0, 236.0), Pos2::new(852.0, 236.0))));
        assert_eq!(v, None);
        assert_eq!(dot, None);
    }

    #[test]
    fn guides_partial_y_spans_height() {
        let (h, v, dot) = coordinate_guides("A4H", 100.0, 200.0, 80.0, 8.0, 4.0);
        assert_eq!(h, Some((Pos2::new(100.0, 236.0), Pos2::new(728.0, 236.0))));
        assert_eq!(v, Some((Pos2::new(728.0, 200.0), Pos2::new(728.0, 236.0))));
        assert_eq!(dot, None);
    }

    #[test]
    fn guides_without_large_column_spans_width() {
        let (h, v, dot) = coordinate_guides("A43", 100.0, 200.0, 80.0, 8.0, 4.0);
        assert_eq!(h, Some((Pos2::new(100.0, 236.0), Pos2::new(852.0, 236.0))));
        assert_eq!(v, None);
        assert_eq!(dot, None);
    }

    #[test]
    fn enemy_uses_small_column_for_x_and_row_for_y() {
        let p = enemy_center(100.0, 200.0, 8.0, 2, 3);
        assert_eq!(p, Pos2::new(128.0, 220.0));
    }

    #[test]
    fn small_cell_rect_uses_column_for_x_and_row_for_y() {
        let r = small_cell_rect(100.0, 200.0, 8.0, 2, 3);
        assert_eq!(r.min, Pos2::new(124.0, 216.0));
        assert_eq!(r.max, Pos2::new(132.0, 224.0));
    }
}
