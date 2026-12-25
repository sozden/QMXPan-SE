//! Panadapter'ın üstünde açılan pencereler: MENU, BAND, MODE, frekans tuş takımı,
//! hafızalar, görüntü ayarları, istasyon (çağrı işareti ve saat), ABOUT; ayrıca
//! açılış ekranı.
//!
//! Hepsi `Ui::popup` ile ekran dışında çizilip tek seferde gösterilir. MENU, BAND
//! ve MODE şelalenin yerine açılır, spektrum akmaya devam eder. Görüntü ayarları
//! tersine spektrumun yerine açılır ki etkileri şelalede görülsün. Diğerleri iki
//! alanı da kaplar.

use crate::bands::{BANDS, SLOTS};
use crate::gfx::{self, dot, dot_c, dot_r, dot_w, fill, head, outline, th, tint};
use crate::lcd::{Framebuffer, W};
use crate::settings::{self, Settings};
use crate::ui::{draw_bar, fmt_lcd, KEY_Y, MODES, PALETTES, SPEC_Y, WF_Y};

/// Açık pencere
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Pop {
    None,
    Menu,
    Band,
    Mode,
    Keypad,
    Memory,
    Display,
    Station,
    About,
}

impl Pop {
    /// Şelaleyi örtüyor mu
    pub fn covers(self) -> bool {
        !matches!(self, Pop::None | Pop::Display)
    }
    /// Spektrumu ve ölçeği örtüyor mu
    pub fn hides(self) -> bool {
        !matches!(self, Pop::None | Pop::Menu | Pop::Band | Pop::Mode)
    }
    /// Kapladığı ekran satırları
    pub fn rows(self) -> (i32, i32) {
        (if self.hides() { Y0 } else { Y1 }, if self.covers() { KEY_Y } else { Y1 })
    }
}

type Rect = (i32, i32, i32, i32);

/// Spektrumun ve şelalenin üst kenarı
const Y0: i32 = SPEC_Y as i32;
const Y1: i32 = WF_Y as i32;
/// Şelale alanı (yarım pencereler) ve başlığın altındaki alan (tam pencereler)
const HALF: Rect = (4, Y1 + 4, W as i32 - 8, KEY_Y - Y1 - 8);
const FULL: Rect = (4, Y0 + 48, W as i32 - 8, KEY_Y - Y0 - 52);
const GAP: i32 = 4;

fn inside(x: i32, y: i32, r: Rect, pad: i32) -> bool {
    x >= r.0 - pad && x < r.0 + r.2 + pad && y >= r.1 - pad && y < r.1 + r.3 + pad
}

/// Düğme zemini; üstündeki yazının ve alt yazının rengini döndürür
fn key(fb: &mut Framebuffer, r: Rect, on: bool) -> (u16, u16) {
    let t = th();
    fill(fb, r.0, r.1, r.2, r.3, if on { t.sel } else { t.key });
    if on { (t.on_sel, t.on_sel) } else { (t.ink, t.mu) }
}

/// Ortasında tek yazı olan düğme
fn button(fb: &mut Framebuffer, r: Rect, l: &str, p: i32, on: bool) {
    let (c, _) = key(fb, r, on);
    dot_c(fb, r.0 + r.2 / 2, r.1 + (r.3 - 7 * p) / 2, l, p, c);
}

/// Yazı ve altında küçük açıklama; ikisi birlikte dikeyde ortalanır
fn two_line(fb: &mut Framebuffer, r: Rect, l: &str, p: i32, sub: &str, on: bool) {
    let (c, m) = key(fb, r, on);
    let gap = 10;
    let y = r.1 + (r.3 - 7 * p - gap - 14) / 2;
    dot_c(fb, r.0 + r.2 / 2, y, l, p, c);
    dot_c(fb, r.0 + r.2 / 2, y + 7 * p + gap, sub, 2, m);
}

