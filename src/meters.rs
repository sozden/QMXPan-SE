//! METERS sayfası: üstte iki satırlık LCD (`Ui::header`), altında LCD renginde üç
//! analog kadran (SWR, S-metre, güç) ve nokta matris değerler.
//!
//! Durağan her şey (kadranlar, ölçekler, yazılar) bir kez ekran dışı bir katmana
//! çizilir. Sonra yalnızca ibreler ve değerler güncellenir. İbre, kadranın bir
//! kopyası üzerinde hazırlanıp tek seferde ekrana kopyalanır; böylece titremez.

use std::f32::consts::{PI, TAU};
use std::time::{Duration, Instant};

use crate::gfx::{self, blend, dot, dot_c, dot_r, dot_w, fill, head, outline, th, tint};
use crate::lcd::{Framebuffer, H, W};

/// Bir noktanın doğru parçasına uzaklığı
#[inline]
fn seg_dist(px: f32, py: f32, x0: f32, y0: f32, x1: f32, y1: f32) -> f32 {
    let (dx, dy) = (x1 - x0, y1 - y0);
    let (qx, qy) = (px - x0, py - y0);
    let l2 = (dx * dx + dy * dy).max(1e-6);
    let t = ((qx * dx + qy * dy) / l2).clamp(0.0, 1.0);
    let (ex, ey) = (qx - t * dx, qy - t * dy);
    (ex * ex + ey * ey).sqrt()
}

// ------------------------------------------------------------ çizim yüzeyi

/// Ekran koordinatlarıyla çizilen bir tampon (tam ekran ya da bir parçası)
struct Cv<'a> {
    b: &'a mut [u16],
    w: i32,
    h: i32,
    ox: i32,
    oy: i32,
}

impl<'a> Cv<'a> {
    fn of(fb: &'a mut Framebuffer) -> Self {
        let h = fb.h as i32;
        Cv { b: &mut *fb.buf, w: W as i32, h, ox: 0, oy: 0 }
    }

    #[inline]
    fn px(&mut self, x: i32, y: i32, c: u16, a: u32) {
        let (lx, ly) = (x - self.ox, y - self.oy);
        if lx >= 0 && ly >= 0 && lx < self.w && ly < self.h {
            let i = (ly * self.w + lx) as usize;
            self.b[i] = blend(self.b[i], c, a);
        }
    }
    /// Tampona düşen kutu sınırları (x0, x1, y0, y1; sonlar dahil)
    fn clip(&self, x0: f32, x1: f32, y0: f32, y1: f32) -> (i32, i32, i32, i32) {
        (
            (x0.floor() as i32).max(self.ox),
            (x1.ceil() as i32).min(self.ox + self.w - 1),
            (y0.floor() as i32).max(self.oy),
            (y1.ceil() as i32).min(self.oy + self.h - 1),
        )
    }

    /// Kalınlığı w olan yumuşatılmış doğru parçası (amax: en yüksek örtme)
    fn seg(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, w: f32, c: u16, amax: f32) {
        let r = w / 2.0 + 1.0;
        let (bx0, bx1, by0, by1) = self.clip(x0.min(x1) - r, x0.max(x1) + r, y0.min(y1) - r, y0.max(y1) + r);
        for y in by0..=by1 {
            for x in bx0..=bx1 {
                let d = seg_dist(x as f32 + 0.5, y as f32 + 0.5, x0, y0, x1, y1);
                let cov = (w / 2.0 + 0.5 - d).clamp(0.0, 1.0) * amax;
                if cov > 0.0 {
                    self.px(x, y, c, (cov * 255.0) as u32);
                }
            }
        }
    }

