//! Panadapter ekranı (özel sürüm: QMX'in nokta matris LCD'sinin grafik hâli).
//!
//! ```text
//!   0 ┌ LCD 1. satır: A · frekans · mod · filtre · S                          ┐
//!  50 │ LCD 2. satır: S-metre (gönderirken güç/SWR, sorunda yazı) · UTC       │
//! 100 │ spektrum: dolgulu iz, tepe çizgisi, istasyon etiketleri               │
//! 236 │ bant planı şeridi ve frekans ölçeği                                   │
//! 262 │ şelale (162 satır); menüler bunun yerine açılır                       │
//! 424 │ tuş çubuğu: BAND · MODE · FT8 · CW · ZOOM · MENU, değerleriyle        │
//!     └───────────────────────────────────────────────────────────────────────┘
//! ```
//! Yatay eksen 48 kHz: 800 piksel × 60 Hz. Ekranın ortası (x=400) QMX'in LO
//! frekansıdır; QMX'te LO, ayar frekansının 12 kHz altında durur, bu yüzden
//! ayar işareti x=600'dedir.

use crate::dsp::N;
use crate::gfx::{self, blend, dot, dot_c, dot_r, dot_w, fill, head, th, tint};
use crate::lcd::{Framebuffer, W};
use crate::settings::Settings;

// --------------------------------------------------------------- yerleşim

/// Üstteki LCD: 26 × 2 karakter, 5 piksel nokta adımı
pub const TOP_H: usize = 100;
const LP: i32 = 5;
const LX: i32 = 12;
const LCOLS: i32 = 26;
const ROW1: i32 = 8;
const ROW2: i32 = 53;
/// Karakter sütununun sol kenarı
const fn col(c: i32) -> i32 {
    LX + c * 6 * LP
}
/// Sütunlar: frekans, mod, filtre, S birimi, bağlantı ışıkları, saat
const C_FREQ: i32 = 2;
const C_MODE: i32 = 13;
const C_FILT: i32 = 18;
const C_S: i32 = 22;
const C_LINK: i32 = 16;
const C_CLK: i32 = 18;
/// S-metre çubuğu: 16 hücre × 5 bölme
const SEG_N: i32 = 80;

pub const SPEC_Y: usize = TOP_H;
pub const SPEC_H: usize = 136;
const PLAN_H: usize = 5;
pub const SCALE_Y: usize = SPEC_Y + SPEC_H;
pub const SCALE_H: usize = 26;
pub const WF_Y: usize = SCALE_Y + SCALE_H;
pub const WF_H: usize = 162;
/// Tuş çubuğunun başladığı satır
pub const KEY_Y: i32 = (WF_Y + WF_H) as i32;
const KEY_H: i32 = 480 - KEY_Y;

/// Spektrum 32 piksellik dikey dilimler hâlinde çizilir
const TILE: usize = 32;
const TILES: usize = W / TILE;

/// QMX'te LO, ayar frekansının bu kadar altında (CW dışındaki modlarda).
/// CW'de buna QMX'in "CW offset" değeri eklenir (varsayılan 700 Hz):
/// IF = 12000 + CW offset. Bkz. dsp::IF_HZ.
pub const LO_OFFSET: i64 = 12_000;
/// ×1'de LO'nun iki yanında örtülen bin (46.9 Hz/bin): yalnız DC'nin kendisi
const LO_GAP: usize = 1;
/// LO'nun gürültü eteğinin düzleştirildiği uzaklık (bin, ±1,1 kHz). Etek 17 m ve
/// yukarısında, bant gürültüsü düşük olduğu için belirgindir (`Ui::track_lo`)
const LO_SKIRT: usize = 24;
/// Eteğin karşılaştırıldığı gürültü: LO_SKIRT'in dışından buraya kadar
const LO_REF: usize = 40;
/// Bant değişince eteğin hızlı öğrenildiği kare sayısı (~3 sn)
const LO_FAST: u32 = 72;
/// Ekranın yarı genişliği (piksel)
pub const W_HALF: i64 = W as i64 / 2;

/// Yatay eksen: büyütmeye göre Hz/piksel, ayar çizgisinin yeri, LO bölgesi.
/// ×1: 48 kHz, ortada LO, ayar çizgisi LO + IF'te. Büyütmede ortada ayar frekansı.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct View {
    pub zoom: u32,
    /// Ayar frekansının LO'ya göre konumu (Hz): 12000, CW'de 12000 + CW offset
    pub if_hz: i64,
    /// Büyütmede ekran ortasının ayar frekansına uzaklığı (Hz). FT8/FT4 açıkken
    /// +1500: ayarın 0..3 kHz üstündeki dijital bant ortaya gelir. ×1'de etkisiz.
    pub ofs: i64,
}

// Not: hesaplar tam sayıyla (Hz/piksel = 60/zoom). f64 kullanan sürüm Xtensa
// LLVM'de "Cannot select: Constant<32000>" derleme hatası veriyordu.
impl View {
    /// `px` piksel kaç Hz (60/zoom Hz/piksel)
    pub fn px_to_hz(&self, px: i64) -> i64 {
        px * 60 / self.zoom as i64
    }
    /// `hz` kaç piksel (aşağı yuvarlanır)
    pub fn hz_to_px(&self, hz: i64) -> i64 {
        hz * self.zoom as i64 / 60
    }
    pub fn dial_x(&self) -> i32 {
        if self.zoom == 1 {
            (W as i64 / 2 + self.if_hz / 60) as i32
        } else {
            (W as i64 / 2 - self.hz_to_px(self.ofs)) as i32
        }
    }
    /// LO sızıntısının örtüldüğü "veri yok" bölgesi: ortanın iki yanında LO_GAP bin
    pub fn lo_region(&self) -> Option<(usize, usize)> {
        (self.zoom == 1).then_some(((N / 2 - LO_GAP) * W / N, (N / 2 + LO_GAP) * W / N))
    }
    /// Ekranın ortasındaki (x=400) frekans
    pub fn center(&self, dial: u64) -> i64 {
        if self.zoom == 1 {
            dial as i64 - self.if_hz
        } else {
            dial as i64 + self.ofs
        }
    }
    pub fn x_to_freq(&self, x: i32, dial: u64) -> u64 {
        (self.center(dial) + self.px_to_hz(x as i64 - W as i64 / 2)).max(0) as u64
    }
    fn in_lo(&self, x: usize) -> bool {
        self.lo_region().is_some_and(|(a, b)| x >= a && x <= b)
    }
}

/// QMX mod düğmeleri (CAT kodları: MD1 LSB, MD2 USB, MD3 CW, MD6 DIGI,
/// MD5 AM — QMX yazılımı 1_04_001'den beri, deneysel ve yalnız alma)
pub const MODES: [&str; 5] = ["LSB", "USB", "CW", "DIGI", "AM"];

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Key {
    Band,
    Mode,
    Ft8,
    Cw,
    Zoom,
    Menu,
}
const KEYS: [(Key, &str); 6] = [
    (Key::Band, "BAND"),
    (Key::Mode, "MODE"),
    (Key::Ft8, "FT8"),
    (Key::Cw, "CW"),
    (Key::Zoom, "ZOOM"),
    (Key::Menu, "MENU"),
];

/// Şelalenin altındaki CW metin paneli yüksekliği
const PANEL_H: usize = 52;