/// Tam pencerenin zemini, başlığı ve sağ üstte kapatma düğmesi
fn frame(fb: &mut Framebuffer, title: &str, hint: &str) {
    let t = th();
    fill(fb, 0, Y0, W as i32, KEY_Y - Y0, t.bg);
    let x = dot(fb, 12, Y0 + 14, title, 3, t.ink);
    dot(fb, x + 8, Y0 + 20, hint, 2, t.mu);
    button(fb, CLOSE, "CLOSE", 2, false);
}

const CLOSE: Rect = (W as i32 - 84, Y0 + 4, 80, 40);

/// Pencere kapatılacak mı: dışına ya da CLOSE'a dokunuldu
pub fn closes(p: Pop, x: i32, y: i32) -> bool {
    let (a, b) = p.rows();
    match p {
        Pop::Display => !(a..b).contains(&y) && !inside(x, y, SET_RESET, 0),
        Pop::Station => !(a..b).contains(&y),
        Pop::Menu => !(a..b).contains(&y) || inside(x, y, cell(MENU.len(), 4, 2, HALF), 2),
        Pop::Band | Pop::Mode => !(a..b).contains(&y),
        _ => !(a..b).contains(&y) || inside(x, y, CLOSE, 2),
    }
}

/// Alanı sütun × satır eşit kutuya böler; i. kutu
fn cell(i: usize, cols: i32, rows: i32, a: Rect) -> Rect {
    let (w, h) = ((a.2 - GAP * (cols - 1)) / cols, (a.3 - GAP * (rows - 1)) / rows);
    let (c, r) = (i as i32 % cols, i as i32 / cols);
    (a.0 + c * (w + GAP), a.1 + r * (h + GAP), w, h)
}

fn cell_at(x: i32, y: i32, n: usize, cols: i32, rows: i32, a: Rect) -> Option<usize> {
    (0..n).find(|&i| inside(x, y, cell(i, cols, rows, a), GAP / 2))
}

// ------------------------------------------------------------------- menü

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum MenuItem {
    Meters,
    Prop,
    Keypad,
    Memory,
    Display,
    Station,
    About,
}
const MENU: [(MenuItem, &str, &str); 7] = [
    (MenuItem::Meters, "METERS", "SWR, S, power"),
    (MenuItem::Prop, "PROPAG.", "solar data, map"),
    (MenuItem::Keypad, "FREQUENCY", "type it in"),
    (MenuItem::Memory, "MEMORIES", "12 channels"),
    (MenuItem::Display, "DISPLAY", "colors, levels"),
    (MenuItem::Station, "STATION", "callsign, clock"),
    (MenuItem::About, "ABOUT", "this edition"),
];

pub fn draw_menu(fb: &mut Framebuffer) {
    fill(fb, 0, Y1, W as i32, KEY_Y - Y1, th().bg);
    for (i, (k, l, sub)) in MENU.iter().enumerate() {
        let off = *k == MenuItem::Prop && !crate::shared::ONLINE;
        two_line(fb, cell(i, 4, 2, HALF), l, 3, if off { "Full version" } else { sub }, false);
    }
    button(fb, cell(MENU.len(), 4, 2, HALF), "CLOSE", 3, false);
}

pub fn menu_hit(x: i32, y: i32) -> Option<MenuItem> {
    cell_at(x, y, MENU.len(), 4, 2, HALF)
        .map(|i| MENU[i].0)
        .filter(|k| *k != MenuItem::Prop || crate::shared::ONLINE)
}

// ------------------------------------------------------------------- band

/// Band penceresinin son kutusu: frekans tuş takımı
pub const BAND_KEYPAD: usize = BANDS.len();

