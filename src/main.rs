//! QMXPan — QMX/QMX+ için panadapter.
//!
//! Kart USB host olur; QMX'in I/Q sesini alır, FFT ile spektrum ve şelale
//! çizer. CAT ile frekans/mod okunur; spektruma ya da şelaleye dokunmak
//! QMX'i o frekansa ayarlar. CW çözücü ve FT8 alma da vardır.

// Lite derlemede yalnız internet işlerinin kullandığı parçalar boşta kalır
#![cfg_attr(not(feature = "online"), allow(dead_code, unused_mut))]

mod audio;
mod bands;
mod board;
mod cw;
mod dsp;
#[cfg(feature = "online")]
mod dx;
mod ft8;
mod morse;
mod gfx;
mod lcd;
mod meters;
#[cfg(feature = "online")]
mod net;
#[cfg(feature = "online")]
mod prop;
mod settings;
mod shared;
#[cfg(feature = "online")]
mod solar;
mod popups;
mod task;
mod touch;
mod ui;
mod usb;

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use esp_idf_svc::hal::delay::FreeRtos;
use esp_idf_svc::hal::i2c::{I2cConfig, I2cDriver};
use esp_idf_svc::hal::peripherals::Peripherals;
use esp_idf_svc::hal::units::Hertz;
use log::{info, warn};

use popups::{KeypadHit, MemHit, MemOp, MenuItem, Pop, SettingsHit, StationHit};
use ui::TopHit;
use usb::{Cat, Ev, IqStats, IqStream};