/// Spektrumda gösterilen istasyon etiketi (FT8 çözümleri)
#[derive(Clone, PartialEq, Debug)]
pub struct Label {
    /// Sinyalin RF frekansı (Hz)
    pub rf: u64,
    pub text: String,
    /// Tür: th().mine / cq / other / dx
    pub color: u16,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Panel {
    None,
    Cw,
    Ft8,
}

/// i. tuşun sol kenarı (6 tuş 800 pikseli böler)
pub fn key_x(i: usize) -> i32 {
    (i as i32 * W as i32) / 6
}

/// Tuş çubuğunda dokunulan tuşun sırası
pub fn key_index(x: i32, y: i32) -> Option<usize> {
    (y >= KEY_Y && (0..W as i32).contains(&x)).then(|| (x * 6 / W as i32) as usize)
}

/// Tuş çubuğunu çizer: (yazı, altındaki değer, açık mı); boş yazılı yer boş kalır.
/// Alt sayfalar (METERS, PROPAGATION) ve DISPLAY penceresi de bunu kullanır.
pub fn draw_bar(fb: &mut Framebuffer, keys: &[(&str, &str, bool); 6]) {
    let t = th();
    fill(fb, 0, KEY_Y, W as i32, KEY_H, t.bg);
    fill(fb, 0, KEY_Y, W as i32, 1, t.ln);
    for (i, (label, val, on)) in keys.iter().enumerate() {
        let (x, w) = (key_x(i), W as i32 / 6);
        if i > 0 {
            fill(fb, x, KEY_Y + 10, 1, KEY_H - 19, t.ln);
        }
        if label.is_empty() {
            continue;
        }
        if *on {
            fill(fb, x + 4, KEY_Y + 4, w - 6, KEY_H - 8, t.sel);
        }
        let (c, vc) = if *on { (t.on_sel, t.on_sel) } else { (t.ink, tint(t.mu, |a| a.value)) };
        let cx = x + w / 2 + 1;
        if val.is_empty() {
            dot_c(fb, cx, KEY_Y + 18, label, 3, c);
        } else {
            dot_c(fb, cx, KEY_Y + 8, label, 3, c);
            dot_c(fb, cx, KEY_Y + 34, val, 2, vc);
        }
    }
}

/// Tuş çubuğunda dokunulan tuş
pub fn key_at(x: i32, y: i32) -> Option<Key> {
    key_index(x, y).map(|i| KEYS[i].0)
}

/// Üstteki LCD'de dokunulan yer
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum TopHit {
    Freq,
    /// Frekansın son üç basamağı: ayar adımını (imleci) değiştirir
    Step,
    Mode,
    Meter,
    Clock,
}

pub fn top_at(x: i32, y: i32) -> Option<TopHit> {
    if y >= TOP_H as i32 {
        return None;
    }
    Some(if y >= ROW2 - 4 {
        if x < col(C_CLK) - 8 { TopHit::Meter } else { TopHit::Clock }
    } else if x < col(C_FREQ + 7) - 3 {
        TopHit::Freq
    } else if x < col(C_MODE) - 15 {
        TopHit::Step
    } else if x < col(C_S) - 3 {
        TopHit::Mode
    } else {
        TopHit::Meter
    })
}

/// Seçili modun alıcı penceresi, ayar frekansına göre Hz cinsinden (alt, üst).
/// Genişlik QMX'ten (FW) okunamazsa varsayılanlar: SSB/DIGI 2700, CW 300 Hz.
pub fn passband(mode: &str, width: Option<u32>) -> Option<(i64, i64)> {
    let w = |def: u32| width.filter(|&w| w > 0).unwrap_or(def) as i64;
    match mode {
        "USB" | "DIGI" => Some((0, w(2700))),
        "LSB" | "DIGI-R" => Some((-w(2700), 0)),
        "CW" | "CW-R" => Some((-w(300) / 2, w(300) / 2)),
        // QMX AM filtresi 150-3200 Hz (ses): taşıyıcının iki yanında 3.2 kHz
        "AM" => Some((-w(3200), w(3200))),
        "FM" => Some((-w(10000) / 2, w(10000) / 2)),
        _ => None,
    }
}

/// S birimi: S9 = -73 dBm, S birimi başına 6 dB (S1 = -121 dBm)
pub fn s_units(dbm: f32) -> String {
    if dbm > -73.0 {
        format!("S9+{:.0}", dbm + 73.0)
    } else {
        let s = (9.0 + (dbm + 73.0) / 6.0).floor().max(0.0);
        format!("S{s:.0}")
    }
}

pub fn fmt_freq(hz: u64) -> String {
    let mhz = hz / 1_000_000;
    let khz = (hz / 1000) % 1000;
    let h = hz % 1000;
    format!("{mhz}.{khz:03}.{h:03}")
}

/// S-metrenin rengi (yalnız renkli ekranda): S9'a kadar yeşil, +20'ye kadar kehribar, üstü kırmızı
fn s_color(dbm: i32, mono: u16) -> u16 {
    if dbm <= -73 {
        tint(mono, |a| a.ok)
    } else if dbm <= -53 {
        tint(mono, |a| a.warn)
    } else {
        tint(mono, |a| a.bad)
    }
}

/// QMX'in ekranındaki gibi virgüllü: "14,074,000"
pub fn fmt_lcd(hz: u64) -> String {
    format!("{},{:03},{:03}", hz / 1_000_000, (hz / 1000) % 1000, hz % 1000)
}

// ---------------------------------------------------------------- paletler

type Stops = &'static [(f32, (f32, f32, f32))];
pub const PALETTES: [(&str, Stops); 6] = [
    // siyah → lacivert → mavi → camgöbeği → sarı → kırmızı → beyaz
    (
        "Classic",
        &[
            (0.00, (0.0, 0.0, 0.0)),
            (0.15, (0.0, 0.0, 0.35)),
            (0.35, (0.0, 0.25, 0.85)),
            (0.55, (0.0, 0.85, 0.85)),
            (0.72, (1.0, 0.95, 0.0)),
            (0.88, (1.0, 0.15, 0.0)),
            (1.00, (1.0, 1.0, 1.0)),
        ],
    ),
    ("Gray", &[(0.0, (0.0, 0.0, 0.0)), (1.0, (1.0, 1.0, 1.0))]),
    (
        "Amber",
        &[
            (0.00, (0.0, 0.0, 0.0)),
            (0.40, (0.35, 0.12, 0.0)),
            (0.75, (1.0, 0.6, 0.0)),
            (1.00, (1.0, 1.0, 0.7)),
        ],
    ),
    // Gece mavisi → camgöbeği → açık yeşil → beyaz
    (
        "Ocean",
        &[
            (0.00, (0.02, 0.043, 0.094)),
            (0.20, (0.043, 0.141, 0.278)),
            (0.40, (0.059, 0.373, 0.549)),
            (0.60, (0.133, 0.765, 0.839)),
            (0.80, (0.851, 0.969, 0.690)),
            (1.00, (1.0, 1.0, 1.0)),
        ],
    ),
    (
        "Inferno",
        &[
            (0.00, (0.027, 0.024, 0.059)),
            (0.20, (0.137, 0.078, 0.322)),
            (0.40, (0.416, 0.122, 0.494)),
            (0.60, (0.769, 0.235, 0.424)),
            (0.80, (0.976, 0.545, 0.290)),
            (1.00, (1.0, 0.933, 0.690)),
        ],
    ),
    // Ekranın kendi rengi; duraklar renk düzeninden gelir (Theme::ramp)
    ("Theme", &[]),
];

fn palette(idx: usize) -> [u16; 256] {
    let stops = PALETTES[idx.min(PALETTES.len() - 1)].1;
    if stops.is_empty() {
        return core::array::from_fn(|i| gfx::ramp(i as f32 / 255.0));
    }
    let mut p = [0u16; 256];
    for (i, out) in p.iter_mut().enumerate() {
        let t = i as f32 / 255.0;
        let k = stops
            .windows(2)
            .position(|w| t <= w[1].0)
            .unwrap_or(stops.len() - 2);
        let (t0, c0) = stops[k];
        let (t1, c1) = stops[k + 1];
        let f = ((t - t0) / (t1 - t0)).clamp(0.0, 1.0);
        let mix = |a: f32, b: f32| a + (b - a) * f;
        let (r, g, b) = (mix(c0.0, c1.0), mix(c0.1, c1.1), mix(c0.2, c1.2));
        let hex = ((r * 255.0) as u32) << 16 | ((g * 255.0) as u32) << 8 | (b * 255.0) as u32;
        *out = gfx::rgb(hex);
    }
    p
}

// ------------------------------------------------------------- üstteki LCD

/// Üstteki LCD'de gösterilen her şey; yalnızca değişen parça yeniden çizilir.
#[derive(Clone, PartialEq, Default)]
pub struct Hdr {
    pub dial: Option<u64>,
    /// Dokunarak ayarın adımı (Hz): imleç bu basamağın altında durur
    pub step: u64,
    pub mode: String,
    /// Alıcı filtresi, en çok 4 karakter ("3.2k", "300")
    pub filter: String,
    /// Dolu ise S-metre yerine iki satır yazı: (uyarı ya da durum, ayrıntı)
    pub msg: Option<(String, String)>,
    /// dBm, tam sayıya yuvarlanmış (1 dB değişimde yeniden çizilir)
    pub smeter: Option<i32>,
    /// Gönderim: (güç onda bir W, SWR yüzde bir)
    pub tx: Option<(Option<i32>, Option<i32>)>,
    /// Bağlantılar: I/Q, WiFi, DX cluster (0 yok, 1 hazırlanıyor, 2 var)
    pub links: [u8; 3],
    /// UTC saati "21:31:17" (saat ayarlı değilse boş)
    pub utc: String,
}

pub struct Ui {
    /// Her piksel sütunu için yumuşatılmış dB
    smooth: Vec<f32>,
    /// Tepe tutma (dB)
    peak: Vec<f32>,
    /// Gürültü tabanı (yavaşça izlenir)
    floor: f32,
    floor_tick: u32,
    /// Spektrumun alt sınırı: 5 dB'ye yuvarlanmış, ızgara etiketleri buna göre
    bottom: f32,
    palette: [u16; 256],
    set: Settings,
    spectrum_hidden: bool,
    /// Bir pencere ya da alt sayfa şelaleyi örtüyor: oraya çizim yapılmaz
    covered: bool,
    /// Şelalenin çizildiği ayar frekansı (yatay kaydırma için)
    wf_dial: Option<i64>,
    /// Yatay eksen (büyütme)
    view: View,
    /// LO'dan j bin uzaktaki ortalama seviye, en yüksek fazlalık ve daralma sayacı
    lo_avg: [f32; LO_REF + 1],
    lo_fast: u32,
    lo_dial: u64,
    /// Spektrumun üstündeki istasyon etiketleri
    labels: Vec<Label>,
    /// Çizilen etiketlerin ekran dikdörtgenleri ve RF frekansları
    label_hits: Vec<(i32, i32, i32, i32, u64)>,
    ft8_key: &'static str,
    /// Tuş çubuğunda açık gösterilen tuşlar
    active: Vec<Key>,
    /// Çubuk şu an başkasının (alt sayfa ya da DISPLAY penceresi)
    bar_taken: bool,
    /// Üstteki LCD baştan çizilsin
    hdr_all: bool,
    wf_acc: Vec<f32>,
    wf_count: u32,
    // Kare başına geçici tamponlar (ana görev yığını küçük; burada tutulur)
    col: Vec<f32>,
    sorted: Vec<f32>,
    /// İzin yüksekliği, 1/16 piksel
    ty: Vec<i32>,
    /// İzin ve tepe çizgisinin sütundaki parçaları; önceki kareninkiler `old`da
    seg: Vec<Seg>,
    old: Vec<Seg>,
    /// Sütun sınıfı: zemin renginin hangi tablodan alınacağı
    class: Vec<u8>,
    /// Sınıf başına, satır satır zemin ve dolgu rengi
    bg: [Vec<u16>; CLASSES],
    fill: [Vec<u16>; CLASSES],
    /// Baştan sona çizilecek dilimler (bit = dilim)
    force: u32,
    cursor: Option<usize>,
    /// Geçiş bandı piksel aralığı
    pb: Option<(usize, usize)>,
    /// Üst katman (dBm ve istasyon etiketleri) ve satır başına dolu dilimler
    over: Framebuffer,
    over_tiles: Vec<u32>,
    /// Tabloların hangi durum için hazırlandığı
    layers_for: Option<(i32, Option<(usize, usize)>, i32)>,
    over_for: Option<u64>,
    last: Hdr,
    /// Şelalenin o anki yüksekliği (metin paneli açıksa kısalır)
    wf_h: usize,
    // Ekran dışı katmanlar: hazırlanıp tek seferde kopyalanır (titreme olmasın)
    top: Framebuffer,
    /// Boş LCD: zemin ve sönük karakter hücreleri
    blank: Framebuffer,
    cw_layer: Framebuffer,
    ft8_layer: Framebuffer,
    pop: Framebuffer,
    /// CAL ofseti (dB): ızgara etiketleri dBm gösterir
    pub cal: f32,
    t_spec_us: u64,
    t_wf_us: u64,
    wf_lines: u32,
}

/// Bir sütunda izin [a, b) ve tepe çizgisinin [pa, pb] kapladığı yer.
/// a, b 1/16 piksel; pa, pb piksel.
#[derive(Clone, Copy, PartialEq)]
struct Seg {
    a: i16,
    b: i16,
    pa: i16,
    pb: i16,
}
const NO_SEG: Seg = Seg {
    a: (SPEC_H * 16) as i16,
    b: (SPEC_H * 16) as i16,
    pa: i16::MAX,
    pb: i16::MIN,
};

const CLASSES: usize = 4;
const C_PLAIN: u8 = 0;
const C_PASS: u8 = 1;
const C_EDGE: u8 = 2;
const C_LO: u8 = 3;
/// Ayar çizgisi (tablosu yok, düz renk)
const C_DIAL: u8 = 4;

impl Ui {
    /// Yalnızca hazırlar; ilk çizim için `repaint` çağrılır.
    pub fn new() -> Self {
        let set = Settings::default();
        Self {
            smooth: vec![-130.0; W],
            peak: vec![-200.0; W],
            floor: -125.0,
            floor_tick: 0,
            bottom: -135.0,
            palette: palette(set.palette as usize),
            set,
            spectrum_hidden: false,
            covered: false,
            wf_dial: None,
            view: View { zoom: 1, if_hz: LO_OFFSET, ofs: 0 },
            lo_avg: [f32::NAN; LO_REF + 1],
            lo_fast: LO_FAST,
            lo_dial: 0,
            labels: Vec::new(),
            label_hits: Vec::new(),
            ft8_key: "off",
            active: Vec::new(),
            bar_taken: false,
            hdr_all: true,
            wf_acc: vec![f32::MIN; W],
            wf_count: 0,
            col: vec![0.0; W],
            sorted: vec![0.0; W],
            ty: vec![0; W],
            seg: vec![NO_SEG; W],
            old: vec![NO_SEG; W],
            class: vec![C_PLAIN; W],
            bg: core::array::from_fn(|_| vec![0; SPEC_H]),
            fill: core::array::from_fn(|_| vec![0; SPEC_H]),
            force: u32::MAX,
            cursor: None,
            pb: None,
            over: Framebuffer::layer(SPEC_H, 0),
            over_tiles: vec![0; SPEC_H],
            layers_for: None,
            over_for: None,
            last: Hdr::default(),
            wf_h: WF_H,
            top: Framebuffer::layer(TOP_H, 0),
            blank: Framebuffer::layer(TOP_H, 0),
            cw_layer: Framebuffer::layer(PANEL_H, 0),
            ft8_layer: Framebuffer::layer(WF_H, 0),
            pop: Framebuffer::layer(480, 0),
            cal: 0.0,
            t_spec_us: 0,
            t_wf_us: 0,
            wf_lines: 0,
        }
    }