/// `missing`: QMX'in geçmediği bantlar (bit i); soluk gösterilir ama basılabilir.
/// `freqs`: her bandın hatırlanan frekansı.
pub fn draw_band(fb: &mut Framebuffer, current: Option<usize>, missing: u16, freqs: &[u64]) {
    let t = th();
    fill(fb, 0, Y1, W as i32, KEY_Y - Y1, t.bg);
    for (i, b) in BANDS.iter().enumerate() {
        let r = cell(i, 6, 2, HALF);
        let sel = current == Some(i);
        if missing & (1 << i) != 0 && !sel {
            outline(fb, r.0, r.1, r.2, r.3, 1, t.ln);
            dot_c(fb, r.0 + r.2 / 2, r.1 + 12, b.name, 4, t.ln);
            dot_c(fb, r.0 + r.2 / 2, r.1 + 52, "not on QMX", 2, t.ln);
        } else {
            two_line(fb, r, b.name, 5, &fmt_lcd(freqs[i]), sel);
        }
    }
    two_line(fb, cell(BAND_KEYPAD, 6, 2, HALF), "FREQ", 4, "type it in", false);
}

pub fn band_hit(x: i32, y: i32) -> Option<usize> {
    cell_at(x, y, BAND_KEYPAD + 1, 6, 2, HALF)
}

// -------------------------------------------------------------------- mod

const MODE_SUB: [&str; 5] = ["lower side", "upper side", "Morse", "FT8, data", "receive only"];
const MODE_AREA: Rect = (HALF.0, HALF.1, HALF.2, 122);

pub fn draw_mode(fb: &mut Framebuffer, mode: &str, filter: &str) {
    fill(fb, 0, Y1, W as i32, KEY_Y - Y1, th().bg);
    for (i, m) in MODES.iter().enumerate() {
        two_line(fb, cell(i, 5, 1, MODE_AREA), m, 5, MODE_SUB[i], *m == mode);
    }
    dot_c(fb, W as i32 / 2, HALF.1 + 134, &format!("Filter {filter}, set on the QMX"), 2, th().mu);
}

pub fn mode_hit(x: i32, y: i32) -> Option<&'static str> {
    cell_at(x, y, MODES.len(), 5, 1, MODE_AREA).map(|i| MODES[i])
}

// ------------------------------------------------------ frekans tuş takımı

const KP: [&str; 12] = ["1", "2", "3", "4", "5", "6", "7", "8", "9", ".", "0", "DEL"];
const KP_AREA: Rect = (408, FULL.1, 388, FULL.3);
const KP_LCD: Rect = (4, FULL.1, 396, 66);
const KP_TUNE: Rect = (4, FULL.1 + 126, 396, 70);
const KP_CLEAR: Rect = (4, FULL.1 + 200, 196, FULL.3 - 200);
const KP_MEM: Rect = (204, FULL.1 + 200, 196, FULL.3 - 200);

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum KeypadHit {
    Char(char),
    Del,
    Clear,
    Tune,
    Memories,
}

/// Yazılan metni frekansa çevirir. Noktalı sayı MHz'dir; noktasız sayı 100'den
/// küçükse MHz, değilse kHz. Sonuç 100 kHz – 60 MHz arasında olmalı.
pub fn parse_freq(s: &str) -> Option<u64> {
    let (int, frac) = s.split_once('.').map_or((s, None), |(a, b)| (a, Some(b)));
    let n: u64 = if int.is_empty() { 0 } else { int.parse().ok()? };
    let hz = match frac {
        Some(f) => {
            let f: String = f.chars().chain("000000".chars()).take(6).collect();
            n * 1_000_000 + f.parse::<u64>().ok()?
        }
        None if s.is_empty() => return None,
        None if n < 100 => n * 1_000_000,
        None => n * 1000,
    };
    (100_000..=60_000_000).contains(&hz).then_some(hz)
}