fn main() -> anyhow::Result<()> {
    esp_idf_svc::sys::link_patches();
    esp_idf_svc::log::EspLogger::initialize_default();
    info!("QMXPan {} ({}) başlıyor", env!("CARGO_PKG_VERSION"), shared::EDITION);
    info!("Yeniden başlama nedeni: {}", unsafe { esp_idf_svc::sys::esp_reset_reason() });

    // Ana döngü (ekran/dokunma/CAT) varsayılan 1 önceliğinde kalırsa öncelik
    // 5'teki her iş parçacığı onu bekletir; 4'e çıkar
    unsafe { esp_idf_svc::sys::vTaskPrioritySet(core::ptr::null_mut(), 4) };

    let p = Peripherals::take()?;
    let mut i2c = I2cDriver::new(
        p.i2c0,
        p.pins.gpio8,
        p.pins.gpio9,
        &I2cConfig::new().baudrate(Hertz(400_000)),
    )?;
    let mut exp = board::Expander::init(&mut i2c)?;
    board::reset_touch(&mut i2c, &mut exp, p.pins.gpio4.into())?;
    let mut tp = touch::Gt911::probe(&mut i2c);
    // OTA geri dönüşünü iptal et: ekran başlamadan ÖNCE yapılmalı. İşaretleme
    // flash'ı belleğe eşlerken önbelleği bir an dondurur; ekran çalışıyorsa
    // RGB kesmesi PSRAM'deki görüntüyü okumaya çalışıp kartı çökertiyor.
    shared::mark_valid();
    let mut fb = lcd::init()?;
    let nvs_part = esp_idf_svc::nvs::EspDefaultNvsPartition::take()?;
    let band_mem = bands::Memory::new(nvs_part.clone());
    let set_store = settings::Store::new(nvs_part.clone());
    let set = set_store.load();
    // Açılış ekranı; kart hazırlanırken görünür
    gfx::set_skin(set.skin);
    popups::draw_splash(&mut fb);
    let splash = Instant::now();
    let mut ui = ui::Ui::new();
    ui.apply_settings(set);
    shared::load(nvs_part.clone());
    let mut slots = bands::Slots::new(nvs_part.clone());
    // Açık pencere, tuş takımında yazılan metin, hafıza işlemi
    let mut pop = Pop::None;
    let mut typed = String::new();
    let mut mem_op = MemOp::Recall;
    // İstasyon penceresinde düzenlenen değerler (çağrı işareti ve elle saat)
    let mut st_call = String::new();
    let (mut st_hh, mut st_mm) = (0u32, 0u32);
    // Şelale alanındaki panel (CW metni / FT8 listesi) ve en son çizilen içerik
    let mut panel = ui::Panel::None;
    // FT8: 0 kapalı, 1 liste, 2 şelale + spektrum etiketleri
    let mut ft8_mode: u8 = 0;
    let mut ft8_labels: Vec<ui::Label> = Vec::new();
    let mut labels_t = Instant::now();
    let mut cw_drawn: Option<(String, cw::Stat, Option<u64>)> = None;
    let mut ft8_drawn: Option<(u32, bool)> = None;
    ft8::start();
    // Ayar değişince NVS'ye hemen değil, 2 sn sonra bir kez yazılır
    let mut settings_dirty: Option<Instant> = None;
    meters::prebuild();
    #[cfg(feature = "online")]
    {
        dx::start(nvs_part.clone());
        solar::start();
        net::start(
            p.modem,
            esp_idf_svc::eventloop::EspSystemEventLoop::take()?,
            nvs_part.clone(),
        );
    }
    // QMX'in kendi S-metresi (SM; dBm) ve son okunduğu an
    let mut qmx_sm: Option<(f32, Instant)> = None;
    let mut last_sm = Instant::now();
    // Yedek S-metre (dBFS, geçiş bandındaki en güçlü bin; hızlı yükselir, yavaş düşer)
    let mut smeter: Option<f32> = None;

    let events = usb::start()?;
    let stats = Arc::new(Mutex::new(IqStats::default()));

    let mut dev: Option<(u16, u16)> = None;
    let mut iq: Option<IqStream> = None;
    let mut cat: Option<Cat> = None;
    let mut audio_ifaces: Vec<u8> = Vec::new();
    let mut cat_retry: Option<Instant> = None;
    // Bant isteği: QMX gerçekten o banda geçti mi (bazı QMX'lerde bazı bantlar yok)
    let mut band_check: Option<(usize, Instant)> = None;
    // Üst şeritte birkaç saniye gösterilen uyarı
    let mut notice: Option<(String, Instant)> = None;
    let mut last_kick = Instant::now();
    let (mut last_present, mut absent) = (Instant::now(), 0u32);
    let mut last_mem = Instant::now();
    let mut kicks = 0u32;

    let mut dial: Option<u64> = None;
    let mut mode = String::new();
    let mut last_poll = Instant::now();
    let mut polls = 0u32;
    // QMX'ten son okunan I/Q modu (tampon taşınca yanıt kaybolmasın diye saklanır)
    let mut iq_on = false;
    let mut last_hdr = Instant::now() - Duration::from_secs(1);
    let mut scale_for: Option<Option<u64>> = None;
    let mut last_seq = 0u32;
    // Sürükleme: parmak spektrum/şelaledeyken son x; bırakınca o frekansa gidilir
    let mut drag_x: Option<i32> = None;
    let mut drag_start: Option<(i32, i32)> = None;
    let mut pressed = false;
    // Bir pencereyi kapatan dokunuş, parmak kalkana kadar başka iş yapmasın
    let mut swallow = false;
    // Kendi gönderdiğimiz FA/MD'den sonra eski yanıtlar ekranı geri almasın
    let mut hold_dial_until = Instant::now();
    let mut hold_mode_until = Instant::now();
    let mut fw: Option<u32> = None;
    // QMX'in CW offset'i (CW'de LO'yu bu kadar daha aşağı koyar); QMX'ten okunur
    let mut cw_offset: u32 = 700;
    let mut last_fw_raw: Option<String> = None;
    let mut last_q9_fix = Instant::now() - Duration::from_secs(10);

    // METERS sayfası (ilk açılışta hazırlanır) ve gönderim okumaları
    let mut meters: Option<meters::Meters> = None;
    let mut prop: Option<prop::Prop> = None;
    // Alt sayfa açık mı (METERS ya da PROPAGATION) ve hangisi
    let mut meters_open = false;
    let mut goto_sub: Option<meters::Tab> = None;
    // Web'den gelen dokunuşun bırakılması bir sonraki turda işlenir
    let mut tap_release = false;
    let mut ip_shown = String::new();
    let mut sub_tab = meters::Tab::Meters;
    let mut last_meter_poll = Instant::now();
    let mut txm = meters::TxMeter::new();
    let mut tx_raw: (Option<String>, Option<String>, Option<String>) = (None, None, None);

    // Başarım ölçümü
    let mut frames = 0u32;
    let (mut t_cat, mut t_touch, mut t_head, mut spectra) = (0u64, 0u64, 0u64, 0u32);
    let mut draw_us = 0u64;
    let mut perf_t = Instant::now();
    let mut loop_t = Instant::now();
    let mut max_gap_ms = 0u32;
    let boot = Instant::now();
    let mut last_peaks = Instant::now();
    // Açılacak ses arayüzleri: (adres, arayüz, kaçıncı deneme, ne zaman).
    // Hub'da QMX'ten başka ses aygıtı da olabilir
    let mut iq_retry: Vec<(u8, u8, u8, Instant)> = Vec::new();
    // FT8 şelalesinden önceki büyütme
    let mut zoom_back: Option<u32> = None;
    // Sessiz kopmadan kalmış olabilecek CAT ve I/Q tutamaçları var
    let mut stale = false;
    // Dokunarak ayarın adımı: None = moda göre (snap_step)
    let mut step: Option<u64> = None;

    std::thread::sleep(Duration::from_millis(2500).saturating_sub(splash.elapsed()));
    ui.repaint(&mut fb);
    ui.set_panel(&mut fb, panel);
    ui.draw_keys(&mut fb, &[]);

    loop {
        // OTA bitti ya da WiFi ayarı değişti: QMX'i düzgünce bırakıp yeniden başla
        if shared::RESTART.load(std::sync::atomic::Ordering::SeqCst) {
            info!("Yeniden başlatılıyor: önce QMX kapatılıyor (PS0)");
            if let Some(c) = cat.take() {
                // Açık kalan QMX'in USB'si takılıyor ve 12 V kapat-aç istiyordu;
                // kapatılırsa kart açıldıktan sonra VOL'e uzun basmak yeter
                let _ = c.send("PS0;");
                FreeRtos::delay_ms(800);
                shared::save_qmx_off(nvs_part.clone(), true);
                c.close();
            }
            if let Some(s) = iq.take() {
                s.close();
            }
            FreeRtos::delay_ms(300);
            usb::power_down_port();
            FreeRtos::delay_ms(700);
            unsafe { esp_idf_svc::sys::esp_restart() };
        }

        while let Ok(ev) = events.try_recv() {
            match ev {
                Ev::NewDev(vid, pid) => {
                    info!("USB aygıtı takıldı: {vid:04X}:{pid:04X}");
                    if core::mem::take(&mut stale) {
                        // Sessiz kopmadan kalan tutamaçlar: açık dururlarsa CAT yeniden aranmaz
                        if let Some(c) = cat.take() {
                            warn!("Eski CAT bağlantısı kapatılıyor");
                            c.close();
                            usb::CAT_RX.lock().unwrap().clear();
                        }
                        if let Some(s) = iq.take() {
                            warn!("Eski I/Q akışı kapatılıyor");
                            s.close();
                        }
                    }
                    dev = Some((vid, pid));
                    if shared::QMX_OFF.load(std::sync::atomic::Ordering::SeqCst) {
                        shared::save_qmx_off(nvs_part.clone(), false);
                    }
                    cat_retry = Some(Instant::now() + Duration::from_millis(1500));
                }
                Ev::UacRx { addr, iface } => {
                    iq_retry.push((addr, iface, 0, Instant::now()));
                }
                Ev::UacGone(h) => {
                    if iq.as_ref().is_some_and(|s| s.handle() == h) {
                        iq.take().unwrap().close();
                    }
                    info!("Ses arayüzü çıkarıldı");
                    iq_retry.clear();
                    *stats.lock().unwrap() = IqStats::default();
                    audio_ifaces.clear();
                    dev = None;
                    dial = None;
                    qmx_sm = None;
                    txm = meters::TxMeter::new();
                }
                Ev::CdcGone(h) => {
                    if cat.as_ref().is_some_and(|c| c.handle() == h) {
                        cat.take().unwrap().close();
                    }
                    info!("CAT portu çıkarıldı");
                    usb::CAT_RX.lock().unwrap().clear();
                }
            }
        }

        // I/Q akışını aç; olmazsa (bellek anlık azalmış olabilir) birkaç kez yeniden dene
        if let Some(k) = iq_retry.iter().position(|r| Instant::now() >= r.3) {
            let (addr, iface, n, _) = iq_retry.remove(k);
            match IqStream::open(addr, iface, stats.clone()) {
                Ok(s) => {
                    audio_ifaces.push(iface);
                    iq = Some(s)
                }
                Err(e) => {
                    warn!("I/Q akışı açılamadı ({}. deneme): {e:#} (boş iç RAM {} B)", n + 1, free_internal());
                    if n < 4 && !e.to_string().starts_with("ses aygıtı") {
                        iq_retry.push((addr, iface, n + 1, Instant::now() + Duration::from_secs(2)));
                    }
                }
            }
        }

        // QMX yokken USB portu 6 sn'de bir kapatılıp açılır: başarısız bir tanıma
        // denemesinden sonra port, QMX kapatılıp açılsa bile yeni bağlantıyı görmüyor
        // (hub varsa seyrek: her seferinde hub'daki bütün aygıtlar yeniden tanınıyor)
        let kick_s = if usb::HUB.load(std::sync::atomic::Ordering::Relaxed) { 25 } else { 6 };
        if dev.is_none() && boot.elapsed() >= Duration::from_secs(8) && last_kick.elapsed() >= Duration::from_secs(kick_s) {
            last_kick = Instant::now();
            kicks += 1;
            if kicks % 10 == 1 {
                info!("QMX yok: USB portu yeniden açılıyor ({kicks}. kez)");
            }
            usb::kick_port();
        }

        // Tanı: iç bellek (USB ve WiFi buradan pay alır; biterse QMX bağlanamaz)
        if last_mem.elapsed() >= Duration::from_secs(if boot.elapsed().as_secs() < 120 { 5 } else { 60 }) {
            last_mem = Instant::now();
            let (free, big) = unsafe {
                use esp_idf_svc::sys::*;
                let c = MALLOC_CAP_INTERNAL | MALLOC_CAP_DMA;
                (heap_caps_get_free_size(c), heap_caps_get_largest_free_block(c))
            };
            let (pf, pb) = unsafe {
                use esp_idf_svc::sys::*;
                (heap_caps_get_free_size(MALLOC_CAP_SPIRAM) / 1024, heap_caps_get_largest_free_block(MALLOC_CAP_SPIRAM) / 1024)
            };
            info!("Bellek: iç DMA {free} B, en büyük blok {big} B, PSRAM {pf} KB, en büyük blok {pb} KB, port tazeleme {kicks}");
        }

        // QMX sessizce kopmuş olabilir: takılı sanılırsa port da tazelenmiyor
        if dev.is_some() && last_present.elapsed() >= Duration::from_secs(1) {
            last_present = Instant::now();
            absent = if usb::qmx_present() { 0 } else { absent + 1 };
            if absent >= 3 {
                warn!("QMX USB'den koptu");
                stale = true;
                iq_retry.clear();
                absent = 0;
                dev = None;
                dial = None;
                qmx_sm = None;
                txm = meters::TxMeter::new();
                cat_retry = None;
                last_kick = Instant::now();
            }
        }

        // CAT portunu bul ve I/Q modunu aç
        if cat.is_none() && cat_retry.is_some_and(|t| Instant::now() >= t) {
            cat_retry = None;
            for iface in (0..8u8).filter(|i| !audio_ifaces.contains(i)) {
                if let Ok(c) = Cat::open(iface) {
                    info!("CAT portu açıldı: arayüz {iface}");
                    let _ = c.send("Q9 1;");
                    FreeRtos::delay_ms(200);
                    let _ = c.send("Q9;FA;MD;");
                    cat = Some(c);
                    break;
                }
            }
            // Bir kez denemek yetmeyebilir (QMX yeni açılıyor, USB kanalı dolu)
            if cat.is_none() && dev.is_some() {
                warn!("CAT portu açılamadı, 3 sn sonra yeniden denenecek");
                cat_retry = Some(Instant::now() + Duration::from_secs(3));
            }
        }

        // Frekans ve modu yarım saniyede bir sor
        let t_cat0 = Instant::now();
        if let Some(c) = cat.as_ref() {
            if last_poll.elapsed() >= Duration::from_millis(500) {
                last_poll = Instant::now();
                polls += 1;
                // 5 sn'de bir I/Q modunu da doğrula (QMX menüsü ya da MU; kapatabilir)
                // 5 sn'de bir I/Q modunu ve filtre genişliğini, CW'de ayrıca
                // CW offset'i sor (QMX'in menüsünden değiştirilebilir)
                let is_cw = mode.starts_with("CW");
                let q = match polls % 10 {
                    0 => "FA;MD;TQ;Q9;FW;",
                    5 if is_cw => "FA;MD;TQ;MMCW|CW offset;",
                    _ => "FA;MD;TQ;",
                };
                let _ = c.send(q);
            }
            // "MM700;": QMX'in CW offset'i (500..950 Hz)
            if let Some(v) = cat_value("MM").and_then(|v| v.trim().parse::<u32>().ok()) {
                if (500..=950).contains(&v) && v != cw_offset {
                    info!("QMX CW offset: {v} Hz");
                    cw_offset = v;
                }
            }
            if let Some(q) = cat_value("Q9") {
                iq_on = q.trim() == "1";
                // QMX menüsü ya da bazı komutlar I/Q modunu kapatabilir: yeniden aç
                if !iq_on && last_q9_fix.elapsed() >= Duration::from_secs(4) {
                    warn!("QMX I/Q modu kapanmış, yeniden açılıyor");
                    let _ = c.send("Q9 1;Q9;");
                    last_q9_fix = Instant::now();
                }
            }
            if Instant::now() >= hold_dial_until {
                // FA yanıtı 11 hanedir; tampon kırpılınca yarım kalan "FA0" gibi
                // parçalar 0 Hz okunuyordu
                if let Some(f) = cat_value("FA")
                    .filter(|v| v.len() == 11)
                    .and_then(|v| v.parse::<u64>().ok())
                {
                    // Tanı: QMX'in bildirdiği frekans büyük ölçüde değiştiyse kayda yaz
                    if dial.is_some_and(|d| d.abs_diff(f) > 100_000) {
                        info!("QMX frekansı (CAT FA): {} → {}", ui::fmt_freq(dial.unwrap()), ui::fmt_freq(f));
                    }
                    dial = Some(f);
                }
            }
            if Instant::now() >= hold_mode_until {
                if let Some(m) = cat_value("MD") {
                    mode = mode_name(&m).to_string();
                }
            }
            let fw_raw = cat_value("FW");
            if fw_raw != last_fw_raw {
                info!("QMX FW yanıtı: {:?}", fw_raw);
                last_fw_raw = fw_raw.clone();
            }
            fw = fw_raw.and_then(|v| v.trim().parse::<u32>().ok()).filter(|&w| (50..=10_000).contains(&w));

            // S-metre (SM; 0 = −127 dBm, 1 dB adım) 4 kez/s. İbre gibi: anında
            // yükselir, yavaş düşer. Gönderirken güç ve SWR 5 kez/s sorulur.
            // Yanıtlar okununca tampondan silinir: eski değer yeniden okunmasın.
            let tx_shown = txm.shown(Instant::now());
            if !tx_shown && last_sm.elapsed() >= Duration::from_millis(250) {
                last_sm = Instant::now();
                let _ = c.send("SM;");
            }
            if let Some(v) = cat_take("SM").and_then(|v| v.trim().parse::<u32>().ok()).filter(|&v| v < 200) {
                let v = v as f32 - 127.0;
                let v = match qmx_sm {
                    Some((s, _)) if v < s => s + (v - s) * 0.4,
                    _ => v,
                };
                qmx_sm = Some((v, Instant::now()));
            }
            if tx_shown && last_meter_poll.elapsed() >= Duration::from_millis(200) {
                last_meter_poll = Instant::now();
                let _ = c.send("SW;PC;TQ;");
            }
            let raw = (cat_take("TQ"), cat_take("PC"), cat_take("SW"));
            if raw.0.is_some() || raw.1.is_some() || raw.2.is_some() {
                if raw != tx_raw {
                    info!("QMX TX yanıtı: TQ {:?} PC {:?} SW {:?}", raw.0, raw.1, raw.2);
                    tx_raw = raw.clone();
                }
                if let Some(t) = &raw.0 {
                    txm.set_on(t.trim() == "1", Instant::now());
                    if txm.shown(Instant::now()) != tx_shown {
                        last_hdr = Instant::now() - Duration::from_secs(1);
                    }
                }
                // PC onda bir W, SW yüzde bir (QMX+ 1_04_015'te doğrulandı)
                if let Some(v) = raw.1 {
                    txm.set_pwr(scaled(&v, 10.0).filter(|p| (0.0..=20.0).contains(p)), Instant::now());
                }
                if let Some(v) = raw.2 {
                    txm.set_swr(scaled(&v, 100.0).filter(|s| (1.0..100.0).contains(s)));
                }
            }
        }
        t_cat += t_cat0.elapsed().as_micros() as u64;
        // CW'de QMX, LO'yu CW offset kadar daha aşağı koyar: ayar frekansı
        // ana bantta 12000 + CW offset'tedir (diğer modlarda 12000)
        let if_hz = ui::LO_OFFSET + if mode.starts_with("CW") { cw_offset as i64 } else { 0 };
        if if_hz != ui.view().if_hz {
            info!("IF {if_hz} Hz ({mode})");
            dsp::IF_HZ.store(if_hz as u32, std::sync::atomic::Ordering::Relaxed);
            ui.set_if(&mut fb, if_hz);
            scale_for = None;
        }
        ui.set_passband(ui::passband(&mode, fw));

        // Web'den sayfa değiştirme (uzaktan ekran denetimi)
        let mut close_sub = false;
        let mut want_zoom: Option<u32> = None;
        match shared::GOTO.swap(0, std::sync::atomic::Ordering::SeqCst) {
            1 if meters_open => close_sub = true,
            g @ (2 | 3) => goto_sub = Some(if g == 3 { meters::Tab::Prop } else { meters::Tab::Meters }),
            _ => {}
        }

        // Dokunma: üst şerit ve tuşlar pencereleri açar; spektrum/şelalede
        // sürükleyip bırakınca ayar. Web'den gelen dokunuş da aynı yoldan geçer.
        let t_touch0 = Instant::now();
        let mut open: Option<Pop> = None;
        let mut close = false;
        let mut redraw = false;
        let mut reskin = false;
        // Gidilecek frekans ve (verildiyse) QMX mod kodu
        let mut tune: Option<(u64, Option<u8>)> = None;
        let ev = if tap_release {
            tap_release = false;
            Some(None)
        } else {
            match shared::TAP.swap(u32::MAX, std::sync::atomic::Ordering::SeqCst) {
                u32::MAX => tp
                    .as_mut()
                    .and_then(|t| t.poll(&mut i2c))
                    .map(|p| p.map(|(x, y)| (x as i32, y as i32))),
                v => {
                    tap_release = true;
                    pressed = false;
                    swallow = false;
                    Some(Some(((v >> 16) as i32, (v & 0xFFFF) as i32)))
                }
            }
        };
        match ev {
            Some(Some((x, y))) if meters_open => {
                match meters::tab_at(x, y).filter(|_| !pressed) {
                    Some(meters::Tab::Back) => {
                        close_sub = true;
                        swallow = true;
                    }
                    Some(t) if t != sub_tab => {
                        info!("Sayfa: {t:?}");
                        sub_tab = t;
                        open_sub(&mut fb, &mut ui, sub_tab, &mut meters, &mut prop);
                    }
                    _ => {}
                }
                pressed = true;
            }
            Some(Some(_)) if swallow || (pop != Pop::None && pressed) => pressed = true,
            Some(Some((x, y))) if pop != Pop::None => {
                pressed = true;
                if popups::closes(pop, x, y) {
                    close = true;
                    // Başka bir pencerenin tuşuna basıldıysa doğrudan o açılır
                    open = match ui::key_at(x, y) {
                        _ if pop == Pop::Display => None,
                        Some(ui::Key::Band) if pop != Pop::Band => Some(Pop::Band),
                        Some(ui::Key::Mode) if pop != Pop::Mode => Some(Pop::Mode),
                        Some(ui::Key::Menu) if pop != Pop::Menu => Some(Pop::Menu),
                        _ => None,
                    };
                } else {
                    match pop {
                        Pop::Menu => match popups::menu_hit(x, y) {
                            Some(MenuItem::Meters) => goto_sub = Some(meters::Tab::Meters),
                            Some(MenuItem::Prop) => goto_sub = Some(meters::Tab::Prop),
                            Some(MenuItem::Keypad) => open = Some(Pop::Keypad),
                            Some(MenuItem::Memory) => open = Some(Pop::Memory),
                            Some(MenuItem::Display) => open = Some(Pop::Display),
                            Some(MenuItem::Station) => open = Some(Pop::Station),
                            Some(MenuItem::About) => open = Some(Pop::About),
                            None => {}
                        },
                        Pop::Band => match popups::band_hit(x, y) {
                            Some(popups::BAND_KEYPAD) => open = Some(Pop::Keypad),
                            Some(i) => {
                                info!("Band {} m", bands::BANDS[i].name);
                                tune = Some((band_mem.get(i), None));
                                close = true;
                            }
                            None => {}
                        },
                        Pop::Mode => {
                            if let (Some(m), Some(c)) = (popups::mode_hit(x, y), cat.as_ref()) {
                                info!("Mod: {m}");
                                usb::CAT_RX.lock().unwrap().clear();
                                let _ = c.send(&format!("MD{};MD;FW;", mode_code(m)));
                                mode = m.to_string();
                                fw = None;
                                hold_mode_until = Instant::now() + Duration::from_millis(800);
                                close = true;
                            }
                        }
                        Pop::Keypad => match popups::keypad_hit(x, y) {
                            Some(KeypadHit::Char('.')) if typed.contains('.') => {}
                            Some(KeypadHit::Char(ch)) => {
                                if typed.len() < 9 {
                                    typed.push(ch);
                                }
                                redraw = true;
                            }
                            Some(KeypadHit::Del) => {
                                typed.pop();
                                redraw = true;
                            }
                            Some(KeypadHit::Clear) => {
                                typed.clear();
                                redraw = true;
                            }
                            Some(KeypadHit::Tune) => {
                                if let Some(f) = popups::parse_freq(&typed) {
                                    tune = Some((f, None));
                                    close = true;
                                }
                            }
                            Some(KeypadHit::Memories) => open = Some(Pop::Memory),
                            None => {}
                        },
                        Pop::Memory => match popups::memory_hit(x, y) {
                            Some(MemHit::Op(o)) => {
                                mem_op = if mem_op == o { MemOp::Recall } else { o };
                                redraw = true;
                            }
                            Some(MemHit::Slot(i)) => {
                                match (mem_op, slots.list[i], dial) {
                                    (MemOp::Recall, Some((f, m)), _) => {
                                        tune = Some((f, (m > 0).then_some(m)));
                                        close = true;
                                    }
                                    (MemOp::Erase, ..) => slots.set(i, None),
                                    (_, _, Some(d)) => slots.set(i, Some((d, mode_code(&mode)))),
                                    _ => {}
                                }
                                mem_op = MemOp::Recall;
                                redraw = true;
                            }
                            None => {}
                        },
                        Pop::Display => {
                            let mut s = ui.settings();
                            match popups::settings_hit(x, y) {
                                Some(SettingsHit::Step(i, up)) => s.step(i, up),
                                Some(SettingsHit::Reset) => s = settings::Settings::default(),
                                None => {}
                            }
                            if s != ui.settings() {
                                reskin = ui.apply_settings(s);
                                settings_dirty = Some(Instant::now());
                                redraw = true;
                            }
                        }
                        Pop::Station => {
                            redraw = true;
                            match popups::station_hit(x, y) {
                                StationHit::Key(ch) if st_call.len() < 12 => st_call.push(ch),
                                StationHit::Del => {
                                    st_call.pop();
                                }
                                StationHit::Hour(up) => st_hh = (st_hh + if up { 1 } else { 23 }) % 24,
                                StationHit::Min(up) => st_mm = (st_mm + if up { 1 } else { 59 }) % 60,
                                StationHit::SetTime => {
                                    shared::set_manual_time(st_hh, st_mm);
                                    notice = Some((format!("Clock set to {st_hh:02}:{st_mm:02}:00 UTC"), Instant::now()));
                                }
                                StationHit::Save if st_call.is_empty() || shared::valid_call(&st_call) => {
                                    shared::save_call(nvs_part.clone(), &st_call);
                                    #[cfg(feature = "online")]
                                    dx::RELOAD.store(true, std::sync::atomic::Ordering::SeqCst);
                                    close = true;
                                }
                                StationHit::Save => notice = Some(("Invalid callsign".into(), Instant::now())),
                                StationHit::Cancel => close = true,
                                _ => {}
                            }
                        }
                        Pop::About | Pop::None => {}
                    }
                }
                last_hdr = Instant::now() - Duration::from_secs(1);
            }
            Some(Some((x, y))) => {
                // FT8 listesinin üstü ayar alanı değildir
                let tune_end = if panel == ui::Panel::Ft8 { ui::WF_Y } else { ui::WF_Y + ui::WF_H } as i32;
                if (ui::SPEC_Y as i32..tune_end).contains(&y) {
                    if dial.is_some() && (drag_x.is_some() || !pressed) {
                        if drag_x.is_none() {
                            drag_start = Some((x, y));
                        }
                        drag_x = Some(x);
                        ui.set_cursor(Some(x as usize));
                    }
                } else if !pressed {
                    match ui::top_at(x, y) {
                        Some(TopHit::Freq) => open = Some(Pop::Keypad),
                        Some(TopHit::Mode) => open = Some(Pop::Mode),
                        // Son üç basamak: imleç 100 Hz → 10 Hz → 1 kHz → 100 Hz
                        Some(TopHit::Step) => {
                            step = Some(match step.unwrap_or(snap_step(&mode)) {
                                100 => 10,
                                10 => 1000,
                                _ => 100,
                            });
                            last_hdr = Instant::now() - Duration::from_secs(1);
                        }
                        Some(TopHit::Meter) => goto_sub = Some(meters::Tab::Meters),
                        Some(TopHit::Clock) => open = Some(Pop::Station),
                        None => {}
                    }
                    if let Some(k) = ui::key_at(x, y) {
                        info!("Tuş: {k:?}");
                        match k {
                            ui::Key::Band => open = Some(Pop::Band),
                            ui::Key::Mode => open = Some(Pop::Mode),
                            ui::Key::Menu => open = Some(Pop::Menu),
                            // ×1 → ×2 → ×4 → ×8 → ×16 → ×1
                            ui::Key::Zoom => {
                                let z = ui.view().zoom;
                                want_zoom = Some(if z >= 16 { 1 } else { z * 2 });
                            }
                            ui::Key::Cw | ui::Key::Ft8 => {
                                // CW ve FT8 aynı anda açık olmaz. FT8 tuşu üç durum
                                // arasında döner: liste → şelale + etiketler → kapalı.
                                (panel, ft8_mode) = match k {
                                    ui::Key::Cw if panel == ui::Panel::Cw => (ui::Panel::None, 0),
                                    ui::Key::Cw => (ui::Panel::Cw, 0),
                                    _ => match ft8_mode {
                                        0 => (ui::Panel::Ft8, 1),
                                        1 => (ui::Panel::None, 2),
                                        _ => (ui::Panel::None, 0),
                                    },
                                };
                                // FT8 şelalesine geçerken ×16: ayarın 0..3 kHz üstü tüm ekranı kaplar
                                // Şelaleden çıkınca önceki büyütmeye dönülür
                                if ft8_mode == 2 {
                                    zoom_back = Some(ui.view().zoom);
                                    want_zoom = Some(16).filter(|z| *z != ui.view().zoom);
                                } else if let Some(z) = zoom_back.take() {
                                    want_zoom = Some(z).filter(|_| ui.view().zoom == 16 && z != 16);
                                }
                                cw::ON.store(panel == ui::Panel::Cw, std::sync::atomic::Ordering::Relaxed);
                                ft8::ON.store(ft8_mode > 0, std::sync::atomic::Ordering::Relaxed);
                                if panel == ui::Panel::Cw {
                                    cw::TEXT.lock().unwrap().clear();
                                }
                                ui.set_panel(&mut fb, panel);
                                ui.set_ft8_key(match ft8_mode {
                                    1 => "list",
                                    2 => "WF",
                                    _ => "off",
                                });
                                ui.draw_keys(&mut fb, &keys_active(panel, ft8_mode, pop));
                                cw_drawn = None;
                                ft8_drawn = None;
                            }
                        }
                    }
                }
                pressed = true;
            }
            Some(None) => {
                pressed = false;
                swallow = false;
                let start = drag_start.take();
                if let (Some(x), Some(d)) = (drag_x.take(), dial) {
                    // Bir etikete kısa dokunuş: tam o istasyonun frekansına git
                    let on_label = start
                        .filter(|&(sx, _)| (sx - x).abs() < 12)
                        .and_then(|(sx, sy)| ui.label_at(sx, sy));
                    let f = on_label.unwrap_or_else(|| snap_freq(step.unwrap_or(snap_step(&mode)), ui.view().x_to_freq(x, d)));
                    info!("Dokunarak ayar: {}", ui::fmt_freq(f));
                    tune = Some((f, None));
                }
                ui.set_cursor(None);
            }
            None => {}
        }

        // Tek yerden ayar: spektrum, band, tuş takımı ve hafızalar buraya gelir
        if let (Some((f, md)), Some(c), Some(d)) = (tune, cat.as_ref(), dial) {
            let (from, to) = (bands::band_of(d), bands::band_of(f));
            usb::CAT_RX.lock().unwrap().clear();
            let _ = match md {
                Some(m) => c.send(&format!("FA{f:011};MD{m};MD;FW;")),
                None => c.send(&format!("FA{f:011};")),
            };
            if let Some(m) = md {
                mode = mode_name(&m.to_string()).to_string();
                fw = None;
                hold_mode_until = Instant::now() + Duration::from_millis(900);
            }
            dial = Some(f);
            hold_dial_until = Instant::now() + Duration::from_millis(900);
            last_hdr = Instant::now() - Duration::from_secs(1);
            if from != to || d.abs_diff(f) > 48_000 {
                // Ayrılan bandın frekansını hatırla; QMX'in geçip geçmediğine bakılır
                if let Some(cur) = from {
                    band_mem.set(cur, d);
                }
                band_check = to.map(|i| (i, Instant::now()));
                // Eski bandın şelalesi ve tepeleri yeni frekanslarla karışmasın
                ui.clear_waterfall(&mut fb);
                ui.reset_peak();
            }
        }

        // QMX bağlı değilken frekans ve mod pencereleri açılmaz
        if dial.is_none() && matches!(open, Some(Pop::Band | Pop::Mode | Pop::Keypad | Pop::Memory)) {
            open = None;
            notice = Some(("Connect the QMX first".into(), Instant::now()));
        }
        if close || goto_sub.is_some() || open.is_some() {
            if pop.hides() && open.is_none_or(|p| !p.hides()) && goto_sub.is_none() {
                ui.clear_spectrum(&mut fb);
            }
            if pop.covers() && open.is_none_or(|p| !p.covers()) && goto_sub.is_none() {
                // Pencerenin altındaki alanı ve panel düzenini yeniden kur
                ui.set_covered(false);
                ui.set_panel(&mut fb, ui::Panel::None);
                ui.set_panel(&mut fb, panel);
                ui.clear_waterfall(&mut fb);
                cw_drawn = None;
                ft8_drawn = None;
            }
            ui.set_spectrum_hidden(false);
            scale_for = None;
            swallow = true;
            pop = Pop::None;
            if goto_sub.is_none() {
                ui.draw_keys(&mut fb, &keys_active(panel, ft8_mode, pop));
            }
        }
        if let Some(p) = open {
            info!("Pencere: {p:?}");
            pop = p;
            redraw = true;
            typed.clear();
            mem_op = MemOp::Recall;
            ui.set_spectrum_hidden(p.hides());
            ui.set_covered(p.covers());
            ui.draw_keys(&mut fb, &keys_active(panel, ft8_mode, pop));
            if p == Pop::Station {
                open_station(&mut st_call, &mut st_hh, &mut st_mm);
            }
        }
        if reskin {
            // Renk düzeni değişti: her şey yeni renklerle baştan
            ui.repaint(&mut fb);
            ui.set_panel(&mut fb, panel);
            cw_drawn = None;
            ft8_drawn = None;
        }
        if redraw && pop != Pop::None {
            let set = ui.settings();
            ui.popup(&mut fb, pop.rows(), |l| match pop {
                Pop::Menu => popups::draw_menu(l),
                Pop::Band => {
                    let freqs: Vec<u64> = (0..bands::BANDS.len())
                        // Bulunulan bantta kayıt değil, o anki frekans
                        .map(|i| dial.filter(|d| bands::band_of(*d) == Some(i)).unwrap_or_else(|| band_mem.get(i)))
                        .collect();
                    popups::draw_band(l, dial.and_then(bands::band_of), band_mem.missing(), &freqs)
                }
                Pop::Mode => popups::draw_mode(l, &mode, &filter_text(&mode, fw)),
                Pop::About => popups::draw_about(l, &about_info()),
                Pop::Keypad => popups::draw_keypad(l, &typed),
                Pop::Memory => popups::draw_memory(l, &slots.list, mem_op, mode_name),
                Pop::Display => popups::draw_settings(l, &set),
                Pop::Station => popups::draw_station(l, &st_call, st_hh, st_mm),
                Pop::None => {}
            });
            if pop == Pop::Display {
                ui.take_bar();
                popups::draw_settings_bar(&mut fb);
            }
        }
        if let Some(t) = goto_sub.take() {
            info!("Alt sayfa açıldı: {t:?}");
            sub_tab = t;
            meters_open = true;
            ui.suspend();
            ui.set_covered(true);
            open_sub(&mut fb, &mut ui, sub_tab, &mut meters, &mut prop);
            swallow = true;
        }
        t_touch += t_touch0.elapsed().as_micros() as u64;

        // Seçilen banda 1,5 sn içinde geçilmediyse QMX o bandı desteklemiyor:
        // işaretle (band penceresinde soluk) ve üst şeritte uyar
        if let Some((i, t)) = band_check {
            // QMX bağlantısı koptuysa karar verilmez (yanlışlıkla "yok" işaretlenmesin)
            if cat.is_none() || dial.is_none() {
                band_check = None;
            } else if t.elapsed() >= Duration::from_millis(1500) {
                band_check = None;
                let mask = band_mem.missing();
                let now_in = dial.and_then(bands::band_of) == Some(i);
                let new = if now_in { mask & !(1 << i) } else { mask | (1 << i) };
                if !now_in {
                    warn!("QMX {} m bandına geçmedi", bands::BANDS[i].name);
                    notice = Some((format!("QMX: {} m not available", bands::BANDS[i].name), Instant::now()));
                    last_hdr = Instant::now() - Duration::from_secs(1);
                }
                if new != mask {
                    band_mem.set_missing(new);
                }
            }
        }

        // Büyütme değişimi (ZOOM tuşu ya da FT8 şelalesine geçiş)
        if let Some(z) = want_zoom.take() {
            info!("Büyütme x{z}");
            dsp::ZOOM.store(z, std::sync::atomic::Ordering::Relaxed);
            ui.set_zoom(&mut fb, z);
            scale_for = None;
            ui.draw_keys(&mut fb, &keys_active(panel, ft8_mode, pop));
            cw_drawn = None;
            ft8_drawn = None;
        }
        // FT8 açıkken büyütülmüş görünümün ortası ayar + 1500 Hz (USB tarafı;
        // LSB'de −1500): dijital bant ekranın ortasına gelir
        let ofs: i64 = if ft8_mode == 0 {
            0
        } else {
            match mode.as_str() {
                "USB" | "DIGI" => 1500,
                "LSB" | "DIGI-R" => -1500,
                _ => 0,
            }
        };
        if ofs != ui.view().ofs && !meters_open {
            info!("Görünüm kayması {ofs:+} Hz");
            dsp::ZOOM_OFS.store(ofs as i32, std::sync::atomic::Ordering::Relaxed);
            ui.set_ofs(&mut fb, ofs);
            scale_for = None;
        }

        // Alt sayfadan panadapter'a dönüş: ekranı baştan kur
        if close_sub && meters_open {
            info!("Alt sayfa kapandı");
            meters_open = false;
            ui.set_covered(false);
            ui.repaint(&mut fb);
            ui.set_panel(&mut fb, panel);
            ui.draw_keys(&mut fb, &keys_active(panel, ft8_mode, pop));
            scale_for = None;
            cw_drawn = None;
            ft8_drawn = None;
            last_hdr = Instant::now() - Duration::from_secs(1);
        }

        // Yeni spektrum geldiyse çiz
        let spec = {
            let s = dsp::SPECTRUM.lock().unwrap();
            (s.seq != last_seq && !s.db.is_empty()).then(|| {
                spectra += s.seq.wrapping_sub(last_seq).min(1000);
                last_seq = s.seq;
                (s.db.clone(), s.zoom, s.center_hz, s.bin_hz)
            })
        };
        if let Some((mut db, szoom, center_hz, bin_hz)) = spec {
            if szoom == 1 && last_peaks.elapsed() >= Duration::from_secs(10) {
                last_peaks = Instant::now();
                log_peaks(&db, dial);
                info!("LO: {}", ui.lo_report());
            }
            // S-metre: geçiş bandındaki en güçlü bin (SSB/DIGI varsayılanı 2.7 kHz)
            let (a, b) = ui::passband(&mode, fw).unwrap_or((0, 2700));
            let ifh = ui.view().if_hz;
            let p = dsp::peak_in(&db, center_hz, bin_hz, ifh + a, ifh + b);
            let v = match smeter {
                Some(s) if p < s => s + (p - s) * 0.15, // yavaş düşüş
                _ => p,                                 // anında yükseliş
            };
            smeter = Some(v);
            shared::SMETER_DBFS_TENTHS
                .store((v * 10.0) as i32, std::sync::atomic::Ordering::Relaxed);

            // Tam pencere ya da alt sayfa açıkken spektrum/şelale çizilmez
            if !(pop.covers() && pop.hides()) && !meters_open {
                let t0 = Instant::now();
                ui.frame(&mut fb, &mut db, szoom, dial);
                draw_us += t0.elapsed().as_micros() as u64;
                frames += 1;
            }
        }

        if meters_open && sub_tab == meters::Tab::Prop {
            if let Some(p) = prop.as_mut() {
                p.update(&mut fb);
            }
        }
        if meters_open && sub_tab == meters::Tab::Meters {
            if let Some(m) = meters.as_mut() {
                let s = stats.lock().unwrap().clone();
                let cal = shared::CAL_TENTHS.load(std::sync::atomic::Ordering::Relaxed) as f32 / 10.0;
                let data = meters::Data {
                    dbm: s_dbm(qmx_sm, smeter.filter(|_| s.running && iq_on), cal),
                    tx: txm.shown(Instant::now()),
                    pwr: txm.pwr(),
                    swr: txm.swr(),
                };
                m.update(&mut fb, &data);
            }
        }
        // Ölçek alanını örten pencere açıkken çizilmez
        if !pop.hides() && !meters_open && scale_for != Some(dial) {
            ui.scale(&mut fb, dial);
            scale_for = Some(dial);
        }
        // CW paneli: metin ya da durum değiştiyse yeniden çiz
        if panel == ui::Panel::Cw && !pop.covers() && !meters_open {
            let now = (cw::TEXT.lock().unwrap().clone(), *cw::STAT.lock().unwrap(), dial);
            if cw_drawn.as_ref() != Some(&now) {
                ui.draw_cw_panel(&mut fb, &now.0, &now.1, now.2);
                cw_drawn = Some(now);
            }
        }
        // FT8 listesi: yeni çözüm geldiyse ya da saat durumu değiştiyse
        ft8::DIAL.store(dial.unwrap_or(0) as u32, std::sync::atomic::Ordering::Relaxed);
        if ft8_mode > 0 && !pop.covers() && !meters_open {
            let st = ft8::STATUS.lock().unwrap().clone();
            let now = (ft8::GEN.load(std::sync::atomic::Ordering::SeqCst), st.time_ok);
            if ft8_drawn != Some(now) {
                let msgs = ft8::MSGS.lock().unwrap().clone();
                let mycall = shared::MYCALL.lock().unwrap().clone();
                if panel == ui::Panel::Ft8 {
                    ui.draw_ft8_panel(&mut fb, &msgs, &st, &mycall);
                }
                // Son dilimde çözülen istasyonlar spektrumda etiketlenir
                ft8_labels = msgs
                    .iter()
                    .filter(|m| m.slot == st.last_slot && m.dial != 0)
                    .filter_map(|m| {
                        let call = m.sender()?;
                        let color = if !mycall.is_empty() && m.text.contains(mycall.as_str()) {
                            gfx::th().mine
                        } else if m.text.starts_with("CQ ") {
                            gfx::th().cq
                        } else {
                            gfx::th().other
                        };
                        Some(ui::Label { rf: m.dial + m.freq as u64, text: call, color })
                    })
                    .collect();
                ft8_drawn = Some(now);
                labels_t = Instant::now() - Duration::from_secs(1);
            }
        } else if ft8_mode == 0 {
            ft8_labels.clear();
        }
        // Spektrum etiketleri: FT8 çözümleri + görünür aralıktaki DX cluster spotları
        if labels_t.elapsed() >= Duration::from_millis(500) {
            labels_t = Instant::now();
            let mut labels = ft8_labels.clone();
            if let Some(d) = dial {
                let v = ui.view();
                let c = v.center(d);
                let half = v.px_to_hz(ui::W_HALF);
                let lo = (c - half).max(0) as u64;
                let hi = (c + half).max(0) as u64;
                #[cfg(feature = "online")]
                for s in dx::in_range(lo, hi) {
                    if !labels.iter().any(|l| l.text == s.call) {
                        labels.push(ui::Label { rf: s.freq_hz, text: s.call, color: gfx::th().dx });
                    }
                }
                #[cfg(not(feature = "online"))]
                let _ = (lo, hi);
            }
            ui.set_labels(labels);
        }
        if settings_dirty.is_some_and(|t| t.elapsed() >= Duration::from_secs(2)) {
            set_store.save(&ui.settings());
            info!("Görüntü ayarları kaydedildi: {:?}", ui.settings());
            settings_dirty = None;
            scale_for = None;
        }

        // Sürüklerken üst şerit gidilecek frekansı gösterir ve daha sık yenilenir
        let hdr_ms = if drag_x.is_some() { 60 } else { 200 };
        if (!meters_open || sub_tab == meters::Tab::Meters) && last_hdr.elapsed() >= Duration::from_millis(hdr_ms) {
            let t_head0 = Instant::now();
            last_hdr = Instant::now();
            let s = stats.lock().unwrap().clone();
            if cat.is_none() {
                iq_on = false;
            }
            let ok = dev.is_some() && s.running && iq_on;
            let ota = shared::OTA.load(std::sync::atomic::Ordering::Relaxed);
            let (links, net_text, ip) = net_info();
            // Adres alınınca birkaç saniye gösterilir; sonra MENU penceresinde
            if !ip.is_empty() && ip != ip_shown {
                notice = Some((format!("WiFi: {ip}"), Instant::now() + Duration::from_secs(10)));
                ip_shown = ip;
            }
            if notice.as_ref().is_some_and(|(_, t)| t.elapsed() >= Duration::from_secs(5)) {
                notice = None;
            }
            let up = boot.elapsed().as_secs();
            let msg = if (1..=101).contains(&ota) {
                Some((format!("Updating: {}%", ota.min(100)), "do not switch off".to_string()))
            } else if let Some((n, _)) = notice.as_ref() {
                Some((n.clone(), String::new()))
            } else if dev.is_none() {
                Some(if shared::QMX_OFF.load(std::sync::atomic::Ordering::Relaxed) {
                    ("QMX is switched off".to_string(), "hold its VOL knob to start it".to_string())
                } else if up % 10 >= 5 && !net_text.is_empty() {
                    (if links[1] == 1 { wifi_title() } else { "Waiting for the QMX".to_string() }, net_text)
                } else {
                    ("Waiting for the QMX".to_string(), "switch the QMX off and on once".to_string())
                })
            } else if !s.running {
                Some(("No I/Q stream".to_string(), "switch the QMX off and on once".to_string()))
            } else if !iq_on {
                Some(("QMX I/Q mode is off".to_string(), "switching it on...".to_string()))
            } else if links[1] == 1 && up < 180 && up % 10 >= 5 {
                // Kurulum ağı açıkken ilk 3 dakika hatırlatılır
                Some((wifi_title(), net_text))
            } else {
                None
            };
            let cal = shared::CAL_TENTHS.load(std::sync::atomic::Ordering::Relaxed) as f32 / 10.0;
            ui.set_cal(cal);
            let hdr = ui::Hdr {
                dial: match (drag_x, dial) {
                    (Some(x), Some(d)) => Some(snap_freq(step.unwrap_or(snap_step(&mode)), ui.view().x_to_freq(x, d))),
                    _ => dial,
                },
                step: step.unwrap_or(snap_step(&mode)),
                mode: mode.clone(),
                filter: filter_short(&mode, fw),
                msg,
                smeter: s_dbm(qmx_sm, smeter.filter(|_| ok), cal).map(|v| v.round() as i32),
                tx: txm.shown(Instant::now()).then(|| (txm.pwr().map(|p| (p * 10.0).round() as i32), txm.swr().map(|s| (s * 100.0).round() as i32))),
                links: [if ok { 2 } else { dev.is_some() as u8 }, links[1], links[2]],
                utc: utc_now(),
            };
            ui.header(&mut fb, &hdr);
            t_head += t_head0.elapsed().as_micros() as u64;
        }

        if perf_t.elapsed() >= Duration::from_secs(10) {
            if frames > 0 {
                let (spec_ms, wf_ms, lines) = ui.take_timing();
                let (iq_rate, iq_load) = {
                    let s = stats.lock().unwrap();
                    (s.rate, s.load)
                };
                let line = format!(
                    "{:.1} fps of {:.1}, I/Q {:.0}/s (core load {}%), frame {:.1} ms (spectrum {:.1}, wf line {:.1}), cat {} touch {} header {} ms/s, max loop gap {} ms, internal RAM free {} B",
                    frames as f32 / perf_t.elapsed().as_secs_f32(),
                    spectra as f32 / perf_t.elapsed().as_secs_f32(),
                    iq_rate,
                    iq_load,
                    draw_us as f32 / frames as f32 / 1000.0,
                    spec_ms / frames as f32,
                    wf_ms / lines.max(1) as f32,
                    t_cat / 10_000,
                    t_touch / 10_000,
                    t_head / 10_000,
                    max_gap_ms,
                    free_internal()
                );
                info!("Ekran: {line}");
                *shared::PERF.lock().unwrap() = line;
            }
            frames = 0;
            draw_us = 0;
            (t_cat, t_touch, t_head, spectra) = (0, 0, 0, 0);
            max_gap_ms = 0;
            perf_t = Instant::now();
        }
        // Ağdan istenen ekran görüntüsü: kare tamamlanmışken kopyala
        if lcd::SNAP_REQ.load(std::sync::atomic::Ordering::Relaxed) {
            lcd::SNAP.store(ui.snapshot(&fb), std::sync::atomic::Ordering::SeqCst);
            lcd::SNAP_REQ.store(false, std::sync::atomic::Ordering::SeqCst);
        }
        FreeRtos::delay_ms(5);
        // Döngünün en uzun duraklaması (takılma ölçüsü)
        max_gap_ms = max_gap_ms.max(loop_t.elapsed().as_millis() as u32);
        loop_t = Instant::now();
    }
}

