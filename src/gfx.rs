//! Tema renkleri ve çizim yardımcıları.
//!
//! Özel sürümün görünümü QMX'in iki satırlık nokta matris LCD'sinden gelir: bütün
//! yazılar 5 × 7 noktalık harflerle çizilir. Dört renk düzeni vardır (DISPLAY →
//! Colors): QMX (üst iki satır ışıklı, gerisi siyah), Full LCD (her yer sarı yeşil),
//! Night (siyah zemin, ışıklı noktalar) ve Color (aynı yazılar, tam renkli).

use crate::lcd::{Framebuffer, W};
use core::sync::atomic::{AtomicU8, Ordering};

/// 0xRRGGBB → RGB565
pub const fn rgb(hex: u32) -> u16 {
    let r = (hex >> 16) & 0xFF;
    let g = (hex >> 8) & 0xFF;
    let b = hex & 0xFF;
    (((r >> 3) << 11) | ((g >> 2) << 5) | (b >> 3)) as u16
}

/// Bir LCD yüzeyinin renkleri
pub struct Theme {
    /// Zemin ve boş karakter hücrelerinin noktaları
    pub bg: u16,
    pub cell: u16,
    /// Yazı, ikincil yazı, ince çizgi, ızgara
    pub ink: u16,
    pub mu: u16,
    pub ln: u16,
    pub grid: u16,
    /// Düğme zemini; içindeki −/+ alanı
    pub key: u16,
    pub key2: u16,
    /// Seçili (ters renkli) alan ve üstündeki yazı
    pub sel: u16,
    pub on_sel: u16,
    /// Spektrum: iz, tepe çizgisi, ayar çizgisi, dolgu (üst renk, üst ve alt örtme %)
    pub trace: u16,
    pub peak: u16,
    pub dial: u16,
    pub fill: u16,
    pub fill_a: (u32, u32),
    /// Etiket türleri: bizi çağıran, CQ, diğer, DX cluster. Yalnız ayırt etmek
    /// için farklıdırlar; biçimleri `Ui::build_overlay` verir.
    pub mine: u16,
    pub cq: u16,
    pub other: u16,
    pub dx: u16,
    /// "LCD" şelale paleti: zayıftan güçlüye
    pub ramp: [u32; 5],
}

/// Işıklı LCD: sarı yeşil zeminde koyu noktalar
static LIT: Theme = Theme {
    bg: rgb(0xb4d81c),
    cell: rgb(0xaed31b),
    ink: rgb(0x0c1301),
    mu: rgb(0x303e08),
    ln: rgb(0x738c12),
    grid: rgb(0xa1c216),
    key: rgb(0xa3c517),
    key2: rgb(0x8fb012),
    sel: rgb(0x0c1301),
    on_sel: rgb(0xc3ea20),
    trace: rgb(0x0c1301),
    peak: rgb(0x6d8413),
    dial: rgb(0x0c1301),
    fill: rgb(0x0c1301),
    fill_a: (78, 45),
    mine: rgb(0x080c08),
    cq: rgb(0x101804),
    other: rgb(0x0c1301),
    dx: rgb(0x303e08),
    ramp: [0xb4d81c, 0x94b418, 0x5c7410, 0x2c3c08, 0x0e1602],
};

/// Ters LCD: siyah zeminde ışıklı noktalar
static DARK: Theme = Theme {
    bg: rgb(0x070a03),
    cell: rgb(0x0f1506),
    ink: rgb(0xc3ea20),
    mu: rgb(0x88a42e),
    ln: rgb(0x36461a),
    grid: rgb(0x1a230a),
    key: rgb(0x151d08),
    key2: rgb(0x26330e),
    sel: rgb(0xc3ea20),
    on_sel: rgb(0x0a0f02),
    trace: rgb(0xc3ea20),
    peak: rgb(0x5d7218),
    dial: rgb(0xffffff),
    fill: rgb(0xb0d41c),
    fill_a: (62, 12),
    mine: rgb(0xffffff),
    cq: rgb(0xdcff50),
    other: rgb(0xc3ea20),
    dx: rgb(0x88a42e),
    ramp: [0x070a03, 0x26360c, 0x749214, 0xcdf028, 0xfcffe1],
};