pub fn draw_keypad(fb: &mut Framebuffer, typed: &str) {
    frame(fb, "FREQUENCY", "14.074 = MHz   14074 = kHz");
    let (t, h) = (th(), head());
    let f = parse_freq(typed);
    let (x, y, w, hh) = KP_LCD;
    fill(fb, x, y, w, hh, h.bg);
    for i in 0..10 {
        gfx::cell(fb, x + 14 + i * 36, y + 9, 6, h.cell);
    }
    let e = dot(fb, x + 14, y + 9, typed, 6, h.ink);
    for i in 0..5 {
        fill(fb, e + i * 6, y + 9 + 42, 5, 5, h.ink);
    }
    let s = match f {
        Some(f) => format!("{} Hz", fmt_lcd(f)),
        None if typed.is_empty() => "Type a frequency".into(),
        None => "0.1 to 60 MHz only".into(),
    };
    dot(fb, 14, y + 74, &s, 3, t.ink);
    if let Some(b) = f.map(crate::bands::band_of) {
        let l = b.map_or("outside the amateur bands".into(), |i| format!("{} m band", BANDS[i].name));
        dot(fb, 14, y + 102, &l, 2, t.mu);
    }
    button(fb, KP_TUNE, "TUNE", 4, f.is_some());
    button(fb, KP_CLEAR, "CLEAR", 3, false);
    button(fb, KP_MEM, "MEMORIES", 3, false);
    for (i, l) in KP.iter().enumerate() {
        button(fb, cell(i, 3, 4, KP_AREA), l, if l.len() > 1 { 3 } else { 5 }, false);
    }
}

pub fn keypad_hit(x: i32, y: i32) -> Option<KeypadHit> {
    if inside(x, y, KP_TUNE, 2) {
        return Some(KeypadHit::Tune);
    }
    if inside(x, y, KP_CLEAR, 2) {
        return Some(KeypadHit::Clear);
    }
    if inside(x, y, KP_MEM, 2) {
        return Some(KeypadHit::Memories);
    }
    cell_at(x, y, KP.len(), 3, 4, KP_AREA).map(|i| match KP[i] {
        "DEL" => KeypadHit::Del,
        l => KeypadHit::Char(l.chars().next().unwrap()),
    })
}

// --------------------------------------------------------------- hafızalar

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum MemOp {
    #[default]
    Recall,
    Store,
    Erase,
}

pub enum MemHit {
    Slot(usize),
    Op(MemOp),
}
const MEM_STORE: Rect = (CLOSE.0 - 208, CLOSE.1, 100, CLOSE.3);
const MEM_ERASE: Rect = (CLOSE.0 - 104, CLOSE.1, 100, CLOSE.3);

pub fn draw_memory(fb: &mut Framebuffer, list: &[Option<(u64, u8)>; SLOTS], op: MemOp, mode_name: fn(&str) -> &'static str) {
    let hint = match op {
        MemOp::Recall => "tap to tune",
        MemOp::Store => "tap where to store",
        MemOp::Erase => "tap to erase",
    };
    frame(fb, "MEMORIES", hint);
    button(fb, MEM_STORE, "STORE", 3, op == MemOp::Store);
    button(fb, MEM_ERASE, "ERASE", 3, op == MemOp::Erase);
    let t = th();
    for (i, m) in list.iter().enumerate() {
        let r = cell(i, 4, 3, FULL);
        match m {
            Some((f, md)) => {
                let (c, mu) = key(fb, r, false);
                dot(fb, r.0 + 8, r.1 + 8, &format!("{}", i + 1), 2, mu);
                dot_c(fb, r.0 + r.2 / 2, r.1 + 30, &fmt_lcd(*f), 3, c);
                let band = crate::bands::band_of(*f).map_or(String::new(), |b| format!("{} m  ", BANDS[b].name));
                dot_c(fb, r.0 + r.2 / 2, r.1 + 62, &format!("{band}{}", mode_name(&md.to_string())), 2, mu);
            }
            None => {
                outline(fb, r.0, r.1, r.2, r.3, 1, t.ln);
                dot(fb, r.0 + 8, r.1 + 8, &format!("{}", i + 1), 2, t.mu);
                dot_c(fb, r.0 + r.2 / 2, r.1 + 37, "empty", 2, t.mu);
            }
        }
    }
}