    // --------------------------------------------------------- üstteki LCD

    pub fn header(&mut self, fb: &mut Framebuffer, h: &Hdr) {
        let old = core::mem::replace(&mut self.last, h.clone());
        let all = core::mem::take(&mut self.hdr_all);
        if all || h.dial != old.dial || h.step != old.step {
            self.draw_freq(fb, h);
        }
        if all || h.mode != old.mode || h.filter != old.filter || h.dial.is_some() != old.dial.is_some() {
            self.draw_mode(fb, h);
        }
        if all || h.smeter != old.smeter || h.tx.is_some() != old.tx.is_some() {
            self.draw_s(fb, h);
        }
        if all || h.smeter != old.smeter || h.msg != old.msg || h.tx != old.tx || h.links != old.links {
            self.draw_meter(fb, h);
        }
        if all || h.utc != old.utc {
            self.draw_clock(fb, h);
        }
        // Tuşların altındaki band ve mod da değişir
        let band = |d: Option<u64>| d.map(crate::bands::band_of);
        if !self.bar_taken && (h.mode != old.mode || band(h.dial) != band(old.dial)) {
            let a = core::mem::take(&mut self.active);
            self.draw_keys(fb, &a);
        }
    }

    /// Boş LCD'yi gösterir; sıradaki `header` her parçayı baştan çizer
    pub fn header_blank(&mut self, fb: &mut Framebuffer) {
        blit(fb, &self.blank, 0);
        self.hdr_all = true;
    }

    /// LCD'nin bir parçasını boş hâline döndürür
    fn top_clear(&mut self, x: i32, y: i32, w: i32, h: i32) {
        let (x0, x1) = (x.max(0) as usize, (x + w).min(W as i32) as usize);
        for y in y as usize..(y + h) as usize {
            self.top.buf[y * W + x0..y * W + x1].copy_from_slice(&self.blank.buf[y * W + x0..y * W + x1]);
        }
    }

    /// LCD'nin bir parçasını ekrana kopyalar
    fn top_show(&self, fb: &mut Framebuffer, x: i32, y: i32, w: i32, h: i32) {
        let (x0, x1) = (x.max(0) as usize, (x + w).min(W as i32) as usize);
        for y in y as usize..(y + h) as usize {
            fb.buf[y * W + x0..y * W + x1].copy_from_slice(&self.top.buf[y * W + x0..y * W + x1]);
        }
    }