    /// Merkezi (cx, cy) olan yayın üst yarısı, a0..a1 açıları arasında (radyan,
    /// y aşağı: π..2π üst yarıdır)
    fn arc(&mut self, cx: f32, cy: f32, r: f32, w: f32, a0: f32, a1: f32, c: u16) {
        let ro = r + w / 2.0 + 1.0;
        let (bx0, bx1, by0, by1) = self.clip(cx - ro, cx + ro, cy - ro, cy + 1.0);
        for y in by0..=by1 {
            for x in bx0..=bx1 {
                let (dx, dy) = (x as f32 + 0.5 - cx, y as f32 + 0.5 - cy);
                let d = (dx * dx + dy * dy).sqrt();
                let cov = (w / 2.0 + 0.5 - (d - r).abs()).clamp(0.0, 1.0);
                if cov <= 0.0 {
                    continue;
                }
                let mut a = dy.atan2(dx);
                if a < 0.0 {
                    a += TAU;
                }
                if a >= a0 && a <= a1 {
                    self.px(x, y, c, (cov * 255.0) as u32);
                }
            }
        }
    }
}

// ------------------------------------------------------------ analog kadran

struct Scale {
    title: &'static str,
    unit: &'static str,
    /// Kırmızı bölgenin başladığı oran
    red: f32,
    minor: i32,
    majors: &'static [(f32, &'static str)],
}

const SWR: Scale = Scale {
    title: "SWR",
    unit: "",
    red: 0.62,
    minor: 20,
    majors: &[(0.0, "1"), (0.28, "1.5"), (0.5, "2"), (0.72, "3"), (0.87, "5"), (1.0, "INF")],
};
const SMETER: Scale = Scale {
    title: "SIGNAL",
    unit: "S",
    red: 0.545,
    minor: 22,
    majors: &[(0.0, "1"), (0.136, "3"), (0.273, "5"), (0.41, "7"), (0.545, "9"), (0.773, "+20"), (1.0, "+40")],
};
const WATTS: Scale = Scale {
    title: "POWER",
    unit: "W",
    red: 0.84,
    minor: 24,
    majors: &[(0.0, "0"), (0.167, "1"), (0.333, "2"), (0.5, "3"), (0.667, "4"), (0.833, "5"), (1.0, "6")],
};

/// Gönderme göstergesi. CW'de QMX harf aralarında alışa döner; güç ve SWR her
/// aralıkta silinip yanıp sönmesin diye gösterge biraz tutulur.
pub struct TxMeter {
    on: bool,
    /// Son "gönderiyor" yanıtı
    last_on: Option<Instant>,
    /// Son okunan güç; anahtar kalkıkken düşer
    raw_pwr: Option<f32>,
    /// Gösterilen güç (son 1 sn'nin tepesi) ve okunduğu an
    pwr: Option<(f32, Instant)>,
    swr: Option<f32>,
}

impl TxMeter {
    const HOLD: Duration = Duration::from_millis(1500);
    /// Bundan düşük güçte SWR okuması gürültüdür (W)
    const MIN_W: f32 = 0.3;

    pub const fn new() -> Self {
        Self { on: false, last_on: None, raw_pwr: None, pwr: None, swr: None }
    }
    /// Gösterge açık mı: gönderiyor ya da az önce gönderiyordu
    pub fn shown(&self, now: Instant) -> bool {
        self.last_on.is_some_and(|t| self.on || now.duration_since(t) < Self::HOLD)
    }
    /// QMX'in "TQ" yanıtı
    pub fn set_on(&mut self, on: bool, now: Instant) {
        if on {
            if !self.shown(now) {
                (self.raw_pwr, self.pwr, self.swr) = (None, None, None);
            }
            self.last_on = Some(now);
        }
        self.on = on;
    }
    pub fn set_pwr(&mut self, w: Option<f32>, now: Instant) {
        self.raw_pwr = w;
        // Harf arasında okunan 0 W tepeyi silmesin
        if let Some(w) = w.filter(|_| self.on) {
            if !self.pwr.is_some_and(|(p, t)| w < p && now.duration_since(t) < Duration::from_secs(1)) {
                self.pwr = Some((w, now));
            }
        }
    }
    pub fn set_swr(&mut self, s: Option<f32>) {
        if s.is_some() && self.raw_pwr.is_some_and(|p| p >= Self::MIN_W) {
            self.swr = s;
        }
    }
    pub fn pwr(&self) -> Option<f32> {
        self.pwr.map(|(p, _)| p)
    }
    pub fn swr(&self) -> Option<f32> {
        self.swr
    }
}