pub fn memory_hit(x: i32, y: i32) -> Option<MemHit> {
    if inside(x, y, MEM_STORE, 2) {
        return Some(MemHit::Op(MemOp::Store));
    }
    if inside(x, y, MEM_ERASE, 2) {
        return Some(MemHit::Op(MemOp::Erase));
    }
    cell_at(x, y, SLOTS, 4, 3, FULL).map(MemHit::Slot)
}

// --------------------------------------------------------- görüntü ayarları
// Spektrum + ölçek alanında açılır; şelale altta akmaya devam eder. RESET ve
// CLOSE tuş çubuğundadır.

const SET_AREA: Rect = (0, Y0, W as i32, Y1 - Y0);
const SET_BTN: i32 = 52;
const SET_RESET: Rect = (0, KEY_Y, W as i32 / 6, 480 - KEY_Y);

const SET_LABELS: [&str; settings::COUNT] = [
    "WF level",
    "WF contrast",
    "Spec. range",
    "WF speed",
    "Palette",
    "Smoothing",
    "Peak hold",
    "Band plan",
    "Colors",
];

pub enum SettingsHit {
    Step(usize, bool),
    Reset,
}

fn set_value(s: &Settings, i: usize) -> String {
    match i {
        0 => format!("{:+}dB", s.wf_bright),
        1 | 2 => format!("{}dB", s.get(i)),
        3 => ["fastest", "fast", "medium", "slow"][(s.wf_every - 1).clamp(0, 3) as usize].into(),
        4 => PALETTES[s.palette as usize].0.into(),
        5 => format!("{}%", s.smooth),
        6 => ["off", "fast", "slow", "hold"][s.peak.clamp(0, 3) as usize].into(),
        7 => ["off", "IARU R1"][s.plan.clamp(0, 1) as usize].into(),
        _ => gfx::SKINS[s.skin.clamp(0, 3) as usize].into(),
    }
}

pub fn draw_settings(fb: &mut Framebuffer, s: &Settings) {
    let t = th();
    fill(fb, 0, Y0, W as i32, Y1 - Y0, t.bg);
    for i in 0..settings::COUNT {
        let (x, y, w, h) = cell(i, 3, 3, SET_AREA);
        fill(fb, x, y, w, h, t.key);
        for (bx, l) in [(x, if settings::cycles(i) { "<" } else { "-" }), (x + w - SET_BTN, if settings::cycles(i) { ">" } else { "+" })] {
            fill(fb, bx, y, SET_BTN, h, t.key2);
            dot_c(fb, bx + SET_BTN / 2, y + (h - 21) / 2, l, 3, t.ink);
        }
        dot_c(fb, x + w / 2, y + 6, SET_LABELS[i], 2, t.mu);
        dot_c(fb, x + w / 2, y + 26, &set_value(s, i), 3, t.ink);
    }
}

pub fn draw_settings_bar(fb: &mut Framebuffer) {
    let e = ("", "", false);
    draw_bar(fb, &[("RESET", "", false), e, e, e, e, ("CLOSE", "", false)]);
}

pub fn settings_hit(x: i32, y: i32) -> Option<SettingsHit> {
    if inside(x, y, SET_RESET, 0) {
        return Some(SettingsHit::Reset);
    }
    let i = cell_at(x, y, settings::COUNT, 3, 3, SET_AREA)?;
    let (cx, _, w, _) = cell(i, 3, 3, SET_AREA);
    // Dokunma alanı düğmeden biraz geniş
    if x < cx + SET_BTN + 14 {
        Some(SettingsHit::Step(i, false))
    } else if x >= cx + w - SET_BTN - 14 {
        Some(SettingsHit::Step(i, true))
    } else {
        None
    }
}

// ------------------------------------------------------ istasyon penceresi
// Çağrı işareti (dokunmatik klavye) ve elle UTC saati.

