//! PROPAGATION sayfası: gri hatlı dünya haritası, güneş verisi kartları ve
//! band grupları için gündüz/gece yayılım tahmini (N0NBH).
//!
//! Harita: Natural Earth 1:110m kara poligonlarından (kamu malı) üretilmiş
//! 520x260 eşdikdörtgen kara maskesi (tools/landmask.ps1). Gündüz/gece sınırı
//! her dakika güneşin tepe noktasından hesaplanır.

use std::time::{SystemTime, UNIX_EPOCH};

use crate::gfx::{self, blend, dot, dot_c, dot_r, fill, head, mix, outline, rgb, th, tint};
use crate::lcd::{Framebuffer, W};
use crate::meters::{draw_tabs, Tab};
use crate::solar::{self, Solar};

const LAND: &[u8] = include_bytes!("../assets/land_520x260.bin");
const MW: i32 = 520;
const MH: i32 = 260;
const MX: i32 = 8;
const MY: i32 = 36;

/// Sağdaki kartlar
const CX: i32 = 538;
const CW: i32 = 124;
const CH: i32 = 61;
/// Alttaki band tablosu
const TY: i32 = 304;
const TH: i32 = 116;

fn is_land(x: i32, y: i32) -> bool {
    let i = (y * 65 + x / 8) as usize;
    LAND[i] & (0x80 >> (x % 8)) != 0
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|t| t.as_secs()).unwrap_or(0)
}

fn time_ok(t: u64) -> bool {
    t > 1_735_689_600
}

pub struct Prop {
    map: Vec<u16>,
    map_min: u64,
    map_qth: String,
    gen: u32,
    state: String,
    skin: u8,
}

impl Prop {
    pub fn new() -> Prop {
        Prop {
            map: vec![0; (MW * MH) as usize],
            map_min: u64::MAX,
            map_qth: String::new(),
            gen: u32::MAX,
            state: String::new(),
            skin: 0,
        }
    }

    pub fn enter(&mut self, fb: &mut Framebuffer) {
        fb.buf.fill(th().bg);
        // Başlık: ince bir LCD şeridi
        fill(fb, 0, 0, W as i32, 30, head().bg);
        dot(fb, 12, 5, "PROPAGATION", 3, tint(head().ink, |a| a.mode));
        dot_r(fb, W as i32 - 12, 9, "QMXPan", 2, head().mu);
        outline(fb, MX - 1, MY - 1, MW + 2, MH + 2, 1, th().ln);
        draw_tabs(fb, Tab::Prop);
        self.skin = gfx::skin();
        self.map_min = u64::MAX;
        self.gen = u32::MAX;
    }

    pub fn update(&mut self, fb: &mut Framebuffer) {
        let t = now();
        let qth = solar::QTH.lock().unwrap().clone();
        if t / 60 != self.map_min || qth != self.map_qth {
            self.map_min = t / 60;
            self.map_qth = qth.clone();
            self.draw_map(fb, t, &qth);
        }
        let gen = solar::GEN.load(std::sync::atomic::Ordering::SeqCst);
        // Veri yokken bağlantı durumu değiştikçe de yenile
        let st = solar::STATE.lock().unwrap().clone();
        if gen != self.gen || (gen == 0 && st != self.state) {
            self.gen = gen;
            self.state = st;
            let s = solar::DATA.lock().unwrap().clone();
            draw_cards(fb, s.as_ref());
            draw_table(fb, s.as_ref());
        }
    }