/// SWR değerini ölçek oranına çevirir (büyük çentiklerden geçen parçalı doğru)
fn swr_frac(s: f32) -> f32 {
    const P: [(f32, f32); 6] = [(1.0, 0.0), (1.5, 0.28), (2.0, 0.5), (3.0, 0.72), (5.0, 0.87), (20.0, 1.0)];
    if s <= 1.0 {
        return 0.0;
    }
    for w in P.windows(2) {
        if s <= w[1].0 {
            return w[0].1 + (w[1].1 - w[0].1) * (s - w[0].0) / (w[1].0 - w[0].0);
        }
    }
    1.0
}

struct Meter {
    fx: i32,
    fy: i32,
    fw: i32,
    fh: i32,
    px: f32,
    py: f32,
    r: f32,
    a0: f32,
    a1: f32,
    /// göbek kapağı elipsi (merkez y, yarı eksenler)
    hub: (f32, f32, f32),
    scratch: Vec<u16>,
    drawn: f32,
    // yaylı ibre
    pos: f32,
    vel: f32,
}

impl Meter {
    /// Çerçeve (x, y, w, h); kadranı ve ölçeği `base` katmanına çizer
    fn new(base: &mut Framebuffer, x: i32, y: i32, w: i32, h: i32, s: &Scale) -> Meter {
        let (fx, fy, fw, fh) = (x + 3, y + 3, w - 6, h - 6);
        // Yay kadrana iki yandan sığsın
        let r = (fh as f32 * 0.76).min(fw as f32 * 0.58);
        let px = fx as f32 + fw as f32 / 2.0;
        let py = fy as f32 + fh as f32 * 0.97;
        let m = Meter {
            fx,
            fy,
            fw,
            fh,
            px,
            py,
            r,
            a0: PI * 1.21,
            a1: PI * 1.79,
            hub: (fy as f32 + fh as f32 + 2.0, fw as f32 * 0.13, 18.0),
            scratch: vec![0; (fw * fh) as usize],
            drawn: f32::NAN,
            pos: 0.0,
            vel: 0.0,
        };
        m.paint_static(base, x, y, w, h, s);
        m
    }

    fn ang(&self, f: f32) -> f32 {
        self.a0 + (self.a1 - self.a0) * f
    }