const KB_ROWS: [&str; 4] = ["1234567890", "QWERTYUIOP", "ASDFGHJKL/", "ZXCVBNM"];
const KB_X: i32 = 4;
const KB_COL: i32 = 79;
const KB_W: i32 = 75;
const KB_H: i32 = 47;
const KB_Y: i32 = Y0 + 56;
const KB_STEP: i32 = 51;
const ST_LCD: Rect = (100, Y0 + 5, 396, 46);
const ST_CANCEL: Rect = (504, Y0 + 5, 140, 46);
const ST_SAVE: Rect = (648, Y0 + 5, 145, 46);
const ST_TIME_Y: i32 = KB_Y + 4 * KB_STEP + 4;
const ST_TIME_H: i32 = 52;
/// Saat satırı: saat −/+, dakika −/+ düğmelerinin sol kenarları
const ST_HM: [i32; 4] = [150, 212, 370, 432];
const ST_SET: Rect = (520, ST_TIME_Y, 273, ST_TIME_H);

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum StationHit {
    Key(char),
    Del,
    Cancel,
    Save,
    Hour(bool),
    Min(bool),
    SetTime,
    Inside,
}

fn kb_rect(row: usize, col: usize) -> (i32, i32) {
    (KB_X + col as i32 * KB_COL, KB_Y + row as i32 * KB_STEP)
}

/// Klavyedeki DEL tuşu: son sıranın sağında, üç tuş genişliğinde
fn del_rect() -> Rect {
    let (x, y) = kb_rect(3, 7);
    (x, y, 3 * KB_COL - (KB_COL - KB_W), KB_H)
}

/// `call`: düzenlenen çağrı işareti, `hh`/`mm`: kurulacak UTC saati
pub fn draw_station(fb: &mut Framebuffer, call: &str, hh: u32, mm: u32) {
    let (t, h) = (th(), head());
    fill(fb, 0, Y0, W as i32, KEY_Y - Y0, t.bg);
    dot(fb, 14, Y0 + 18, "CALL", 3, t.ink);
    let (x, y, w, hh_) = ST_LCD;
    fill(fb, x, y, w, hh_, h.bg);
    for i in 0..12 {
        gfx::cell(fb, x + 12 + i * 30, y + 3, 5, h.cell);
    }
    let e = dot(fb, x + 12, y + 3, call, 5, h.ink);
    if call.len() < 12 {
        for i in 0..5 {
            fill(fb, e + i * 5, y + 38, 4, 4, h.ink);
        }
    }
    button(fb, ST_CANCEL, "CANCEL", 3, false);
    button(fb, ST_SAVE, "SAVE", 3, true);
    for (r, row) in KB_ROWS.iter().enumerate() {
        for (c, ch) in row.chars().enumerate() {
            let (x, y) = kb_rect(r, c);
            let mut b = [0u8; 4];
            button(fb, (x, y, KB_W, KB_H), ch.encode_utf8(&mut b), 4, false);
        }
    }
    button(fb, del_rect(), "DEL", 3, false);
    let y = ST_TIME_Y;
    dot(fb, 14, y + 16, "UTC", 3, t.mu);
    dot(fb, 84, y + 9, &format!("{hh:02}"), 5, t.ink);
    dot(fb, 280, y + 9, &format!(":{mm:02}"), 5, t.ink);
    for (i, &bx) in ST_HM.iter().enumerate() {
        button(fb, (bx, y, 58, ST_TIME_H), if i % 2 == 0 { "-" } else { "+" }, 3, false);
    }
    two_line(fb, ST_SET, "SET TIME", 3, "press at second :00", true);
}

pub fn station_hit(x: i32, y: i32) -> StationHit {
    if inside(x, y, ST_CANCEL, 2) {
        return StationHit::Cancel;
    }
    if inside(x, y, ST_SAVE, 2) {
        return StationHit::Save;
    }
    for (r, row) in KB_ROWS.iter().enumerate() {
        for (c, ch) in row.chars().enumerate() {
            let (bx, by) = kb_rect(r, c);
            if inside(x, y, (bx, by, KB_W, KB_H), 2) {
                return StationHit::Key(ch);
            }
        }
    }
    if inside(x, y, del_rect(), 2) {
        return StationHit::Del;
    }
    for (i, &bx) in ST_HM.iter().enumerate() {
        if inside(x, y, (bx, ST_TIME_Y, 58, ST_TIME_H), 2) {
            let up = i % 2 == 1;
            return if i < 2 { StationHit::Hour(up) } else { StationHit::Min(up) };
        }
    }
    if inside(x, y, ST_SET, 2) {
        return StationHit::SetTime;
    }
    StationHit::Inside
}