    fn draw_freq(&mut self, fb: &mut Framebuffer, h: &Hdr) {
        let w = col(C_MODE) - LP;
        self.top_clear(0, 0, w, 50);
        let (o, c) = (&mut self.top, tint(head().ink, |a| a.freq));
        match h.dial {
            Some(f) => {
                dot(o, col(0), ROW1, "A", LP, head().ink);
                dot(o, col(C_FREQ), ROW1, &format!("{:>10}", fmt_lcd(f)), LP, c);
                // İmleç, QMX'teki gibi hücrenin 8. satırında
                let k = match h.step {
                    0..=9 => 9,
                    10..=99 => 8,
                    100..=999 => 7,
                    _ => 5,
                };
                let w = if gfx::dark(c) { LP } else { LP - 1 };
                for i in 0..5 {
                    fill(o, col(C_FREQ + k) + i * LP, ROW1 + 7 * LP, w, LP - 1, c);
                }
            }
            None => {
                dot(o, col(0), ROW1, "QMXPan", LP, c);
            }
        }
        self.top_show(fb, 0, 0, w, 50);
    }

    fn draw_mode(&mut self, fb: &mut Framebuffer, h: &Hdr) {
        let (x, w) = (col(C_MODE) - LP, col(C_S) - col(C_MODE));
        self.top_clear(x, 0, w, 50);
        let (o, c) = (&mut self.top, head().ink);
        if h.dial.is_some() {
            let m = match h.mode.as_str() {
                "DIGI-R" => "DG-R",
                m if m.len() > 4 => "?",
                m => m,
            };
            dot(o, col(C_MODE), ROW1, m, LP, tint(c, |a| a.mode));
            dot(o, col(C_FILT), ROW1, &h.filter, LP, tint(c, |a| a.filter));
        } else {
            dot(o, col(C_MODE), ROW1, env!("CARGO_PKG_VERSION"), LP, c);
        }
        self.top_show(fb, x, 0, w, 50);
    }

    /// Sağ üst: S birimi; gönderirken ters renkte TX
    fn draw_s(&mut self, fb: &mut Framebuffer, h: &Hdr) {
        let (x, w) = (col(C_S) - LP, W as i32 - col(C_S) + LP);
        self.top_clear(x, 0, w, 50);
        let (o, t) = (&mut self.top, head());
        let r = col(LCOLS) - LP;
        if h.tx.is_some() {
            fill(o, r - dot_w("TX", LP) - 6, ROW1 - 4, dot_w("TX", LP) + 11, 44, tint(t.ink, |a| a.bad));
            dot_r(o, r, ROW1, "TX", LP, t.bg);
        } else if let Some(d) = h.smeter {
            let s = s_units(d as f32);
            // S9'un üstünde yalnızca fazlası ("+20"): filtre ile arada boşluk kalsın
            dot_r(o, r, ROW1, s.strip_prefix("S9").filter(|v| !v.is_empty()).unwrap_or(&s), LP, s_color(d, t.ink));
        }
        self.top_show(fb, x, 0, w, 50);
    }

    /// İkinci satırın solu: S-metre; gönderirken güç ve SWR; sorun varsa yazı
    fn draw_meter(&mut self, fb: &mut Framebuffer, h: &Hdr) {
        let (y0, w) = (50, col(C_CLK) - LP);
        self.top_clear(0, y0, w, TOP_H as i32 - y0);
        let (o, t) = (&mut self.top, head());
        // Gönderirken güç ve SWR her yazıdan önce gelir
        if let Some((a, b)) = h.msg.as_ref().filter(|_| h.tx.is_none()) {
            fill(o, 0, y0, w, TOP_H as i32 - y0, t.bg);
            dot(o, col(0), if b.is_empty() { 62 } else { 53 }, a, 3, tint(t.ink, |a| a.warn));
            dot(o, col(0), 79, b, 2, t.mu);
            self.top_show(fb, 0, y0, w, TOP_H as i32 - y0);
            return;
        }
        if let Some((pwr, swr)) = h.tx {
            let p = pwr.map_or("-".into(), |p| format!("{}.{}W", p / 10, p % 10));
            let x = dot(o, col(0), ROW2, &format!("{p:<5} "), LP, tint(t.ink, |a| a.freq));
            let s = match swr {
                Some(s) => format!("SWR {}.{:02}{}", s / 100, s % 100, if s > 200 { "!" } else { "" }),
                None => "SWR -".into(),
            };
            // SWR 3'ün üstünde ters renkte uyarır
            if swr.is_some_and(|s| s > 300) {
                fill(o, x - 6, ROW2 - 4, dot_w(&s, LP) + 11, 44, tint(t.ink, |a| a.bad));
                dot(o, x, ROW2, &s, LP, t.bg);
            } else if swr.is_some_and(|s| s > 200) {
                dot(o, x, ROW2, &s, LP, tint(t.ink, |a| a.warn));
            } else {
                dot(o, x, ROW2, &s, LP, tint(t.ink, |a| a.ok));
            }
        } else {
            // S1 (-121 dBm) … S9 (-73) … S9+40 (-33); altta cetvel
            fill(o, 0, ROW2 + 4 * LP, col(C_LINK) - LP, 27, t.bg);
            let lit = h.smeter.map_or(0, |d| ((d + 121) * SEG_N + 44).div_euclid(88).clamp(0, SEG_N));
            let sx = |i: i32| col(i / 5) + i % 5 * LP;
            for i in 0..lit {
                let c = s_color(i * 88 / SEG_N - 121, t.ink);
                if gfx::dark(t.ink) {
                    fill(o, sx(i), ROW2, LP - 1, 4 * LP - 1, c);
                } else {
                    for j in 0..4 {
                        fill(o, sx(i), ROW2 + j * LP, LP - 1, LP - 1, c);
                    }
                }
            }
            for (db, l) in [(0, "1"), (12, "3"), (24, "5"), (36, "7"), (48, "9"), (68, "+20"), (88, "+40")] {
                let x = sx((db * SEG_N / 88).min(SEG_N - 1));
                fill(o, x, ROW2 + 4 * LP, 2, 3, t.ink);
                let half = dot_w(l, 2) / 2;
                dot_c(o, (x + 1).clamp(LX + half, col(C_LINK) - LP - half - 6), ROW2 + 5 * LP, l, 2, if db > 48 { s_color(db - 121, t.ink) } else { t.ink });
            }
        }
        // Bağlantılar: koyu var, soluk hazırlanıyor, silik yok
        fill(o, col(C_LINK) - 1, y0, 2 * 6 * LP, TOP_H as i32 - y0, t.bg);
        let n = if crate::shared::ONLINE { 3 } else { 1 };
        for (i, (x, y, l)) in [(0, 54, "IQ"), (4, 76, "WiFi"), (30, 54, "DX")].into_iter().enumerate().take(n) {
            dot(o, col(C_LINK) + x, y, l, 2, [t.ln, tint(t.mu, |a| a.warn), tint(t.ink, |a| a.ok)][h.links[i].min(2) as usize]);
        }
        self.top_show(fb, 0, y0, w, TOP_H as i32 - y0);
    }

    fn draw_clock(&mut self, fb: &mut Framebuffer, h: &Hdr) {
        let (x, y0) = (col(C_CLK) - LP, 50);
        let w = W as i32 - x;
        self.top_clear(x, y0, w, TOP_H as i32 - y0);
        // Saat bilinmiyorsa: dokununca istasyon penceresinden kurulur
        let s = if h.utc.is_empty() { "set time" } else { &h.utc };
        dot(&mut self.top, col(C_CLK), ROW2, s, LP, head().ink);
        self.top_show(fb, x, y0, w, TOP_H as i32 - y0);
    }

    /// Tuş çubuğu; `active` içindeki tuşlar açık gösterilir.
    pub fn draw_keys(&mut self, fb: &mut Framebuffer, active: &[Key]) {
        self.active = active.to_vec();
        self.bar_taken = false;
        let zoom = format!("x{}", self.view.zoom);
        let band = match self.last.dial.map(crate::bands::band_of) {
            Some(Some(i)) => format!("{}m", crate::bands::BANDS[i].name),
            Some(None) => "other".into(),
            None => "-".into(),
        };
        let on = |k: Key| active.contains(&k);
        let keys: [(&str, &str, bool); 6] = core::array::from_fn(|i| {
            let (k, label) = KEYS[i];
            let val = match k {
                Key::Band => band.as_str(),
                Key::Mode if self.last.mode.is_empty() || self.last.mode == "?" => "-",
                Key::Mode => self.last.mode.as_str(),
                Key::Ft8 => self.ft8_key,
                Key::Cw => if on(k) { "on" } else { "off" },
                Key::Zoom => zoom.as_str(),
                Key::Menu => "",
            };
            (label, val, on(k) || (k == Key::Zoom && self.view.zoom > 1))
        });
        draw_bar(fb, &keys);
    }

    /// Tuş çubuğunu DISPLAY penceresi kullanacak; `draw_keys` geri alır.
    pub fn take_bar(&mut self) {
        self.bar_taken = true;
    }