/// Tuş çubuğunda açık (ters renkte) gösterilecek tuşlar
fn keys_active(panel: ui::Panel, ft8_mode: u8, pop: Pop) -> Vec<ui::Key> {
    let mut v = Vec::new();
    match pop {
        Pop::None | Pop::Display => {}
        Pop::Band => v.push(ui::Key::Band),
        Pop::Mode => v.push(ui::Key::Mode),
        _ => v.push(ui::Key::Menu),
    }
    if panel == ui::Panel::Cw {
        v.push(ui::Key::Cw);
    }
    if ft8_mode > 0 {
        v.push(ui::Key::Ft8);
    }
    v
}

/// Tanı için: spektrumdaki en güçlü 8 tepeyi mutlak frekans ve LO'ya göre
/// konumuyla kayda yazar (ayna / iç parazit / gerçek sinyal ayrımı için).
fn log_peaks(db: &[f32], dial: Option<u64>) {
    let n = db.len();
    let mut sorted = db.to_vec();
    sorted.sort_unstable_by(|a, b| a.total_cmp(b));
    let median = sorted[n / 2];
    let bin_hz = 48_000.0 / n as f32;
    let mut peaks: Vec<(f32, usize)> = (2..n - 2)
        .filter(|&k| {
            db[k] > median + 12.0
                && db[k] >= db[k - 1]
                && db[k] >= db[k + 1]
                && db[k] >= db[k - 2]
                && db[k] >= db[k + 2]
        })
        .map(|k| (db[k], k))
        .collect();
    peaks.sort_unstable_by(|a, b| b.0.total_cmp(&a.0));
    let lo = dial.map(|d| d as i64 - ui::LO_OFFSET);
    let list: Vec<String> = peaks
        .iter()
        .take(8)
        .map(|&(v, k)| {
            let off = ((k as f32 - n as f32 / 2.0) * bin_hz) as i64;
            match lo {
                Some(lo) => format!("{}(LO{off:+}) {:.0}dB", lo + off, v - median),
                None => format!("LO{off:+} {:.0}dB", v - median),
            }
        })
        .collect();
    info!("Tepeler [ayar {:?}, taban {:.0} dBFS]: {}", dial, median, list.join(", "));
}