/// Renkli ekran: lacivert zemin
static COLOR: Theme = Theme {
    bg: rgb(0x080c15),
    cell: rgb(0x101722),
    ink: rgb(0xeaf2ff),
    mu: rgb(0x90a4c0),
    ln: rgb(0x33445e),
    grid: rgb(0x1b2638),
    key: rgb(0x141d2c),
    key2: rgb(0x22304a),
    sel: rgb(0x3cc4ff),
    on_sel: rgb(0x02101a),
    trace: rgb(0x78dcff),
    peak: rgb(0x587090),
    dial: rgb(0xff5a4d),
    fill: rgb(0x2080e8),
    fill_a: (75, 18),
    mine: rgb(0xff7a6a),
    cq: rgb(0x5ce08c),
    other: rgb(0xeaf2ff),
    dx: rgb(0xc79aff),
    ramp: [0x050814, 0x143080, 0x18bcc8, 0xf6e04c, 0xff4a2c],
};

/// Renkli ekranda anlam taşıyan renkler; tek renkli düzenlerde kullanılmaz (`tint`)
pub struct Accent {
    pub freq: u16,
    pub mode: u16,
    pub filter: u16,
    pub value: u16,
    /// İyi, dikkat, kötü
    pub ok: u16,
    pub warn: u16,
    pub bad: u16,
    pub needle: u16,
    /// Bant planı: CW, dijital, radyo feneri, fonik
    pub plan: [u16; 4],
}

static ACCENT: Accent = Accent {
    freq: rgb(0xffc857),
    mode: rgb(0x5cd0ff),
    filter: rgb(0x9be58a),
    value: rgb(0x5cc0f5),
    ok: rgb(0x4fdc80),
    warn: rgb(0xffb83d),
    bad: rgb(0xff5548),
    needle: rgb(0xff6a45),
    plan: [rgb(0xffb83d), rgb(0x4f9dff), rgb(0xff5548), rgb(0x4fdc80)],
};

/// Renk düzenleri (DISPLAY → Colors)
pub const SKINS: [&str; 4] = ["QMX", "Full LCD", "Night", "Color"];
static SKIN: AtomicU8 = AtomicU8::new(0);

pub fn set_skin(i: i32) {
    SKIN.store(i.clamp(0, SKINS.len() as i32 - 1) as u8, Ordering::Relaxed);
}

pub fn skin() -> u8 {
    SKIN.load(Ordering::Relaxed)
}

/// Gövdenin (spektrum, şelale, tuşlar, menüler) renkleri
#[inline]
pub fn th() -> &'static Theme {
    match skin() {
        1 => &LIT,
        3 => &COLOR,
        _ => &DARK,
    }
}

/// Üstteki iki satırlık LCD'nin ve kadranların renkleri
#[inline]
pub fn head() -> &'static Theme {
    match skin() {
        2 => &DARK,
        3 => &COLOR,
        _ => &LIT,
    }
}

/// Renkli ekran seçili mi
#[inline]
pub fn colorful() -> bool {
    skin() == 3
}

/// Renkli ekranda `f`nin seçtiği renk, tek renkli düzenlerde `mono`
#[inline]
pub fn tint(mono: u16, f: fn(&Accent) -> u16) -> u16 {
    if colorful() { f(&ACCENT) } else { mono }
}

/// Bant planı bölümlerinin renkleri (yalnız renkli ekranda)
pub fn plan_colors() -> Option<&'static [u16; 4]> {
    colorful().then_some(&ACCENT.plan)
}

/// Düzenin şelale renkleri, v: 0 (zayıf) … 1 (güçlü)
pub fn ramp(v: f32) -> u16 {
    let r = &th().ramp;
    let v = v.clamp(0.0, 1.0) * 4.0;
    let k = (v as usize).min(3);
    rgb(mix(r[k], r[k + 1], v - k as f32))
}

/// İki RGB565 rengi karıştırır: a = 0 → bg, 255 → fg
#[inline]
pub fn blend(bg: u16, fg: u16, a: u32) -> u16 {
    if a == 0 {
        return bg;
    }
    if a >= 255 {
        return fg;
    }
    let (br, bgc, bb) = ((bg >> 11) as u32, ((bg >> 5) & 0x3F) as u32, (bg & 0x1F) as u32);
    let (fr, fg_, fb) = ((fg >> 11) as u32, ((fg >> 5) & 0x3F) as u32, (fg & 0x1F) as u32);
    let r = (br * (255 - a) + fr * a) / 255;
    let g = (bgc * (255 - a) + fg_ * a) / 255;
    let b = (bb * (255 - a) + fb * a) / 255;
    ((r << 11) | (g << 5) | b) as u16
}