    /// Şelale alanındaki paneli seçer: CW metni şelalenin altında küçük bir
    /// şerittir; FT8 listesi şelalenin yerini tamamen alır.
    pub fn set_panel(&mut self, fb: &mut Framebuffer, p: Panel) {
        let h = match p {
            Panel::None => WF_H,
            Panel::Cw => WF_H - PANEL_H,
            Panel::Ft8 => 0,
        };
        if h != self.wf_h {
            self.wf_h = h;
            fill(fb, 0, WF_Y as i32, W as i32, WF_H as i32, th().bg);
            fill(fb, 0, WF_Y as i32, W as i32, h as i32, self.palette[0]);
            self.wf_dial = None;
        }
    }

    /// FT8 listesi: başlık satırı ve en yeni mesajlar (en yeni üstte)
    pub fn draw_ft8_panel(&mut self, out: &mut Framebuffer, msgs: &[crate::ft8::Msg], st: &crate::ft8::Status, mycall: &str) {
        // Ekran dışı katmanda hazırlanır, tek seferde kopyalanır (titreme olmasın)
        let (fb, t) = (&mut self.ft8_layer, th());
        fb.buf.fill(t.bg);
        let info = if !st.time_ok {
            "clock not set - tap the time at the top".to_string()
        } else if st.last_slot.is_empty() {
            "listening, first decode after the next 15 s slot".to_string()
        } else {
            format!(
                "slot {}:{}:{}   {} decodes   {:.1} s",
                st.last_slot.get(0..2).unwrap_or(""),
                st.last_slot.get(2..4).unwrap_or(""),
                st.last_slot.get(4..6).unwrap_or(""),
                st.count,
                st.decode_ms as f32 / 1000.0
            )
        };
        // Başlık şeridi: sütun adları ve son dilim
        fill(fb, 0, 2, W as i32, 20, t.key);
        for (x, l) in [(12, "UTC"), (108, "dB"), (156, "DT"), (230, "Hz"), (270, "Message")] {
            dot(fb, x, 5, l, 2, t.mu);
        }
        dot_r(fb, W as i32 - 10, 5, &info, 2, t.mu);
        for (i, m) in msgs.iter().take(7).enumerate() {
            let y = 26 + i as i32 * 19;
            let fresh = m.slot == st.last_slot;
            // Bizi çağıran satır ters renkte
            let mine = !mycall.is_empty() && m.text.contains(mycall);
            if mine {
                fill(fb, 4, y - 2, W as i32 - 8, 18, t.sel);
            }
            let c = if mine {
                t.on_sel
            } else if !fresh {
                t.mu
            } else if m.text.starts_with("CQ ") {
                tint(t.ink, |a| a.ok)
            } else {
                t.ink
            };
            dot(fb, 12, y, &m.slot, 2, c);
            dot_r(fb, 130, y, &format!("{:+}", m.snr), 2, c);
            dot_r(fb, 190, y, &format!("{:.1}", m.dt), 2, c);
            dot_r(fb, 254, y, &format!("{:.0}", m.freq), 2, c);
            dot(fb, 270, y, &m.text, 2, c);
        }
        blit(out, &self.ft8_layer, WF_Y);
    }

    /// CW paneli: durum satırı ve çözülen metnin son kısmı (sağdan akar).
    pub fn draw_cw_panel(&mut self, out: &mut Framebuffer, txt: &str, st: &crate::cw::Stat, dial: Option<u64>) {
        // Ekran dışı katmanda hazırlanır, tek seferde kopyalanır (titreme olmasın)
        let (fb, t) = (&mut self.cw_layer, th());
        fb.buf.fill(t.key);
        fill(fb, 0, 0, W as i32, 1, t.ln);
        // Ton ışığı ve hız
        fill(fb, 12, 6, 10, 10, if st.key { tint(t.ink, |a| a.warn) } else { t.key2 });
        let info = if st.wpm > 0 {
            let rx = dial.map(|d| fmt_lcd((d as i64 + st.tone_hz as i64 - 700).max(0) as u64));
            format!("{} WPM   {} dB   {}", st.wpm, st.snr_db, rx.unwrap_or_default())
        } else {
            "listening...".to_string()
        };
        dot(fb, 32, 5, &info, 2, t.mu);
        // Metin: son kısmı, panel genişliği kadar
        let max = ((W as i32 - 24) / 18) as usize;
        let n = txt.chars().count();
        let tail: String = txt.chars().skip(n.saturating_sub(max)).collect();
        dot_r(fb, W as i32 - 12, 25, &tail, 3, tint(t.ink, |a| a.ok));
        blit(out, &self.cw_layer, WF_Y + WF_H - PANEL_H);
    }

    // ------------------------------------------------------------- ölçek

    /// Bant planı şeridi ve frekans ölçeği (×1: 10 kHz'de bir yazı … ×16: 500 Hz)
    pub fn scale(&self, fb: &mut Framebuffer, dial: Option<u64>) {
        let (y0, t) = (SCALE_Y as i32, th());
        fill(fb, 0, y0, W as i32, SCALE_H as i32, t.bg);
        let Some(dial) = dial else { return };
        let v = self.view;
        let left = v.center(dial) - v.px_to_hz(W as i64 / 2);
        let right = left + v.px_to_hz(W as i64);
        if self.set.plan > 0 {
            use crate::bands::{Seg, PLAN_R1};
            for &(a, b, k) in PLAN_R1.iter() {
                let (a, b) = (a as i64 * 1000, b as i64 * 1000);
                if b <= left || a >= right {
                    continue;
                }
                let x0 = v.hz_to_px((a - left).max(0)) as i32;
                let x1 = v.hz_to_px(b.min(right) - left) as i32;
                // Tek renkli LCD'de bölümler desenle ayrılır:
                // CW noktalı, dijital kesik, fonik dolu, radyo feneri kalın
                let (on, step, h) = match k {
                    Seg::Cw => (2, 5, 3),
                    Seg::Digi => (9, 12, 3),
                    Seg::Beacon => (1, 1, 5),
                    Seg::Phone => (1, 1, 3),
                };
                // Renkli ekranda bölümü renk anlatır, şerit düz çizilir
                let (on, step, c) = match gfx::plan_colors() {
                    Some(p) => (1, 1, p[k as usize]),
                    None => (on, step, t.mu),
                };
                let mut x = x0;
                while x < x1 - 1 {
                    fill(fb, x, y0, on.min(x1 - 1 - x), h, c);
                    x += step;
                }
            }
        }
        let y1 = y0 + PLAN_H as i32;
        let (major, minor): (i64, i64) = match v.zoom {
            1 => (10_000, 1000),
            2 => (5000, 500),
            4 => (2000, 200),
            8 => (1000, 100),
            _ => (500, 100),
        };
        let mut f = (left / minor + 1) * minor;
        while f < right {
            let x = v.hz_to_px(f - left) as i32;
            let is_major = f % major == 0;
            fill(fb, x, y1, 1, if is_major { 5 } else { 3 }, if is_major { t.ink } else { t.mu });
            if is_major {
                let s = if major >= 1000 {
                    format!("{},{:03}", f / 1_000_000, (f / 1000) % 1000)
                } else {
                    format!("{},{:03},{:03}", f / 1_000_000, (f / 1000) % 1000, f % 1000)
                };
                let half = dot_w(&s, 2) / 2;
                if x >= half && x + half < W as i32 {
                    dot_c(fb, x, y1 + 7, &s, 2, t.ink);
                }
            }
            f += minor;
        }
        // Ayar işareti: üçgen
        let dx = v.dial_x();
        for dy in 0..6 {
            fill(fb, dx - 5 + dy, y1 + dy, 12 - 2 * dy, 1, t.dial);
        }
    }

    pub fn view(&self) -> View {
        self.view
    }

    /// Ekranda (x, y) noktasındaki etiketin RF frekansı (dokunarak tam ayar için)
    pub fn label_at(&self, x: i32, y: i32) -> Option<u64> {
        self.label_hits
            .iter()
            .find(|(x0, y0, x1, y1, _)| x >= *x0 - 3 && x < *x1 + 3 && y >= *y0 - 3 && y < *y1 + 3)
            .map(|h| h.4)
    }

    /// FT8 tuşunun yazısı altındaki durum ("off", "list", "WF")
    pub fn set_ft8_key(&mut self, s: &'static str) {
        self.ft8_key = s;
    }

    /// İstasyon etiketlerini değiştirir (üst katman yeniden kurulur).
    pub fn set_labels(&mut self, labels: Vec<Label>) {
        if labels != self.labels {
            self.labels = labels;
            self.over_for = None;
        }
    }

    /// Büyütmeyi değiştirir: eksen, katmanlar ve şelale baştan kurulur.
    pub fn set_zoom(&mut self, fb: &mut Framebuffer, zoom: u32) {
        if zoom == self.view.zoom {
            return;
        }
        self.set_view(fb, View { zoom, ..self.view });
    }