    fn paint_static(&self, base: &mut Framebuffer, x: i32, y: i32, w: i32, h: i32, s: &Scale) {
        let t = head();
        outline(base, x, y, w, h, 2, th().ln);
        fill(base, self.fx, self.fy, self.fw, self.fh, t.bg);
        let (px, py, r) = (self.px, self.py, self.r);
        let mut cv = Cv::of(base);
        // Ölçek yayı; sınırın üstü kalın
        cv.arc(px, py, r, 1.8, self.a0, self.a1, t.ink);
        cv.arc(px, py, r + 4.0, 7.0, self.ang(s.red), self.a1, tint(t.ink, |a| a.bad));
        for i in 0..=s.minor {
            let f = i as f32 / s.minor as f32;
            let a = self.ang(f);
            let big = s.majors.iter().any(|m| (m.0 - f).abs() < 0.01);
            let (ca, sa) = (a.cos(), a.sin());
            let l = if big { 12.0 } else { 6.0 };
            cv.seg(px + ca * r, py + sa * r, px + ca * (r - l), py + sa * (r - l), if big { 2.6 } else { 1.2 }, t.ink, 1.0);
        }
        for &(f, l) in s.majors {
            let a = self.ang(f);
            let (lx, ly) = (px + a.cos() * (r - 25.0), py + a.sin() * (r - 25.0));
            if l == "INF" {
                // Sonsuz işareti: yan yana iki küçük halka
                let mut cv = Cv::of(base);
                for dx in [-3.8f32, 3.8] {
                    for k in 0..24 {
                        let (t0, t1) = (TAU * k as f32 / 24.0, TAU * (k + 1) as f32 / 24.0);
                        cv.seg(lx + dx + 3.6 * t0.cos(), ly + 3.6 * t0.sin(), lx + dx + 3.6 * t1.cos(), ly + 3.6 * t1.sin(), 1.8, t.ink, 1.0);
                    }
                }
            } else {
                dot_c(base, lx as i32 + 1, ly as i32 - 7, l, 2, if f >= s.red { tint(t.ink, |a| a.bad) } else { t.ink });
            }
        }
        dot_c(base, px as i32, self.fy + 8, s.title, 3, tint(t.ink, |a| a.mode));
        dot_r(base, self.fx + self.fw - 8, self.fy + self.fh - 22, s.unit, 2, t.mu);
        // Göbek kapağı (ibrenin dibini örter)
        let (hcy, hrx, hry) = self.hub;
        for yy in (hcy - hry) as i32 - 1..self.fy + self.fh {
            let c = tint(t.ink, |a| a.value);
            for xx in (px - hrx) as i32 - 1..=(px + hrx) as i32 + 1 {
                let (dx, dy) = ((xx as f32 + 0.5 - px) / hrx, (yy as f32 + 0.5 - hcy) / hry);
                let cov = ((1.0 - (dx * dx + dy * dy).sqrt()) * hry + 0.5).clamp(0.0, 1.0);
                if cov > 0.0 {
                    let i = yy as usize * W + xx as usize;
                    base.buf[i] = blend(base.buf[i], c, (cov * 255.0) as u32);
                }
            }
        }
    }

    /// Yaylı ibre: hedefe biraz aşarak oturur (dt adım sayısı kadar)
    fn step(&mut self, target: f32, steps: u32) {
        for _ in 0..steps {
            self.vel = (self.vel + (target - self.pos) * 0.09) * 0.72;
            self.pos += self.vel;
        }
    }

    /// Kadranın kopyasına ibreyi çizip ekrana aktarır (değiştiyse)
    fn draw(&mut self, base: &Framebuffer, fb: &mut Framebuffer, force: bool) {
        let f = self.pos.clamp(-0.02, 1.02);
        if !force && (f - self.drawn).abs() < 0.0015 {
            return;
        }
        self.drawn = f;
        let (fw, fh) = (self.fw as usize, self.fh as usize);
        for r in 0..fh {
            let o = (self.fy as usize + r) * W + self.fx as usize;
            self.scratch[r * fw..(r + 1) * fw].copy_from_slice(&base.buf[o..o + fw]);
        }
        let a = self.ang(f);
        let (ca, sa) = (a.cos(), a.sin());
        // İbre göbek kapağının dışından başlar
        let (hcy, hrx, hry) = self.hub;
        let d0 = 1.0 / ((ca / hrx).powi(2) + (sa / hry).powi(2)).sqrt() + (self.py - hcy).abs() + 1.0;
        let (px, py, r) = (self.px, self.py, self.r);
        {
            let mut cv = Cv { b: &mut self.scratch, w: self.fw, h: self.fh, ox: self.fx, oy: self.fy };
            let ink = tint(head().ink, |a| a.needle);
            cv.seg(px + ca * d0, py + sa * d0, px + ca * r * 0.6, py + sa * r * 0.6, 3.4, ink, 1.0);
            cv.seg(px + ca * r * 0.6, py + sa * r * 0.6, px + ca * (r + 5.0), py + sa * (r + 5.0), 2.0, ink, 1.0);
        }
        for r in 0..fh {
            let o = (self.fy as usize + r) * W + self.fx as usize;
            fb.buf[o..o + fw].copy_from_slice(&self.scratch[r * fw..(r + 1) * fw]);
        }
    }
}