// ---------------------------------------------------- açılış ve ABOUT

/// Adama yazısı (açılışta ve ABOUT penceresinde), y'den başlayarak
fn dedication(fb: &mut Framebuffer, y: i32, ink: u16, mu: u16) {
    let cx = W as i32 / 2;
    dot_c(fb, cx, y, "Dedicated to", 2, mu);
    dot_c(fb, cx, y + 24, "Hans Summers, G0UPL", 5, ink);
    dot_c(fb, cx, y + 74, "designer of the QMX", 3, mu);
}

/// QMX'in ön yüzü, çizgiyle: ışıklı LCD, iki düğme ve iki tuş
fn draw_qmx(fb: &mut Framebuffer, x: i32, y: i32) {
    const QW: i32 = 312;
    const QH: i32 = 136;
    let t = th();
    // Gövde: köşeleri kırık dış çizgi, vidalar
    fill(fb, x + 4, y, QW - 8, QH, t.key);
    fill(fb, x, y + 4, QW, QH - 8, t.key);
    for (a, b, w, h) in [(4, 0, QW - 8, 2), (4, QH - 2, QW - 8, 2), (0, 4, 2, QH - 8), (QW - 2, 4, 2, QH - 8)] {
        fill(fb, x + a, y + b, w, h, t.mu);
    }
    for (a, b) in [(2, 2), (QW - 4, 2), (2, QH - 4), (QW - 4, QH - 4)] {
        fill(fb, x + a, y + b, 2, 2, t.mu);
    }
    for (a, b) in [(11, 11), (QW - 12, 11), (11, QH - 12), (QW - 12, QH - 12)] {
        gfx::ring(fb, x + a, y + b, 0.0, 3.0, t.ln);
    }
    // LCD: 16 × 2 karakter; her renk düzeninde kendi sarı yeşiliyle
    let (lx, ly) = (x + 26, y + 26);
    let (glass, ghost, ink) = (gfx::rgb(0xb4d81c), gfx::rgb(0xa9cc1a), gfx::rgb(0x0c1301));
    fill(fb, lx - 8, ly - 8, 208, 56, t.ln);
    fill(fb, lx - 5, ly - 5, 202, 50, glass);
    for r in 0..2 {
        for c in 0..16 {
            fill(fb, lx + c * 12, ly + r * 22, 10, 16, ghost);
        }
    }
    dot(fb, lx, ly, "A 14,074,00 DG  ", 2, ink);
    dot(fb, lx, ly + 22, "G0UPL         73", 2, ink);
    dot(fb, x + 22, y + 92, "QMX", 4, t.ink);
    dot(fb, x + 100, y + 105, "transceiver", 2, t.mu);
    // Tuşlar ve iki düğme (ses ve ayar)
    for (cx, cy, r) in [(QW - 45, 46, 22), (QW - 45, 100, 18)] {
        gfx::ring(fb, x + cx, y + cy, 0.0, r as f32, t.key2);
        gfx::ring(fb, x + cx, y + cy, r as f32 - 2.0, r as f32, t.mu);
        fill(fb, x + cx - 1, y + cy - r + 5, 3, r / 2, tint(t.ink, |a| a.freq));
    }
}