    /// Ayar frekansının LO'ya göre konumunu değiştirir (CW'ye geçince / CW offset).
    pub fn set_if(&mut self, fb: &mut Framebuffer, if_hz: i64) {
        if if_hz == self.view.if_hz {
            return;
        }
        self.set_view(fb, View { if_hz, ..self.view });
    }

    /// Büyütmede ekran ortasının ayar frekansına uzaklığı (FT8/FT4 için +1500 Hz)
    pub fn set_ofs(&mut self, fb: &mut Framebuffer, ofs: i64) {
        if ofs == self.view.ofs {
            return;
        }
        self.set_view(fb, View { ofs, ..self.view });
    }

    fn set_view(&mut self, fb: &mut Framebuffer, v: View) {
        self.view = v;
        self.layers_for = None;
        self.over_for = None;
        self.smooth.fill(-130.0);
        self.reset_peak();
        self.clear_waterfall(fb);
    }

    // --------------------------------------------------- ayarlar ve durum

    /// Tepe çizgisini sıfırlar (band, büyütme ya da ayar değişince)
    pub fn reset_peak(&mut self) {
        self.peak.fill(-200.0);
    }

    /// Başka bir sayfa açılırken: şelale alanına artık çizim yapılmasın
    /// (görünüm değişse bile clear_waterfall o sayfayı bozmasın).
    pub fn suspend(&mut self) {
        self.wf_h = 0;
        self.bar_taken = true;
        self.hdr_all = true;
    }

    /// Panadapter ekranını baştan kurar: açılışta, başka bir sayfadan dönünce ve
    /// renk düzeni değişince (tuşlar ve şelale paneli çağıran tarafta).
    pub fn repaint(&mut self, fb: &mut Framebuffer) {
        let h = head();
        self.blank.buf.fill(h.bg);
        for r in [ROW1, ROW2] {
            for c in 0..LCOLS {
                gfx::cell(&mut self.blank, col(c), r, LP, h.cell);
            }
        }
        self.top.buf.copy_from_slice(&self.blank.buf);
        fb.buf.fill(th().bg);
        blit(fb, &self.top, 0);
        self.hdr_all = true;
        self.layers_for = None;
        self.over_for = None;
        self.force = u32::MAX;
        self.wf_h = usize::MAX;
    }

    /// S-metre kalibrasyonu değişince ızgara etiketleri (dBm) yeniden üretilir.
    pub fn set_cal(&mut self, cal: f32) {
        if cal != self.cal {
            self.cal = cal;
            self.layers_for = None;
        }
    }

    pub fn settings(&self) -> Settings {
        self.set
    }

    /// Ayarları uygular; renk düzeni değiştiyse `true` (ekran baştan çizilmeli).
    pub fn apply_settings(&mut self, s: Settings) -> bool {
        let reskin = s.skin as u8 != gfx::skin();
        gfx::set_skin(s.skin);
        if reskin || s.palette != self.set.palette {
            self.palette = palette(s.palette as usize);
        }
        if s.spec_range != self.set.spec_range {
            self.layers_for = None;
        }
        if s.peak != self.set.peak {
            self.reset_peak();
        }
        self.set = s;
        reskin
    }

    pub fn set_covered(&mut self, c: bool) {
        self.covered = c;
    }

    pub fn set_spectrum_hidden(&mut self, hidden: bool) {
        self.spectrum_hidden = hidden;
        if !hidden {
            self.force = u32::MAX;
        }
    }

    /// Şelaleyi tamamen siler (band değişince eski bandın izleri kalmasın).
    pub fn clear_waterfall(&mut self, fb: &mut Framebuffer) {
        if !self.covered {
            let h = self.wf_h.min(WF_H);
            fb.buf[WF_Y * W..(WF_Y + h) * W].fill(self.palette[0]);
        }
        self.wf_dial = None;
    }

    /// Spektrumu örten pencere kapanınca onun ve ölçeğin alanını temizler.
    pub fn clear_spectrum(&self, fb: &mut Framebuffer) {
        fill(fb, 0, SPEC_Y as i32, W as i32, (WF_Y - SPEC_Y) as i32, th().bg);
    }

    /// Bir pencereyi ekran dışında hazırlayıp [y0, y1) satırlarını tek seferde
    /// ekrana kopyalar (titreme olmasın).
    pub fn popup(&mut self, fb: &mut Framebuffer, (y0, y1): (i32, i32), draw: impl FnOnce(&mut Framebuffer)) {
        draw(&mut self.pop);
        let r = y0 as usize * W..y1 as usize * W;
        fb.buf[r.clone()].copy_from_slice(&self.pop.buf[r]);
    }

    /// Ekranın o anki hâlini pencere katmanına kopyalar (ağdan ekran görüntüsü).
    /// Katman ömür boyu ayrılmıştır; sıradaki pencere çizimine dek değişmez.
    pub fn snapshot(&mut self, fb: &Framebuffer) -> *mut u16 {
        self.pop.buf.copy_from_slice(fb.buf);
        self.pop.buf.as_mut_ptr()
    }

    pub fn set_cursor(&mut self, x: Option<usize>) {
        if x == self.cursor {
            return;
        }
        for c in [self.cursor, x].into_iter().flatten() {
            if c < W {
                self.force |= 1 << (c / TILE);
            }
        }
        self.cursor = x.filter(|&c| c < W);
    }

    /// Geçiş bandını ayar frekansına göre Hz cinsinden ayarlar.
    pub fn set_passband(&mut self, pb: Option<(i64, i64)>) {
        let v = self.view;
        let px = pb.map(|(a, b)| {
            let to_x = |h: i64| (v.dial_x() as i64 + v.hz_to_px(h)).clamp(0, W as i64 - 1) as usize;
            (to_x(a), to_x(b))
        });
        if px != self.pb {
            self.pb = px;
        }
    }

    pub fn take_timing(&mut self) -> (f32, f32, u32) {
        let r = (
            self.t_spec_us as f32 / 1000.0,
            self.t_wf_us as f32 / 1000.0,
            self.wf_lines,
        );
        self.t_spec_us = 0;
        self.t_wf_us = 0;
        self.wf_lines = 0;
        r
    }

    // --------------------------------------------------- spektrum tabloları

    /// Zemin tabloları: sütun sınıfları (geçiş bandı, LO, ayar çizgisi) ve her
    /// sınıf için satır satır zemin/dolgu rengi. Katman yerine tablo: PSRAM'den
    /// okuma olmaz, spektrum çizimi iç RAM'de hazırlanır.
    // Xtensa LLVM 'Cannot select: Constant' hatasından kaçınmak için satır içine alınmaz
    #[inline(never)]
    fn build_layers(&mut self) {
        let (grid, th) = (self.grid(), th());
        for y in 0..SPEC_H {
            let on_grid = grid.iter().any(|g| g.0 == y);
            // Dolgu alta doğru söner
            let (a0, a1) = th.fill_a;
            let fa = (a0 * (SPEC_H - y) as u32 + a1 * y as u32) * 255 / (100 * SPEC_H as u32);
            for c in 0..CLASSES {
                let mut p = match c as u8 {
                    C_PASS => blend(th.bg, th.ink, 33),
                    C_EDGE => blend(th.bg, th.ink, 80),
                    _ => th.bg,
                };
                if on_grid && c as u8 != C_LO {
                    p = blend(p, th.grid, 170);
                }
                self.bg[c][y] = p;
                self.fill[c][y] = blend(p, th.fill, fa);
            }
        }
        let v = self.view;
        for x in 0..W {
            self.class[x] = match self.pb {
                _ if v.in_lo(x) => C_LO,
                Some((a, b)) if x == a || x == b => C_EDGE,
                Some((a, b)) if x > a && x < b => C_PASS,
                _ => C_PLAIN,
            };
        }
        let dx = v.dial_x().clamp(0, W as i32 - 2) as usize;
        self.class[dx] = C_DIAL;
        self.class[dx + 1] = C_DIAL;
    }

    /// Izgara çizgilerinin satırları ve dB değerleri (10 dB'de bir)
    fn grid(&self) -> Vec<(usize, f32)> {
        let mut out = Vec::new();
        let mut g = (self.bottom / 10.0).ceil() * 10.0;
        while g < self.bottom + self.set.spec_range as f32 {
            let y = self.to_y16(g) / 16;
            if (8..SPEC_H as i32 - 8).contains(&y) {
                out.push((y as usize, g));
            }
            g += 10.0;
        }
        out
    }