/// Boş iç RAM (bayt): görev yığınları ve USB/WiFi buradan alır
fn free_internal() -> usize {
    unsafe { esp_idf_svc::sys::heap_caps_get_free_size(esp_idf_svc::sys::MALLOC_CAP_INTERNAL) }
}

/// Alt sayfayı (ilk açılışta hazırlayıp) ekrana çizer
fn open_sub(
    fb: &mut lcd::Framebuffer,
    ui: &mut ui::Ui,
    tab: meters::Tab,
    meters: &mut Option<meters::Meters>,
    prop: &mut Option<prop::Prop>,
) {
    match tab {
        meters::Tab::Prop => prop.get_or_insert_with(prop::Prop::new).enter(fb),
        _ => {
            meters.get_or_insert_with(meters::take_or_build).enter(fb);
            ui.header_blank(fb);
        }
    }
}

/// UTC saati "SS:DD:ss"; SNTP saati henüz ayarlamadıysa boş
fn utc_now() -> String {
    let t = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    if t < 1_735_689_600 {
        return String::new();
    }
    let s = t % 86_400;
    format!("{:02}:{:02}:{:02}", s / 3600, (s / 60) % 60, s % 60)
}

/// cat_value gibi, ama bulunan yanıtları tampondan siler: aynı değer bir
/// sonraki soruda eskiden kalma olarak yeniden okunmaz.
fn cat_take(prefix: &str) -> Option<String> {
    let mut rx = usb::CAT_RX.lock().unwrap();
    if !rx.contains(prefix) {
        return None;
    }
    let mut parts: Vec<&str> = rx.split(';').collect();
    let tail = parts.pop().unwrap_or("");
    let mut val = None;
    let mut keep = String::new();
    for p in parts {
        let t = p.trim();
        if t.starts_with(prefix) && t.len() > prefix.len() {
            val = Some(t[prefix.len()..].to_string());
        } else {
            keep.push_str(p);
            keep.push(';');
        }
    }
    keep.push_str(tail);
    *rx = keep;
    val
}