    fn draw_map(&mut self, fb: &mut Framebuffer, t: u64, qth: &str) {
        let ok = time_ok(t);
        let (dec, slon) = solar::subsolar(t);
        let rad = core::f32::consts::PI / 180.0;
        let (sd, cd) = ((dec * rad).sin(), (dec * rad).cos());
        // Sütun başına cos(boylam farkı), satır başına sin/cos(enlem)
        let cosdl: Vec<f32> = (0..MW)
            .map(|x| {
                let lon = (x as f32 + 0.5) / MW as f32 * 360.0 - 180.0;
                ((lon - slon) * rad).cos()
            })
            .collect();
        // Tek renkli LCD: deniz ile karayı ve geceyle gündüzü parlaklık ayırır
        let ((oc_d, ld_d), (oc_n, ld_n)) = if gfx::colorful() {
            ((0x1c4f88, 0x5fa04e), (0x091630, 0x1c3a2a))
        } else if self.skin == 1 {
            ((0xb4d81c, 0x5c7410), (0x7f9a14, 0x26340a))
        } else {
            ((0x2c3b10, 0x9cbc1c), (0x0b1004, 0x34460c))
        };
        let (grey, grid) = (tint(th().sel, |a| a.warn), th().mu);
        for y in 0..MH {
            let lat = 90.0 - (y as f32 + 0.5) / MH as f32 * 180.0;
            let (sl, cl) = ((lat * rad).sin(), (lat * rad).cos());
            let row = (y * MW) as usize;
            for x in 0..MW {
                let land = is_land(x, y);
                let c = if ok {
                    // Güneşin yükseklik açısı (derece, ufka yakın yerde yeterli yaklaşım)
                    let s = sl * sd + cl * cd * cosdl[x as usize];
                    let e = s.clamp(-1.0, 1.0).asin() / rad;
                    let k = ((e + 6.0) / 6.5).clamp(0.0, 1.0);
                    let base = if land { mix(ld_n, ld_d, k) } else { mix(oc_n, oc_d, k) };
                    let mut c = rgb(base);
                    // Gri hat: alacakaranlık şeridinde kehribar ışıltı
                    let g = 1.0 - ((e + 3.0).abs() / 4.0);
                    if g > 0.0 {
                        c = blend(c, grey, (g * 70.0) as u32);
                    }
                    c
                } else {
                    rgb(if land { ld_d } else { oc_d })
                };
                self.map[row + x as usize] = c;
            }
        }
        // Enlem/boylam ızgarası (30°), ekvator biraz daha belirgin
        for gx in (0..=360).step_by(30) {
            let x = (gx * MW / 360).min(MW - 1);
            for y in 0..MH {
                let i = (y * MW + x) as usize;
                self.map[i] = blend(self.map[i], grid, 40);
            }
        }
        for gy in (0..=180).step_by(30) {
            let y = (gy * MH / 180).min(MH - 1);
            let a = if gy == 90 { 80 } else { 40 };
            for x in 0..MW {
                let i = (y * MW + x) as usize;
                self.map[i] = blend(self.map[i], grid, a);
            }
        }
        let to_px = |lat: f32, lon: f32| ((lon + 180.0) / 360.0 * MW as f32, (90.0 - lat) / 180.0 * MH as f32);
        // Güneşin tepe noktası
        if ok {
            let (sx, sy) = to_px(dec, slon);
            self.dot(sx, sy, 10.0, th().bg, 255);
            self.dot(sx, sy, 7.5, tint(th().sel, |a| a.freq), 255);
        }
        // Kendi konumumuz
        if let Some((lat, lon)) = solar::locator(qth) {
            let (qx, qy) = to_px(lat, lon);
            self.dot(qx, qy, 7.0, th().bg, 255);
            self.dot(qx, qy, 5.0, th().dial, 255);
            self.dot(qx, qy, 2.2, th().bg, 255);
        }
        for y in 0..MH {
            let o = (MY + y) as usize * W + MX as usize;
            let s = (y * MW) as usize;
            fb.buf[o..o + MW as usize].copy_from_slice(&self.map[s..s + MW as usize]);
        }
    }