    /// dB değerinin spektrumdaki satırı, 1/16 piksel
    #[inline]
    fn to_y16(&self, v: f32) -> i32 {
        let t = ((v - self.bottom) / self.set.spec_range as f32).clamp(0.0, 1.0);
        (((SPEC_H - 4) as f32 - t * (SPEC_H - 10) as f32) * 16.0) as i32
    }

    /// Üst katman: dBm etiketleri ve istasyon etiketleri. İzin üstünde kalır.
    // Xtensa LLVM 'Cannot select: Constant' hatasından kaçınmak için satır içine alınmaz
    #[inline(never)]
    fn build_overlay(&mut self, dial: Option<u64>) {
        let grid = self.grid();
        let cal = self.cal;
        let (o, th) = (&mut self.over, th());
        o.buf.fill(0);
        let mut mask = vec![0u32; SPEC_H];
        // (x, y, w, h) alanının geçtiği dilimleri işaretle
        let mut mark = |x: i32, y: i32, w: i32, h: i32| {
            let (t0, t1) = (x.max(0) as usize / TILE, (x + w - 1).clamp(0, W as i32 - 1) as usize / TILE);
            for m in &mut mask[y.max(0) as usize..((y + h).max(0) as usize).min(SPEC_H)] {
                for t in t0..=t1 {
                    *m |= 1 << t;
                }
            }
        };
        for (y, g) in grid.into_iter().step_by(2) {
            let dbm = (g + cal).round() as i32;
            let s = format!("{}{}", if dbm < 0 { "-" } else { "" }, dbm.abs());
            let y = y as i32;
            let w = dot_w(&s, 2) + 6;
            fill(o, 2, y - 8, w, 17, th.bg);
            dot(o, 5, y - 7, &s, 2, th.mu);
            mark(2, y - 8, w, 17);
        }
        // İstasyon etiketleri: frekans sırasıyla, çakışmayacak şekilde 3 satıra
        let mut hits = Vec::new();
        if let Some(d) = dial {
            let v = self.view;
            let dx = v.dial_x();
            let mut placed: Vec<(i32, &Label)> = self
                .labels
                .iter()
                .map(|l| (dx + v.hz_to_px(l.rf as i64 - d as i64) as i32, l))
                .filter(|(x, _)| (56..W as i32 - 10).contains(x))
                .collect();
            placed.sort_by_key(|(x, _)| *x);
            let mut row_end = [i32::MIN / 2; 3];
            for (x, l) in placed {
                // Bizi çağıran yıldızlı ve ters, CQ ters, DX cluster çerçeveli
                let s = if l.color == th.mine { format!("*{}", l.text) } else { l.text.clone() };
                let w = dot_w(&s, 2) + 8;
                let x0 = (x - w / 2).clamp(56, W as i32 - w - 2);
                let Some(r) = (0..3).find(|&r| row_end[r] + 3 < x0) else { continue };
                row_end[r] = x0 + w;
                let y = 3 + r as i32 * 22;
                hits.push((x0, SPEC_Y as i32 + y, x0 + w, SPEC_Y as i32 + y + 18, l.rf));
                let (bg, fg) = if l.color == th.mine || l.color == th.cq {
                    (if gfx::colorful() { l.color } else { th.sel }, th.on_sel)
                } else if l.color == th.dx {
                    (th.bg, if gfx::colorful() { l.color } else { th.mu })
                } else {
                    (th.key2, th.ink)
                };
                fill(o, x0, y, w, 18, bg);
                if l.color == th.dx {
                    gfx::outline(o, x0, y, w, 18, 1, th.ln);
                }
                dot(o, x0 + 4, y + 2, &s, 2, fg);
                // Etiketten sinyale ince çizgi
                fill(o, x, y + 18, 1, 4, th.mu);
                mark(x0, y, w, 22);
            }
        }
        self.label_hits = hits;
        self.over_tiles = mask;
    }

    // ------------------------------------------------------------- kare

    /// LO'nun iki yanındaki gürültü eteğini izler ve kareden çıkarır; böylece
    /// ortada geniş bir boşluk gerekmez. Etek iki yanda birden görülür: 2 bin'den
    /// uzakta iki yanın zayıf olanına bakılır, böylece tek yandaki gerçek bir
    /// sinyal etek sanılmaz. Aynı bin'deki sinyal ve gürültü birlikte iner,
    /// aralarındaki fark değişmez.
    #[inline(never)]
    fn track_lo(&mut self, db: &mut [f32], dial: Option<u64>) {
        let c = N / 2;
        // Bant değişti: eteğin yüksekliği de değişir, çabuk öğren
        if let Some(d) = dial {
            if d.abs_diff(self.lo_dial) > 300_000 {
                self.lo_fast = LO_FAST;
            }
            self.lo_dial = d;
        }
        let k = if self.lo_fast > 0 { 0.15 } else { 0.02 };
        self.lo_fast = self.lo_fast.saturating_sub(1);
        for j in 1..=LO_REF {
            let (l, r) = (db[c - j], db[c + j]);
            let v = if j <= 2 { (l + r) * 0.5 } else { l.min(r) + 2.0 };
            let a = &mut self.lo_avg[j];
            // Adım sınırlı: bant değişirkenki kısa sıçramalar ölçüyü bozmasın
            *a = if a.is_nan() { v } else { *a + (v - *a).clamp(-8.0, 8.0) * k };
        }
        let base = self.lo_base();
        for j in 1..=LO_SKIRT {
            let a = &self.lo_avg;
            let e = if j <= 2 { a[j] } else { (a[j - 1] + a[j] + a[j + 1]) / 3.0 } - base;
            let e = e.clamp(0.0, 30.0);
            db[c - j] -= e;
            db[c + j] -= e;
        }
    }

    fn lo_base(&self) -> f32 {
        let far = &self.lo_avg[LO_SKIRT + 1..=LO_REF];
        far.iter().sum::<f32>() / far.len() as f32
    }

    /// Tanı: LO'dan uzaklığa (bin) göre eteğin yüksekliği (dB)
    pub fn lo_report(&self) -> String {
        let base = self.lo_base();
        let v: Vec<String> = [1, 2, 3, 4, 6, 8, 12, 16, 20, 24]
            .iter()
            .map(|&j| format!("{j}:{:.0}", self.lo_avg[j] - base))
            .collect();
        format!("etek (bin:dB) {}", v.join(" "))
    }

    /// Yeni bir spektrum karesini çizer ve şelaleye bir satır ekler.
    pub fn frame(&mut self, fb: &mut Framebuffer, db: &mut [f32], zoom: u32, dial: Option<u64>) {
        // Büyütme değişirken eski büyütmeyle hesaplanmış kareler atlanır
        if zoom != self.view.zoom {
            return;
        }
        // ×1'de LO'nun gürültü eteğini düzleştir, DC'yi komşu bin'lerle ört
        if zoom == 1 {
            self.track_lo(db, dial);
            let (c, w) = (N / 2, LO_GAP);
            let edge = (db[c - w - 2] + db[c - w - 1] + db[c + w + 1] + db[c + w + 2]) / 4.0;
            for v in &mut db[c - w..=c + w] {
                *v = edge;
            }
        }

        let a = self.set.smooth as f32 / 100.0;
        // Tepe çizgisinin kare başına düşüşü (dB); kalıcıda hiç düşmez
        let decay = match self.set.peak {
            1 => 0.5,
            2 => 0.12,
            _ => 0.0,
        };
        for x in 0..W {
            let b0 = x * N / W;
            let b1 = ((x + 1) * N / W).max(b0 + 1);
            let v = db[b0..b1].iter().cloned().fold(f32::MIN, f32::max);
            self.col[x] = v;
            let s = self.smooth[x] * a + v * (1.0 - a);
            self.smooth[x] = s;
            self.peak[x] = (self.peak[x] - decay).max(s);
            self.wf_acc[x] = self.wf_acc[x].max(v);
        }

        // Gürültü tabanı: sütunların %20'lik dilimi; yavaşça izlenir
        self.floor_tick += 1;
        if self.floor_tick % 4 == 0 {
            self.sorted.copy_from_slice(&self.col);
            let nf = *self.sorted.select_nth_unstable_by(W / 5, |a, b| a.total_cmp(b)).1;
            self.floor += (nf - self.floor) * 0.18;
        }
        // Alt sınır gürültü tabanının ~15 dB altında (iz panelin dibine yapışmasın),
        // 5 dB adımlarla ve histerezisle değişir (ızgara etiketleri oynamasın)
        let target = self.floor - 15.0;
        let want = (target / 5.0).floor() * 5.0;
        if (want - self.bottom).abs() >= 5.0 && (target - self.bottom - 2.5).abs() > 4.0 {
            self.bottom = want;
            self.over_for = None;
        }

        let key = (self.bottom as i32, self.pb, self.set.spec_range);
        if self.layers_for != Some(key) {
            self.build_layers();
            self.layers_for = Some(key);
            self.over_for = None;
        }
        if self.over_for != Some(dial.unwrap_or(0)) {
            self.build_overlay(dial);
            self.over_for = Some(dial.unwrap_or(0));
            self.force = u32::MAX;
        }

        if !self.spectrum_hidden {
            let t0 = std::time::Instant::now();
            self.trace_segments();
            self.draw_spectrum(fb);
            self.t_spec_us += t0.elapsed().as_micros() as u64;
        }

        // Şelale satırı her wf_every karede bir; aradaki karelerin en büyüğü
        self.wf_count += 1;
        if self.wf_count >= self.set.wf_every as u32 && self.wf_h > 1 && !self.covered {
            let t1 = std::time::Instant::now();
            let acc = core::mem::take(&mut self.wf_acc);
            self.waterfall_line(fb, &acc, dial);
            self.wf_acc = acc;
            self.wf_acc.fill(f32::MIN);
            self.wf_count = 0;
            self.t_wf_us += t1.elapsed().as_micros() as u64;
            self.wf_lines += 1;
        }
    }