/// CAT'ten gelen, verilen önekle başlayan son yanıtın değeri (ör. "FA" → "00014074000")
fn cat_value(prefix: &str) -> Option<String> {
    let rx = usb::CAT_RX.lock().unwrap();
    rx.split(';')
        .map(str::trim)
        .filter(|r| r.starts_with(prefix) && r.len() > prefix.len())
        .last()
        .map(|r| r[prefix.len()..].to_string())
}

fn mode_name(md: &str) -> &'static str {
    match md.trim() {
        "1" => "LSB",
        "2" => "USB",
        "3" => "CW",
        "4" => "FM",
        "5" => "AM",
        "6" => "DIGI",
        "7" => "CW-R",
        "9" => "DIGI-R",
        _ => "?",
    }
}

/// Mod adının QMX CAT kodu (MD); bilinmiyorsa 0
fn mode_code(m: &str) -> u8 {
    match m {
        "LSB" => 1,
        "USB" => 2,
        "CW" => 3,
        "FM" => 4,
        "AM" => 5,
        "DIGI" => 6,
        "CW-R" => 7,
        "DIGI-R" => 9,
        _ => 0,
    }
}

/// Dokunarak ayarın moda göre adımı: CW 10 Hz, AM/FM 1 kHz, diğerleri 100 Hz
fn snap_step(mode: &str) -> u64 {
    match mode {
        "CW" | "CW-R" => 10,
        "AM" | "FM" => 1000,
        _ => 100,
    }
}