// ------------------------------------------------------- nokta matris yazı

/// 5 × 7 harfler, boşluktan z'ye: harf başına 5 sütun, en alt bit üst satır.
/// 8. satır imleç içindir.
#[rustfmt::skip]
static FONT: [[u8; 5]; 91] = [
    [0x00, 0x00, 0x00, 0x00, 0x00], // boşluk
    [0x00, 0x00, 0x5F, 0x00, 0x00], // !
    [0x00, 0x07, 0x00, 0x07, 0x00], // "
    [0x14, 0x7F, 0x14, 0x7F, 0x14], // #
    [0x24, 0x2A, 0x7F, 0x2A, 0x12], // $
    [0x23, 0x13, 0x08, 0x64, 0x62], // %
    [0x36, 0x49, 0x55, 0x22, 0x50], // &
    [0x00, 0x05, 0x03, 0x00, 0x00], // '
    [0x00, 0x1C, 0x22, 0x41, 0x00], // (
    [0x00, 0x41, 0x22, 0x1C, 0x00], // )
    [0x14, 0x08, 0x3E, 0x08, 0x14], // *
    [0x08, 0x08, 0x3E, 0x08, 0x08], // +
    [0x00, 0x50, 0x30, 0x00, 0x00], // ,
    [0x08, 0x08, 0x08, 0x08, 0x08], // -
    [0x00, 0x60, 0x60, 0x00, 0x00], // .
    [0x20, 0x10, 0x08, 0x04, 0x02], // /
    [0x3E, 0x51, 0x49, 0x45, 0x3E], // 0
    [0x00, 0x42, 0x7F, 0x40, 0x00], // 1
    [0x42, 0x61, 0x51, 0x49, 0x46], // 2
    [0x21, 0x41, 0x45, 0x4B, 0x31], // 3
    [0x18, 0x14, 0x12, 0x7F, 0x10], // 4
    [0x27, 0x45, 0x45, 0x45, 0x39], // 5
    [0x3C, 0x4A, 0x49, 0x49, 0x30], // 6
    [0x01, 0x71, 0x09, 0x05, 0x03], // 7
    [0x36, 0x49, 0x49, 0x49, 0x36], // 8
    [0x06, 0x49, 0x49, 0x29, 0x1E], // 9
    [0x00, 0x36, 0x36, 0x00, 0x00], // :
    [0x00, 0x56, 0x36, 0x00, 0x00], // ;
    [0x08, 0x14, 0x22, 0x41, 0x00], // <
    [0x14, 0x14, 0x14, 0x14, 0x14], // =
    [0x00, 0x41, 0x22, 0x14, 0x08], // >
    [0x02, 0x01, 0x51, 0x09, 0x06], // ?
    [0x32, 0x49, 0x79, 0x41, 0x3E], // @
    [0x7E, 0x11, 0x11, 0x11, 0x7E], // A
    [0x7F, 0x49, 0x49, 0x49, 0x36], // B
    [0x3E, 0x41, 0x41, 0x41, 0x22], // C
    [0x7F, 0x41, 0x41, 0x22, 0x1C], // D
    [0x7F, 0x49, 0x49, 0x49, 0x41], // E
    [0x7F, 0x09, 0x09, 0x09, 0x01], // F
    [0x3E, 0x41, 0x49, 0x49, 0x7A], // G
    [0x7F, 0x08, 0x08, 0x08, 0x7F], // H
    [0x00, 0x41, 0x7F, 0x41, 0x00], // I
    [0x20, 0x40, 0x41, 0x3F, 0x01], // J
    [0x7F, 0x08, 0x14, 0x22, 0x41], // K
    [0x7F, 0x40, 0x40, 0x40, 0x40], // L
    [0x7F, 0x02, 0x0C, 0x02, 0x7F], // M
    [0x7F, 0x04, 0x08, 0x10, 0x7F], // N
    [0x3E, 0x41, 0x41, 0x41, 0x3E], // O
    [0x7F, 0x09, 0x09, 0x09, 0x06], // P
    [0x3E, 0x41, 0x51, 0x21, 0x5E], // Q
    [0x7F, 0x09, 0x19, 0x29, 0x46], // R
    [0x46, 0x49, 0x49, 0x49, 0x31], // S
    [0x01, 0x01, 0x7F, 0x01, 0x01], // T
    [0x3F, 0x40, 0x40, 0x40, 0x3F], // U
    [0x1F, 0x20, 0x40, 0x20, 0x1F], // V
    [0x3F, 0x40, 0x38, 0x40, 0x3F], // W
    [0x63, 0x14, 0x08, 0x14, 0x63], // X
    [0x07, 0x08, 0x70, 0x08, 0x07], // Y
    [0x61, 0x51, 0x49, 0x45, 0x43], // Z
    [0x00, 0x7F, 0x41, 0x41, 0x00], // [
    [0x02, 0x04, 0x08, 0x10, 0x20], // ters bölü
    [0x00, 0x41, 0x41, 0x7F, 0x00], // ]
    [0x04, 0x02, 0x01, 0x02, 0x04], // ^
    [0x40, 0x40, 0x40, 0x40, 0x40], // _
    [0x00, 0x01, 0x02, 0x04, 0x00], // `
    [0x20, 0x54, 0x54, 0x54, 0x78], // a
    [0x7F, 0x48, 0x44, 0x44, 0x38], // b
    [0x38, 0x44, 0x44, 0x44, 0x20], // c
    [0x38, 0x44, 0x44, 0x48, 0x7F], // d
    [0x38, 0x54, 0x54, 0x54, 0x18], // e
    [0x08, 0x7E, 0x09, 0x01, 0x02], // f
    [0x0C, 0x52, 0x52, 0x52, 0x3E], // g
    [0x7F, 0x08, 0x04, 0x04, 0x78], // h
    [0x00, 0x44, 0x7D, 0x40, 0x00], // i
    [0x20, 0x40, 0x44, 0x3D, 0x00], // j
    [0x7F, 0x10, 0x28, 0x44, 0x00], // k
    [0x00, 0x41, 0x7F, 0x40, 0x00], // l
    [0x7C, 0x04, 0x18, 0x04, 0x78], // m
    [0x7C, 0x08, 0x04, 0x04, 0x78], // n
    [0x38, 0x44, 0x44, 0x44, 0x38], // o
    [0x7C, 0x14, 0x14, 0x14, 0x08], // p
    [0x08, 0x14, 0x14, 0x18, 0x7C], // q
    [0x7C, 0x08, 0x04, 0x04, 0x08], // r
    [0x48, 0x54, 0x54, 0x54, 0x20], // s
    [0x04, 0x3F, 0x44, 0x40, 0x20], // t
    [0x3C, 0x40, 0x40, 0x20, 0x7C], // u
    [0x1C, 0x20, 0x40, 0x20, 0x1C], // v
    [0x3C, 0x40, 0x30, 0x40, 0x3C], // w
    [0x44, 0x28, 0x10, 0x28, 0x44], // x
    [0x0C, 0x50, 0x50, 0x50, 0x3C], // y
    [0x44, 0x64, 0x54, 0x4C, 0x44], // z
];