    fn dot(&mut self, cx: f32, cy: f32, r: f32, c: u16, amax: u32) {
        let (x0, x1) = ((cx - r - 1.0).floor() as i32, (cx + r + 1.0).ceil() as i32);
        let (y0, y1) = ((cy - r - 1.0).floor() as i32, (cy + r + 1.0).ceil() as i32);
        for y in y0.max(0)..=y1.min(MH - 1) {
            for xx in x0..=x1 {
                // Harita doğu-batı yönünde sarar
                let x = xx.rem_euclid(MW);
                let (dx, dy) = (xx as f32 + 0.5 - cx, y as f32 + 0.5 - cy);
                let cov = (r + 0.5 - (dx * dx + dy * dy).sqrt()).clamp(0.0, 1.0);
                if cov > 0.0 {
                    let i = (y * MW + x) as usize;
                    self.map[i] = blend(self.map[i], c, (cov * amax as f32) as u32);
                }
            }
        }
    }
}

fn num(s: &str) -> Option<f32> {
    s.trim().parse::<f32>().ok()
}

/// Değerin durumu: kutunun altındaki üç bölmeli çubukta gösterilir
#[derive(Clone, Copy, PartialEq)]
enum Grade {
    None,
    Poor,
    Fair,
    Good,
}

impl Grade {
    /// Renkli ekranda yeşil / kehribar / kırmızı
    fn color(self, mono: u16) -> u16 {
        match self {
            Grade::Good => tint(mono, |a| a.ok),
            Grade::Fair => tint(mono, |a| a.warn),
            Grade::Poor => tint(mono, |a| a.bad),
            Grade::None => mono,
        }
    }
}

fn grade(good: bool, fair: bool) -> Grade {
    if good {
        Grade::Good
    } else if fair {
        Grade::Fair
    } else {
        Grade::Poor
    }
}

fn card(fb: &mut Framebuffer, i: i32, label: &str, val: &str, unit: &str, g: Grade) {
    let t = th();
    let x = CX + (i % 2) * (CW + 6);
    let y = MY - 1 + (i / 2) * (CH + 6);
    fill(fb, x, y, CW, CH, t.key);
    dot(fb, x + 4, y + 5, label, 2, t.mu);
    let e = dot(fb, x + 4, y + 23, val, 4, t.ink);
    dot(fb, e - 1, y + 37, unit, 2, t.mu);
    if g != Grade::None {
        let n = [Grade::Poor, Grade::Fair, Grade::Good].iter().position(|&k| k == g).unwrap_or(0) as i32;
        for k in 0..3 {
            fill(fb, x + 4 + k * 40, y + CH - 6, 36, 3, if k <= n { g.color(t.ink) } else { t.ln });
        }
    }
}

fn draw_cards(fb: &mut Framebuffer, s: Option<&Solar>) {
    let Some(s) = s else {
        for (i, l) in ["SOLAR FLUX", "SUNSPOTS", "A INDEX", "K INDEX", "X-RAY", "SOLAR WIND", "BZ", "NOISE"].iter().enumerate() {
            card(fb, i as i32, l, "-", "", Grade::None);
        }
        return;
    };
    let dash = |v: &str| if v.is_empty() { "-".to_string() } else { v.to_string() };
    let sfi = num(&s.sfi);
    card(fb, 0, "SOLAR FLUX", &dash(&s.sfi), "", sfi.map_or(Grade::None, |v| grade(v >= 120.0, v >= 90.0)));
    card(fb, 1, "SUNSPOTS", &dash(&s.ssn), "", Grade::None);
    let a = num(&s.a);
    card(fb, 2, "A INDEX", &dash(&s.a), "", a.map_or(Grade::None, |v| grade(v < 8.0, v < 20.0)));
    let k = num(&s.k);
    card(fb, 3, "K INDEX", &dash(&s.k), "", k.map_or(Grade::None, |v| grade(v <= 2.0, v <= 4.0)));
    let xc = s.xray.chars().next().unwrap_or(' ');
    card(fb, 4, "X-RAY", &dash(&s.xray), "", grade(matches!(xc, 'A' | 'B'), xc == 'C'));
    let w = num(&s.wind);
    let val = w.map_or("-".into(), |v| format!("{v:.0}"));
    card(fb, 5, "SOLAR WIND", &val, "km/s", w.map_or(Grade::None, |v| grade(v < 450.0, v < 600.0)));
    let bz = num(&s.bz);
    let val = bz.map_or("-".into(), |v| format!("{v:.1}"));
    // "-10.5 nT" sığmaz; birim ancak kısa değerde yazılır
    let unit = if val.len() <= 4 { "nT" } else { "" };
    card(fb, 6, "BZ", &val, unit, bz.map_or(Grade::None, |v| grade(v > -5.0, v > -10.0)));
    card(fb, 7, "NOISE", &dash(&s.noise), "", Grade::None);
}