fn snap_freq(s: u64, f: u64) -> u64 {
    (f + s / 2) / s * s
}

/// CAT sayısı: noktalıysa olduğu gibi, değilse `div`e bölünür ("45" → 4.5 W)
fn scaled(v: &str, div: f32) -> Option<f32> {
    let v = v.trim();
    let n = v.parse::<f32>().ok()?;
    Some(if v.contains('.') { n } else { n / div })
}

/// Gösterilecek sinyal gücü (dBm): QMX'in kendi S-metresi; 2 sn'dir yanıt
/// yoksa (eski QMX yazılımı) I/Q'dan ölçülen + kalibrasyon
fn s_dbm(qmx: Option<(f32, Instant)>, iq_dbfs: Option<f32>, cal: f32) -> Option<f32> {
    match qmx {
        Some((v, t)) if t.elapsed() < Duration::from_secs(2) => Some(v),
        _ => iq_dbfs.map(|v| v + cal),
    }
}

/// Alıcı filtresinin genişliği: "3.2 kHz", "300 Hz"
fn filter_text(mode: &str, fw: Option<u32>) -> String {
    match ui::passband(mode, fw).map(|(a, b)| b - a) {
        Some(v) if v >= 1000 => format!("{:.1} kHz", v as f32 / 1000.0),
        Some(v) => format!("{v} Hz"),
        None => "—".into(),
    }
}