// ------------------------------------------------------------ sayfa

/// Sayfaya her güncellemede verilen değerler
pub struct Data {
    /// S-metre (dBm, kalibrasyonlu); I/Q yoksa None
    pub dbm: Option<f32>,
    pub tx: bool,
    /// Gönderirken okunan güç (W) ve SWR
    pub pwr: Option<f32>,
    pub swr: Option<f32>,
}

/// Değer kutuları: (başlık, x, genişlik); kadranların altında
const BOX: [(&str, i32, i32); 3] = [("SWR", 6, 236), ("SIGNAL", 248, 304), ("POWER", 558, 236)];
const BOX_Y: i32 = 352;
const BOX_H: i32 = 64;

/// Alt sayfaların (METERS, PROPAGATION) tuş çubuğundaki sekmeler
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Tab {
    Meters,
    Prop,
    Back,
}

/// Dokunulan sekme
pub fn tab_at(x: i32, y: i32) -> Option<Tab> {
    match crate::ui::key_index(x, y)? {
        0 => Some(Tab::Meters),
        1 if crate::shared::ONLINE => Some(Tab::Prop),
        5 => Some(Tab::Back),
        _ => None,
    }
}

/// Sekme çubuğu: ana ekranın tuş çubuğuyla aynı görünüm
pub fn draw_tabs(fb: &mut Framebuffer, active: Tab) {
    let e = ("", "", false);
    let prop = if crate::shared::ONLINE { ("PROPAG", "", active == Tab::Prop) } else { e };
    crate::ui::draw_bar(fb, &[("METERS", "", active == Tab::Meters), prop, e, e, e, ("BACK", "", false)]);
}

/// Açılışta arka planda hazırlanan sayfa (ilk MENU dokunuşu beklemesin)
static PREBUILT: std::sync::Mutex<Option<Meters>> = std::sync::Mutex::new(None);

/// METERS sayfasını düşük öncelikli bir görevde hazırlamaya başlar.
/// Hazırlık birkaç saniye sürer; ana döngü bu sırada normal çalışır.
pub fn prebuild() {
    BUILDING.store(true, std::sync::atomic::Ordering::SeqCst);
    let r = crate::task::spawn_psram(c"mtr_init", 16 * 1024, 1, esp_idf_svc::hal::cpu::Core::Core0, || {
        let m = Meters::new();
        *PREBUILT.lock().unwrap() = Some(m);
        BUILDING.store(false, std::sync::atomic::Ordering::SeqCst);
    });
    if let Err(e) = r {
        BUILDING.store(false, std::sync::atomic::Ordering::SeqCst);
        log::warn!("METERS ön hazırlığı başlatılamadı: {e}");
    }
}