    /// Her sütunda izin ve tepe çizgisinin kapladığı satırları hesaplar
    #[inline(never)]
    fn trace_segments(&mut self) {
        core::mem::swap(&mut self.seg, &mut self.old);
        for x in 0..W {
            let (l, r) = (self.smooth[x.saturating_sub(1)], self.smooth[(x + 1).min(W - 1)]);
            self.ty[x] = self.to_y16((l + 2.0 * self.smooth[x] + r) * 0.25);
        }
        let show_peak = self.set.peak > 0;
        let mut py = (self.to_y16(self.peak[0]) / 16) as i16;
        for x in 0..W {
            if self.view.in_lo(x) {
                self.seg[x] = NO_SEG;
                py = (self.to_y16(self.peak[(x + 1).min(W - 1)]) / 16) as i16;
                continue;
            }
            // Komşularla orta noktalara kadar; kalınlık ~1,3 piksel
            let y = self.ty[x];
            let yl = (self.ty[x.saturating_sub(1)] + y) / 2;
            let yr = (y + self.ty[(x + 1).min(W - 1)]) / 2;
            let mut s = Seg {
                a: (y.min(yl).min(yr) - 10).max(0) as i16,
                b: (y.max(yl).max(yr) + 10) as i16,
                ..NO_SEG
            };
            if show_peak {
                let p = (self.to_y16(self.peak[x]) / 16) as i16;
                (s.pa, s.pb) = (p.min(py), p.max(py));
                py = p;
            }
            self.seg[x] = s;
        }
    }

    /// Spektrumu 32 piksellik dilimler hâlinde çizer: her dilimde yalnız önceki
    /// kareye göre değişebilecek satırlar, iç RAM'deki küçük bir satırda
    /// hazırlanıp ekrana kopyalanır (her piksel bir kez yazılır).
    // Xtensa LLVM 'Cannot select: Constant' hatasından kaçınmak için satır içine alınmaz
    #[inline(never)]
    fn draw_spectrum(&mut self, fb: &mut Framebuffer) {
        let force = core::mem::take(&mut self.force);
        let (peak_c, trace, dial, cursor) = (th().peak, th().trace, th().dial, th().ink);
        for t in 0..TILES {
            let x0 = t * TILE;
            let seg: &[Seg; TILE] = self.seg[x0..x0 + TILE].try_into().unwrap();
            let old: &[Seg; TILE] = self.old[x0..x0 + TILE].try_into().unwrap();
            let class: &[u8; TILE] = self.class[x0..x0 + TILE].try_into().unwrap();
            let (lo, hi) = if force & (1 << t) != 0 {
                (0, SPEC_H - 1)
            } else {
                let (mut lo, mut hi) = (i16::MAX, 0i16);
                for (s, o) in seg.iter().zip(old) {
                    if s != o {
                        lo = lo.min(s.a >> 4).min(o.a >> 4).min(s.pa).min(o.pa);
                        hi = hi.max(s.b >> 4).max(o.b >> 4).max(s.pb).max(o.pb);
                    }
                }
                (lo.max(0) as usize, (hi as usize).min(SPEC_H - 1))
            };
            let cur = self.cursor.filter(|c| c / TILE == t).map(|c| c % TILE);
            for y in lo..=hi {
                let mut line = [0u16; TILE];
                let y0 = (y * 16) as i16;
                let bg: [u16; CLASSES] = core::array::from_fn(|c| self.bg[c][y]);
                let fill: [u16; CLASSES] = core::array::from_fn(|c| self.fill[c][y]);
                for i in 0..TILE {
                    let c = class[i];
                    if c == C_DIAL {
                        line[i] = dial;
                        continue;
                    }
                    let c = (c & 3) as usize;
                    let s = seg[i];
                    line[i] = if y0 + 16 <= s.a {
                        if (y as i16) >= s.pa && (y as i16) <= s.pb { peak_c } else { bg[c] }
                    } else if y0 >= s.b {
                        fill[c]
                    } else {
                        let cov = (y0 + 16).min(s.b) - y0.max(s.a);
                        let base = if y0 + 16 > s.b { fill[c] } else { bg[c] };
                        if cov >= 16 { trace } else { blend(base, trace, cov as u32 * 16) }
                    };
                }
                if self.over_tiles[y] & (1 << t) != 0 {
                    let i = y * W + x0;
                    for (p, &o) in line.iter_mut().zip(&self.over.buf[i..i + TILE]) {
                        if o != 0 {
                            *p = o;
                        }
                    }
                }
                if let Some(c) = cur {
                    line[c] = cursor;
                }
                let i = (SPEC_Y + y) * W + x0;
                fb.buf[i..i + TILE].copy_from_slice(&line);
            }
        }
    }

    // Xtensa LLVM 'Cannot select: Constant' hatasından kaçınmak için satır içine alınmaz
    #[inline(never)]
    fn waterfall_line(&mut self, fb: &mut Framebuffer, col: &[f32], dial: Option<u64>) {
        // Frekans değiştiyse eski satırları yatayda kaydır ki sinyaller hizalı kalsın
        // Kayma tam piksel kadar yapılır; artan Hz'ler sonraki kaymaya kalır.
        // wf_dial, kesirli Hz/piksel (×8'de 7.5, ×16'da 3.75) için Hz × 4 birimindedir.
        let z = self.view.zoom as i64;
        match (dial, self.wf_dial) {
            (Some(d), Some(old4)) => {
                let d4 = d as i64 * 4;
                // piksel = Δ(Hz) · zoom / 60 = Δ(Hz×4) · zoom / 240
                let shift = (old4 - d4) * z / 240;
                if shift != 0 {
                    shift_rows(fb, shift, self.wf_h, self.palette[0]);
                    self.wf_dial = Some(old4 - shift * 240 / z);
                }
            }
            (Some(d), None) => self.wf_dial = Some(d as i64 * 4),
            (None, _) => {}
        }
        let start = WF_Y * W;
        let end = (WF_Y + self.wf_h - 1) * W;
        fb.buf.copy_within(start..end, start + W);
        let lo = self.floor - 3.0 - self.set.wf_bright as f32;
        let span = self.set.wf_span as f32;
        for x in 0..W {
            fb.buf[start + x] = if self.view.in_lo(x) {
                self.palette[0]
            } else {
                let t = ((col[x] - lo) / span).clamp(0.0, 1.0);
                self.palette[(t * 255.0) as usize]
            };
        }
        // Ayar frekansı ince bir çizgi olarak şelalede de izlenir
        let dx = self.view.dial_x();
        if (0..W as i32).contains(&dx) {
            let p = &mut fb.buf[start + dx as usize];
            *p = blend(*p, th().dial, 120);
        }
    }
}

/// Bir katmanı ekranın `y` satırından başlayarak kopyalar.
fn blit(fb: &mut Framebuffer, layer: &Framebuffer, y: usize) {
    let n = layer.h.min(fb.h.saturating_sub(y)) * W;
    fb.buf[y * W..y * W + n].copy_from_slice(&layer.buf[..n]);
}

/// Şelaleyi yatayda `shift` piksel kaydırır (+ sağa), açılan yeri boş renge boyar.
fn shift_rows(fb: &mut Framebuffer, shift: i64, h: usize, empty: u16) {
    let s = shift.unsigned_abs() as usize;
    for y in WF_Y..WF_Y + h {
        let row = &mut fb.buf[y * W..(y + 1) * W];
        if s >= W {
            row.fill(empty);
        } else if shift > 0 {
            row.copy_within(0..W - s, s);
            row[..s].fill(empty);
        } else {
            row.copy_within(s..W, 0);
            row[W - s..].fill(empty);
        }
    }
}