/// Üstteki LCD için kısa filtre genişliği: "3.2k", "300"
fn filter_short(mode: &str, fw: Option<u32>) -> String {
    match ui::passband(mode, fw).map(|(a, b)| b - a) {
        Some(v) if v >= 10_000 => format!("{}k", v / 1000),
        Some(v) if v >= 1000 => format!("{:.1}k", v as f32 / 1000.0),
        Some(v) => format!("{v}"),
        None => String::new(),
    }
}

/// ABOUT penceresinin altındaki ağ ve sürüm satırları
fn about_info() -> Vec<String> {
    let (_, net, ip) = net_info();
    let perf = shared::PERF.lock().unwrap().split(',').next().unwrap_or("").to_string();
    let mut v = vec![format!("QMXPan {} {} by TA4SO   {perf}", env!("CARGO_PKG_VERSION"), shared::EDITION)];
    if !net.is_empty() {
        v.push(net);
    }
    if !ip.is_empty() {
        v.push(format!("Settings page: http://{ip}"));
    }
    v
}

/// Bağlantı ışıkları (I/Q boş bırakılır), ağ durumu yazısı ve kartın adresi
#[cfg(feature = "online")]
fn net_info() -> ([u8; 3], String, String) {
    let st = net::STATUS.lock().unwrap().clone();
    match st.mode {
        net::Mode::Station => {
            let dx_on = dx::STATE.lock().unwrap().as_str() == "connected";
            let n = dx::SPOTS.lock().unwrap().len();
            let dx = if dx_on { format!("   DX: {n} spots") } else { String::new() };
            ([0, 2, if dx_on { 2 } else { 0 }], format!("WiFi: {}{dx}", st.ssid), st.ip)
        }
        net::Mode::SetupAp => {
            ([0, 1, 0], format!("join {}, open {}", st.ssid, st.ip), String::new())
        }
        net::Mode::Connecting => ([0, 1, 0], format!("connecting to {}...", st.ssid), String::new()),
        net::Mode::Off => ([0, 0, 0], String::new(), String::new()),
    }
}