fn glyph(c: char) -> [u8; 5] {
    match c {
        ' '..='z' => FONT[c as usize - 32],
        '−' | '–' | '—' => FONT['-' as usize - 32],
        '·' => [0x00, 0x00, 0x08, 0x00, 0x00],
        'ö' => [0x38, 0x45, 0x44, 0x45, 0x38],
        'ü' => [0x3C, 0x41, 0x40, 0x21, 0x7C],
        _ => FONT['?' as usize - 32],
    }
}

/// Yazının genişliği (piksel); `p` nokta adımı, karakter adımı 6 × p
pub fn dot_w(s: &str, p: i32) -> i32 {
    (s.chars().count() as i32 * 6 - 1).max(0) * p
}

/// Yazıyı sol üst köşesi (x, y) olacak şekilde çizer; sonraki karakterin x'ini
/// döndürür. p ≥ 4'te noktaların arasında LCD'deki gibi bir piksel boşluk kalır,
/// küçük yazılar okunaklı olsun diye doludur.
///
/// Işıklı zeminde koyu yazı kalın çizilir: gerçek panelde arkadaki ışık noktaların
/// arasından sızıp yazıyı soluklaştırıyor. Büyük yazıda aralar koyulaştırılır,
/// küçük yazıda noktalar bir piksel genişler.
pub fn dot(fb: &mut Framebuffer, mut x: i32, y: i32, s: &str, p: i32, c: u16) -> i32 {
    let d = if p > 3 { p - 1 } else { p };
    let bold = dark(c);
    for ch in s.chars() {
        for (i, col) in glyph(ch).into_iter().enumerate() {
            for j in 0..7 {
                if col >> j & 1 != 0 {
                    let (px, py) = (x + i as i32 * p, y + j * p);
                    if bold && p > 3 {
                        shade(fb, px, py, p, p, c, GAP);
                    }
                    fill(fb, px, py, if bold && p <= 3 { d + 1 } else { d }, d, c);
                }
            }
        }
        x += 6 * p;
    }
    x
}