static BUILDING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Hazır sayfayı verir. Ön hazırlık sürüyorsa onun bitmesini bekler (iki kez
/// hazırlanmasın); hiç başlamadıysa burada hazırlar.
pub fn take_or_build() -> Meters {
    while BUILDING.load(std::sync::atomic::Ordering::SeqCst) {
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    PREBUILT.lock().unwrap().take().unwrap_or_else(Meters::new)
}

pub struct Meters {
    base: Framebuffer,
    /// `base`in hazırlandığı renk düzeni
    skin: u8,
    swr: Meter,
    sm: Meter,
    pw: Meter,
    last_step: Instant,
    shown: [String; 3],
    /// Son gönderimin en yüksek gücü/SWR'si ve ne zaman
    peak: Option<(f32, f32, Instant)>,
}

impl Meters {
    pub fn new() -> Meters {
        let t0 = Instant::now();
        let mut base = Framebuffer::layer(H, 0);
        let (swr, sm, pw) = Self::paint(&mut base);
        log::info!("METERS sayfası hazırlandı: {} ms", t0.elapsed().as_millis());
        Meters {
            base,
            skin: gfx::skin(),
            swr,
            sm,
            pw,
            last_step: Instant::now(),
            shown: Default::default(),
            peak: None,
        }
    }

    fn paint(base: &mut Framebuffer) -> (Meter, Meter, Meter) {
        base.buf.fill(th().bg);
        let y = crate::ui::TOP_H as i32 + 10;
        let r = (
            Meter::new(base, BOX[0].1, y + 34, BOX[0].2, 200, &SWR),
            Meter::new(base, BOX[1].1, y, BOX[1].2, 234, &SMETER),
            Meter::new(base, BOX[2].1, y + 34, BOX[2].2, 200, &WATTS),
        );
        draw_tabs(base, Tab::Meters);
        r
    }

    /// Sayfayı açar: üstteki LCD dışında tüm ekranı baştan çizer
    pub fn enter(&mut self, fb: &mut Framebuffer) {
        if self.skin != gfx::skin() {
            self.skin = gfx::skin();
            (self.swr, self.sm, self.pw) = Self::paint(&mut self.base);
        }
        let top = crate::ui::TOP_H * W;
        fb.buf[top..].copy_from_slice(&self.base.buf[top..]);
        self.shown = Default::default();
        for m in [&mut self.swr, &mut self.sm, &mut self.pw] {
            m.drawn = f32::NAN;
        }
        self.last_step = Instant::now();
    }

    pub fn update(&mut self, fb: &mut Framebuffer, d: &Data) {
        // Gönderim tepe değerleri 5 sn tutulur
        if d.tx {
            if let (Some(p), s) = (d.pwr, d.swr.unwrap_or(1.0)) {
                let (pp, ps) = match self.peak {
                    Some((pp, ps, t)) if t.elapsed().as_millis() < 400 => (pp.max(p), ps.max(s)),
                    _ => (p, s),
                };
                self.peak = Some((pp, ps, Instant::now()));
            }
        }
        let held = self.peak.filter(|p| d.tx || p.2.elapsed().as_secs() < 5);

        // İbreler (yaylı hareket, ~16 ms'lik adımlarla)
        let steps = (self.last_step.elapsed().as_millis() / 16) as u32;
        if steps > 0 {
            self.last_step = Instant::now();
            let steps = steps.min(10);
            let s_t = d.dbm.map_or(-0.02, |v| (v + 121.0) / 88.0);
            let (p_t, w_t) = if d.tx {
                (d.pwr.unwrap_or(0.0) / 6.0, swr_frac(d.swr.unwrap_or(1.0)))
            } else {
                (0.0, 0.0)
            };
            self.sm.step(s_t, steps);
            self.pw.step(p_t, steps);
            self.swr.step(w_t, steps);
            self.sm.draw(&self.base, fb, false);
            self.pw.draw(&self.base, fb, false);
            self.swr.draw(&self.base, fb, false);
        }

        // Değerler: solda küçük başlık, sağda büyük yazı
        let vals = [
            held.map_or(("-".into(), ""), |(_, s, _)| (format!("{s:.2}"), "")),
            d.dbm.map_or(("-".into(), "dBm"), |v| (format!("{v:.0}"), "dBm")),
            held.map_or(("-".into(), "W"), |(p, _, _)| (format!("{p:.1}"), "W")),
        ];
        let t = th();
        for (i, ((val, unit), (label, x, w))) in vals.into_iter().zip(BOX).enumerate() {
            if val == self.shown[i] {
                continue;
            }
            fill(fb, x, BOX_Y, w, BOX_H, t.key);
            dot(fb, x + 10, BOX_Y + 25, label, 2, t.mu);
            let mut right = x + w - 12;
            if !unit.is_empty() {
                dot_r(fb, right, BOX_Y + 35, unit, 2, t.mu);
                right -= dot_w(unit, 2) + 10;
            }
            let c = [tint(t.ink, |a| a.ok), tint(t.ink, |a| a.mode), tint(t.ink, |a| a.freq)][i];
            dot_r(fb, right, BOX_Y + 14, &val, 5, c);
            self.shown[i] = val;
        }
    }
}