/// Yayılım tahmini: Good dolu, Fair ışıklı zemin, Poor çerçeve
fn pill(fb: &mut Framebuffer, x: i32, y: i32, w: i32, cond: &str) {
    let t = th();
    let c = match cond {
        "Good" => {
            fill(fb, x, y, w, 34, Grade::Good.color(t.sel));
            t.on_sel
        }
        "Fair" => {
            fill(fb, x, y, w, 34, t.key2);
            Grade::Fair.color(t.ink)
        }
        _ => {
            outline(fb, x, y, w, 34, 1, t.ln);
            if cond.is_empty() { t.mu } else { Grade::Poor.color(t.mu) }
        }
    };
    dot_c(fb, x + w / 2, y + 7, if cond.is_empty() { "-" } else { cond }, 3, c);
}

fn draw_table(fb: &mut Framebuffer, s: Option<&Solar>) {
    let t = th();
    fill(fb, 0, TY, W as i32, TH, t.bg);
    fill(fb, MX - 1, TY, 522, TH, t.key);
    let col = |i: i32| 88 + i * 109;
    dot(fb, 16, TY + 8, "BANDS", 2, t.mu);
    for (i, g) in solar::GROUPS.iter().enumerate() {
        dot_c(fb, col(i as i32) + 52, TY + 8, g, 2, t.ink);
    }
    dot(fb, 16, TY + 40, "DAY", 2, t.ink);
    dot(fb, 16, TY + 82, "NIGHT", 2, t.ink);
    for i in 0..4 {
        let (d, n) = s.map(|s| (s.bands[i].0.as_str(), s.bands[i].1.as_str())).unwrap_or(("", ""));
        pill(fb, col(i as i32), TY + 30, 104, d);
        pill(fb, col(i as i32), TY + 72, 104, n);
    }
    // Sağda: jeomanyetik alan, aurora, MUF ve kaynak
    let x = CX;
    fill(fb, x, TY, 254, TH, t.key);
    let row = |fb: &mut Framebuffer, y: i32, l: &str, v: &str| {
        dot(fb, x + 8, y, l, 2, t.mu);
        dot_r(fb, x + 246, y, v, 2, t.ink);
    };
    match s {
        Some(s) => {
            row(fb, TY + 12, "GEOMAG.", &s.geomag);
            row(fb, TY + 38, "AURORA", &s.aurora);
            let muf = match s.muf.as_str() {
                "" | "NoRpt" => "no report".to_string(),
                m => format!("{m} MHz"),
            };
            row(fb, TY + 64, "MUF", &muf);
            let upd = s.updated.split_whitespace().rev().nth(1).unwrap_or("");
            row(fb, TY + 92, "N0NBH", &format!("{upd} UTC"));
        }
        None => {
            let st = solar::STATE.lock().unwrap().clone();
            dot(fb, x + 8, TY + 12, "No data yet", 2, t.ink);
            // Uzun durum yazısı iki satıra bölünür
            let c: Vec<char> = st.chars().collect();
            for (i, l) in c.chunks(20).take(2).enumerate() {
                dot(fb, x + 8, TY + 38 + i as i32 * 20, &l.iter().collect::<String>(), 2, t.mu);
            }
            dot(fb, x + 8, TY + 92, "from hamqsl.com", 2, t.mu);
        }
    }
}