/// Ortalanmış yazı (cx = orta)
pub fn dot_c(fb: &mut Framebuffer, cx: i32, y: i32, s: &str, p: i32, c: u16) {
    dot(fb, cx - dot_w(s, p) / 2, y, s, p, c);
}

/// Sağa dayalı yazı (x = sağ kenar)
pub fn dot_r(fb: &mut Framebuffer, x: i32, y: i32, s: &str, p: i32, c: u16) {
    dot(fb, x - dot_w(s, p), y, s, p, c);
}

/// Işıklı zeminde koyu yazının nokta aralarına ne kadar mürekkep konur (0..255)
const GAP: u32 = 175;

/// Koyu renk mi (ışıklı zemindeki yazı)
pub fn dark(c: u16) -> bool {
    (c >> 5) & 0x3F < 24
}

/// Yumuşak kenarlı halka: yarıçapı r0..r1 arası (r0 = 0: dolu daire)
pub fn ring(fb: &mut Framebuffer, cx: i32, cy: i32, r0: f32, r1: f32, c: u16) {
    let r = r1 as i32 + 1;
    for y in (cy - r).max(0)..(cy + r + 1).min(fb.h as i32) {
        for x in (cx - r).max(0)..(cx + r + 1).min(W as i32) {
            let d = (((x - cx).pow(2) + (y - cy).pow(2)) as f32).sqrt();
            let a = (r1 + 0.5 - d).clamp(0.0, 1.0) * if r0 > 0.0 { (d - r0 + 0.5).clamp(0.0, 1.0) } else { 1.0 };
            if a > 0.0 {
                let q = &mut fb.buf[y as usize * W + x as usize];
                *q = blend(*q, c, (a * 255.0) as u32);
            }
        }
    }
}

/// Alanı `c` ile `a` kadar örter
pub fn shade(fb: &mut Framebuffer, x: i32, y: i32, w: i32, h: i32, c: u16, a: u32) {
    for yy in y.max(0)..(y + h).min(fb.h as i32) {
        for xx in x.max(0)..(x + w).min(W as i32) {
            let q = &mut fb.buf[yy as usize * W + xx as usize];
            *q = blend(*q, c, a);
        }
    }
}

/// Boş karakter hücresi: LCD'de sönükken de görünen 5 × 8 nokta
pub fn cell(fb: &mut Framebuffer, x: i32, y: i32, p: i32, c: u16) {
    for i in 0..5 {
        for j in 0..8 {
            fill(fb, x + i * p, y + j * p, p - 1, p - 1, c);
        }
    }
}

pub fn fill(fb: &mut Framebuffer, x: i32, y: i32, w: i32, h: i32, c: u16) {
    let x0 = x.max(0) as usize;
    let x1 = (x + w).min(W as i32).max(0) as usize;
    let y0 = y.max(0) as usize;
    let y1 = (y + h).min(fb.h as i32).max(0) as usize;
    if x0 >= x1 {
        return;
    }
    for yy in y0..y1 {
        fb.buf[yy * W + x0..yy * W + x1].fill(c);
    }
}

/// Dikdörtgen çerçeve, `t` piksel kalın
pub fn outline(fb: &mut Framebuffer, x: i32, y: i32, w: i32, h: i32, t: i32, c: u16) {
    fill(fb, x, y, w, t, c);
    fill(fb, x, y + h - t, w, t, c);
    fill(fb, x, y, t, h, c);
    fill(fb, x + w - t, y, t, h, c);
}

/// İki 0xRRGGBB rengi arasında karışım (t = 0 → a, 1 → b)
pub fn mix(a: u32, b: u32, t: f32) -> u32 {
    let t = t.clamp(0.0, 1.0);
    let m = |s: u32| {
        let (x, y) = (((a >> s) & 0xFF) as f32, ((b >> s) & 0xFF) as f32);
        ((x + (y - x) * t + 0.5) as u32).min(255) << s
    };
    m(16) | m(8) | m(0)
}