/// "WiFi" ya da kayıtlı ağa neden bağlanılamadığı: "WiFi: check the password"
#[cfg(feature = "online")]
fn wifi_title() -> String {
    let st = net::STATUS.lock().unwrap();
    if st.fail.is_empty() { "WiFi".into() } else { format!("WiFi: {}", st.fail) }
}

#[cfg(not(feature = "online"))]
fn wifi_title() -> String {
    "WiFi".into()
}

#[cfg(not(feature = "online"))]
fn net_info() -> ([u8; 3], String, String) {
    ([0; 3], String::new(), String::new())
}

/// İstasyon penceresi açılırken düzenleme değerlerini hazırlar
fn open_station(call: &mut String, hh: &mut u32, mm: &mut u32) {
    *call = shared::MYCALL.lock().unwrap().clone();
    if shared::time_unknown() {
        (*hh, *mm) = (0, 0);
    } else {
        // Bir sonraki dakika: kullanıcı saniye :00 olunca SET'e basar
        let s = (shared::now_us() / 1_000_000 + 60).rem_euclid(86_400) as u32;
        (*hh, *mm) = (s / 3600, (s / 60) % 60);
    }
}

/// Lite'ta yayılım sayfası yok; sekme gizli olduğu için bu hiç açılmaz
#[cfg(not(feature = "online"))]
mod prop {
    pub struct Prop;
    impl Prop {
        pub fn new() -> Self {
            Prop
        }
        pub fn enter(&mut self, _: &mut crate::lcd::Framebuffer) {}
        pub fn update(&mut self, _: &mut crate::lcd::Framebuffer) {}
    }
}
