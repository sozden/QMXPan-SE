//! Amatör HF bandları (QMX+ 160–6 m), bant planı, band başına son frekans ve
//! kullanıcının frekans hafızaları.

use esp_idf_svc::nvs::{EspDefaultNvsPartition, EspNvs, NvsDefault};
use log::warn;

pub struct Band {
    pub name: &'static str,
    pub lo: u64,
    pub hi: u64,
    /// İlk ziyarette gidilen frekans (FT8 frekansı)
    pub default: u64,
}

pub const BANDS: [Band; 11] = [
    Band { name: "160", lo: 1_800_000, hi: 2_000_000, default: 1_840_000 },
    Band { name: "80", lo: 3_500_000, hi: 4_000_000, default: 3_573_000 },
    Band { name: "60", lo: 5_250_000, hi: 5_450_000, default: 5_357_000 },
    Band { name: "40", lo: 7_000_000, hi: 7_300_000, default: 7_074_000 },
    Band { name: "30", lo: 10_100_000, hi: 10_150_000, default: 10_136_000 },
    Band { name: "20", lo: 14_000_000, hi: 14_350_000, default: 14_074_000 },
    Band { name: "17", lo: 18_068_000, hi: 18_168_000, default: 18_100_000 },
    Band { name: "15", lo: 21_000_000, hi: 21_450_000, default: 21_074_000 },
    Band { name: "12", lo: 24_890_000, hi: 24_990_000, default: 24_915_000 },
    Band { name: "10", lo: 28_000_000, hi: 29_700_000, default: 28_074_000 },
    Band { name: "6", lo: 50_000_000, hi: 54_000_000, default: 50_313_000 },
];

pub fn band_of(f: u64) -> Option<usize> {
    BANDS.iter().position(|b| f >= b.lo && f <= b.hi)
}

/// Bant planı bölümünün türü
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Seg {
    Cw,
    Digi,
    Beacon,
    Phone,
}

/// IARU 1. bölge HF bant planının sadeleştirilmişi: (başlangıç, bitiş kHz, tür)
pub const PLAN_R1: [(u32, u32, Seg); 37] = [
    (1_810, 1_838, Seg::Cw),
    (1_838, 1_843, Seg::Digi),
    (1_843, 2_000, Seg::Phone),
    (3_500, 3_570, Seg::Cw),
    (3_570, 3_600, Seg::Digi),
    (3_600, 3_800, Seg::Phone),
    (5_351, 5_354, Seg::Cw),
    (5_354, 5_367, Seg::Phone),
    (7_000, 7_040, Seg::Cw),
    (7_040, 7_060, Seg::Digi),
    (7_060, 7_200, Seg::Phone),
    (10_100, 10_130, Seg::Cw),
    (10_130, 10_150, Seg::Digi),
    (14_000, 14_070, Seg::Cw),
    (14_070, 14_099, Seg::Digi),
    (14_099, 14_101, Seg::Beacon),
    (14_101, 14_350, Seg::Phone),
    (18_068, 18_095, Seg::Cw),
    (18_095, 18_109, Seg::Digi),
    (18_109, 18_111, Seg::Beacon),
    (18_111, 18_168, Seg::Phone),
    (21_000, 21_070, Seg::Cw),
    (21_070, 21_149, Seg::Digi),
    (21_149, 21_151, Seg::Beacon),
    (21_151, 21_450, Seg::Phone),
    (24_890, 24_915, Seg::Cw),
    (24_915, 24_929, Seg::Digi),
    (24_929, 24_931, Seg::Beacon),
    (24_931, 24_990, Seg::Phone),
    (28_000, 28_070, Seg::Cw),
    (28_070, 28_190, Seg::Digi),
    (28_190, 28_225, Seg::Beacon),
    (28_225, 29_700, Seg::Phone),
    (50_000, 50_100, Seg::Cw),
    (50_100, 50_300, Seg::Phone),
    (50_300, 50_400, Seg::Digi),
    (50_400, 52_000, Seg::Phone),
];

/// Kullanıcının frekans hafızaları (frekans + mod), NVS'de "mem0".."mem11"
pub const SLOTS: usize = 12;

pub struct Slots {
    nvs: Option<EspNvs<NvsDefault>>,
    pub list: [Option<(u64, u8)>; SLOTS],
}

impl Slots {
    pub fn new(part: EspDefaultNvsPartition) -> Self {
        let nvs = EspNvs::new(part, "qmxpan", true)
            .map_err(|e| warn!("Frekans hafızaları açılamadı: {e}"))
            .ok();
        let mut list = [None; SLOTS];
        if let Some(n) = nvs.as_ref() {
            for (i, s) in list.iter_mut().enumerate() {
                // Üst bitler frekans (Hz), alt 8 bit QMX mod kodu
                *s = n
                    .get_u64(&format!("mem{i}"))
                    .ok()
                    .flatten()
                    .filter(|&v| v > 0)
                    .map(|v| (v >> 8, (v & 0xFF) as u8));
            }
        }
        Self { nvs, list }
    }

    /// Kaydeder; `None` hafızayı boşaltır
    pub fn set(&mut self, i: usize, v: Option<(u64, u8)>) {
        self.list[i] = v;
        if let Some(n) = self.nvs.as_ref() {
            let raw = v.map_or(0, |(f, m)| (f << 8) | m as u64);
            if let Err(e) = n.set_u64(&format!("mem{i}"), raw) {
                warn!("Hafıza {i} kaydedilemedi: {e}");
            }
        }
    }
}

/// Band başına son kullanılan frekans, NVS'de saklanır.
pub struct Memory {
    nvs: Option<EspNvs<NvsDefault>>,
}

impl Memory {
    pub fn new(part: EspDefaultNvsPartition) -> Self {
        let nvs = EspNvs::new(part, "qmxpan", true)
            .map_err(|e| warn!("Band hafızası açılamadı: {e}"))
            .ok();
        Self { nvs }
    }

    fn key(i: usize) -> String {
        format!("band{i}")
    }

    /// Bandın son frekansı; kayıt yoksa ya da band dışındaysa varsayılan.
    pub fn get(&self, i: usize) -> u64 {
        let b = &BANDS[i];
        self.nvs
            .as_ref()
            .and_then(|n| n.get_u32(&Self::key(i)).ok().flatten())
            .map(|f| f as u64)
            .filter(|&f| f >= b.lo && f <= b.hi)
            .unwrap_or(b.default)
    }

    /// QMX'in geçmeyi reddettiği bantlar (bit i = BANDS[i]); kart bunu kendisi öğrenir
    pub fn missing(&self) -> u16 {
        self.nvs
            .as_ref()
            .and_then(|n| n.get_u16("nobands").ok().flatten())
            .unwrap_or(0)
    }

    pub fn set_missing(&self, mask: u16) {
        if let Some(n) = self.nvs.as_ref() {
            if let Err(e) = n.set_u16("nobands", mask) {
                warn!("Bant listesi kaydedilemedi: {e}");
            }
        }
    }

    pub fn set(&self, i: usize, f: u64) {
        if let Some(n) = self.nvs.as_ref() {
            if let Err(e) = n.set_u32(&Self::key(i), f as u32) {
                warn!("Band frekansı kaydedilemedi: {e}");
            }
        }
    }
}