/// Şelale görünümünde Mors: gürültünün içinde nokta ve çizgiler, altında harfler
fn draw_morse(fb: &mut Framebuffer, y: i32, h: i32, text: &str) {
    // Nokta 1, çizgi 3, işaret arası 1, harf arası 3, kelime arası 7 birim
    let mut marks: Vec<(i32, i32)> = Vec::new();
    let mut letters: Vec<(i32, i32, char)> = Vec::new();
    let mut u = 0;
    for ch in text.chars() {
        let Some(p) = crate::morse::encode(ch) else {
            u += 4;
            continue;
        };
        let u0 = u;
        for m in p.chars() {
            let n = if m == '-' { 3 } else { 1 };
            marks.push((u, n));
            u += n + 1;
        }
        letters.push((u0, u - 1, ch));
        u += 2;
    }
    let units = (u - 3).max(1);
    let s = ((W as i32 - 40) / units).max(1);
    let x0 = (W as i32 - units * s) / 2;
    // Gürültü (sabit tohum: her açılışta aynı desen)
    let mut seed = 0x6055u32;
    for yy in y..y + h {
        for p in &mut fb.buf[yy as usize * W..(yy as usize + 1) * W] {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            *p = gfx::ramp(0.05 + (seed >> 24) as f32 / 255.0 * 0.17);
        }
    }
    let cy = y + 9;
    for (a, n) in marks {
        let (x, w) = (x0 + a * s, n * s);
        gfx::shade(fb, x - 1, cy - 2, w + 2, 14, gfx::ramp(0.45), 150);
        fill(fb, x, cy, w, 10, gfx::ramp(0.78));
        fill(fb, x, cy + 3, w, 4, gfx::ramp(1.0));
    }
    let t = th();
    fill(fb, 0, y + h - 20, W as i32, 20, t.bg);
    for (a, b, ch) in letters {
        let mut buf = [0u8; 4];
        dot_c(fb, x0 + (a + b) * s / 2, y + h - 16, ch.encode_utf8(&mut buf), 2, t.mu);
    }
}

/// `info`: ağ ve sürüm satırları
pub fn draw_about(fb: &mut Framebuffer, info: &[String]) {
    frame(fb, "ABOUT", "QMXPan Special Edition");
    let t = th();
    draw_qmx(fb, 12, Y0 + 54);
    let (x, y) = (352, Y0 + 58);
    dot(fb, x, y, "Dedicated to", 2, t.mu);
    dot(fb, x, y + 24, "Hans Summers", 6, tint(t.ink, |a| a.freq));
    dot(fb, x, y + 76, "G0UPL", 4, tint(t.ink, |a| a.mode));
    dot(fb, x, y + 114, "designer of the QMX", 3, t.mu);
    draw_morse(fb, Y0 + 200, 48, "TNX HANS G0UPL 73");
    let y = Y0 + 258;
    if let Some(l) = info.first() {
        dot(fb, 12, y, l, 2, t.ink);
    }
    let rest: String = info[1.min(info.len())..].join("   ").chars().take(64).collect();
    dot(fb, 12, y + 21, &rest, 2, t.mu);
    dot(fb, 12, y + 42, "Independent project, not affiliated with QRP Labs", 2, t.mu);
}

/// Açılış ekranı: QMX'inki gibi iki satırlık LCD, altında adama
pub fn draw_splash(fb: &mut Framebuffer) {
    let (t, h) = (th(), head());
    fb.buf.fill(t.bg);
    fill(fb, 0, 84, W as i32, 140, h.bg);
    // 16 × 2 karakter, 8 piksel adım: gerçek LCD'nin oranı
    for r in 0..2 {
        for c in 0..16 {
            gfx::cell(fb, 20 + c * 48, 88 + r * 68, 8, h.cell);
        }
    }
    dot(fb, 20, 88, "QMXPan", 8, h.ink);
    dot_r(fb, 780, 88, env!("CARGO_PKG_VERSION"), 8, h.ink);
    dot(fb, 20, 156, "Special Edition", 8, h.ink);
    dedication(fb, 280, tint(t.ink, |a| a.freq), t.mu);
    let s = "TA4SO";
    dot(fb, W as i32 - 14 - dot_w(s, 2), 456, s, 2, t.mu);
}
