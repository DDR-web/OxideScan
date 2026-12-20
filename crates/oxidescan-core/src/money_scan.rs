//! Motore cinetico "Money Scan" per individuare valute che cambiano molto velocemente
//! o sono visualizzate in formato abbreviato (`14.3K`, `2.4M`) o in centesimi (`x100`).
//!
//! Combina:
//! 1. Discovery parallelo (`rayon`) in modalità valore approssimativo o senza numero (diff a batch).
//! 2. Campionamento live coalescente (`process_vm_readv`) con filtro anti-rumore
//!    (penalizza timer `1.0/s`, millisecondi `1000/s`, contatori FPS e timestamp Unix).
//! 3. Rilevamento automatico di cali da spesa (*Spend-Drop Detector*) e raffinamento live.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering as AtomicOrdering};
use std::time::{Duration, Instant};

use rayon::prelude::*;

use crate::error::{CoreError, Result};
use crate::memory::{MemoryReader, MemoryRegion, RegionCategory, DEFAULT_CHUNK_SIZE};
use crate::scanner::{ScanProgressTracker, ScanTelemetry};
use crate::types::ValueType;

/// Numero massimo di candidati finali trattenuti nel tracker.
pub const MAX_MONEY_CANDIDATES: usize = 250_000;
/// Limite massimo di hit grezzi compatti (24 B ciascuno ~= 96 MB) per coprire il 100% della RAM
/// anche su giochi UE5/Unity da molti GB prima del filtro cinetico Pass 2.
const MAX_RAW_APPROX_HITS: usize = 4_000_000;
/// Numero massimo di candidati statici mantenuti nel fallback (gioco fermo / Steady).
const MAX_STATIC_FALLBACK_CANDIDATES: usize = 20_000;
/// Dimensione massima del batch in RAM per la modalità "senza numero" (64 MB).
const BLIND_BATCH_MAX_BYTES: usize = 64 * 1024 * 1024;
/// Gap massimo (in byte) per fondere letture di candidati vicini nel live tracker.
const LIVE_COALESCE_GAP: usize = 4096;
/// Dimensione massima di uno span coalescente nel live tracker.
const LIVE_MAX_SPAN: usize = 256 * 1024;
/// Numero massimo di campioni temporali conservati per candidato.
const MAX_SAMPLE_HISTORY: usize = 24;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MoneyScanMode {
    #[default]
    ApproxValue,
    AutoDetectNoNumber,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MoneyBehavior {
    #[default]
    IncreasingFast,
    DecreasingFast,
    Fluctuating,
    Steady,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ParsedCurrencyQuery {
    pub center: f64,
    pub min: f64,
    pub max: f64,
    pub explicit_range: bool,
}

#[derive(Debug, Clone)]
pub struct MoneyDiscoveryConfig {
    pub mode: MoneyScanMode,
    pub behavior: MoneyBehavior,
    pub range: Option<(f64, f64)>,
    pub approx_center: Option<f64>,
    pub include_cents: bool,
    pub chunk_size: usize,
    pub batch_window_ms: u64,
    pub approx_kinetic_window_ms: u64,
    pub num_threads: Option<usize>,
}

impl Default for MoneyDiscoveryConfig {
    fn default() -> Self {
        Self {
            mode: MoneyScanMode::ApproxValue,
            behavior: MoneyBehavior::IncreasingFast,
            range: None,
            approx_center: None,
            include_cents: false,
            chunk_size: DEFAULT_CHUNK_SIZE,
            batch_window_ms: 220,
            approx_kinetic_window_ms: 1600,
            num_threads: None,
        }
    }
}

/// Hit grezzo compatto (zero allocazioni heap) usato nel Pass 1 del discovery approssimativo
/// per scansionare il 100% della RAM senza saturare il cap prima del filtro cinetico Pass 2.
#[derive(Debug, Clone, Copy)]
struct RawApproxHit {
    address: usize,
    val0: f64,
    value_type: ValueType,
    scale_is_cents: bool,
    category: RegionCategory,
}

impl RawApproxHit {
    #[inline]
    fn scale(&self) -> f64 {
        if self.scale_is_cents {
            100.0
        } else {
            1.0
        }
    }

    #[inline]
    fn byte_len(&self) -> usize {
        self.value_type.fixed_size().unwrap_or(4)
    }
}

#[derive(Debug, Clone)]
pub struct MoneyCandidate {
    pub address: usize,
    pub value_type: ValueType,
    /// Fattore di scala: `1.0` per valore diretto, `100.0` per giochi che salvano i centesimi.
    pub scale: f64,
    pub region_category: RegionCategory,
    pub initial_value: f64,
    pub current_value: f64,
    pub previous_value: f64,
    pub min_seen: f64,
    pub max_seen: f64,
    pub first_seen_secs: f64,
    pub last_seen_secs: f64,
    pub last_change_secs: f64,
    pub total_samples: u32,
    pub changes_count: u32,
    pub inc_steps: u32,
    pub dec_steps: u32,
    /// Numero di inversioni di direzione (su->giù o giù->su): valori oscillanti UE5/audio ne hanno molte!
    pub oscillation_flips: u32,
    /// Somma dei |delta| osservati: combinata col delta netto distingue valute tycoon con bollette
    /// (netto positivo) dal puro rumore oscillante a media nulla.
    pub total_abs_delta: f64,
    last_dir: i8,
    pub rate_per_sec: f64,
    pub confidence: u8,
    /// Entità positiva dell'ultimo calo netto rilevato durante `watch_for_spend` (es. `500.0` per `-500`).
    pub spend_drop_detected: Option<f64>,
    pub likely_timer_or_fps: bool,
    pub recent_values: Vec<(f64, f64)>,
}

impl MoneyCandidate {
    #[inline]
    pub fn byte_len(&self) -> usize {
        self.value_type.fixed_size().unwrap_or(4)
    }

    pub fn type_display(&self) -> String {
        if (self.scale - 100.0).abs() < 0.5 {
            format!("{} (x100)", self.value_type.label())
        } else {
            self.value_type.label().to_string()
        }
    }
}

/// Parsa un singolo numero con eventuali simboli valuta (`$`, `€`, `£`, `~`), separatori
/// migliaia/decimali e suffissi abbreviati (`K`, `M`, `B`, `T`, `Qa`, `Qi`).
pub fn parse_currency_number(raw: &str) -> Option<f64> {
    let mut s = raw
        .trim()
        .trim_start_matches(['~', '$', '€', '£', '¥', ' '])
        .trim_end_matches(['$', '€', '£', '¥', ' '])
        .replace([' ', '_'], "");

    if s.is_empty() {
        return None;
    }

    let lower = s.to_ascii_lowercase();
    let (num_str, multiplier) = if let Some(prefix) = lower.strip_suffix("qi") {
        (&s[..prefix.len()], 1e18_f64)
    } else if let Some(prefix) = lower.strip_suffix("qa") {
        (&s[..prefix.len()], 1e15_f64)
    } else if let Some(prefix) = lower.strip_suffix('q') {
        (&s[..prefix.len()], 1e15_f64)
    } else if let Some(prefix) = lower.strip_suffix('t') {
        (&s[..prefix.len()], 1e12_f64)
    } else if let Some(prefix) = lower.strip_suffix('b') {
        (&s[..prefix.len()], 1e9_f64)
    } else if let Some(prefix) = lower.strip_suffix('m') {
        (&s[..prefix.len()], 1e6_f64)
    } else if let Some(prefix) = lower.strip_suffix('k') {
        (&s[..prefix.len()], 1e3_f64)
    } else {
        (s.as_str(), 1.0_f64)
    };

    s = normalize_number_separators(num_str);
    let base: f64 = s.parse().ok()?;
    if !base.is_finite() || base < 0.0 {
        return None;
    }
    let val = base * multiplier;
    if val.is_finite() {
        Some(val)
    } else {
        None
    }
}

fn normalize_number_separators(raw: &str) -> String {
    let comma_count = raw.matches(',').count();
    let dot_count = raw.matches('.').count();

    if comma_count == 0 {
        return raw.to_string();
    }

    if dot_count > 0 {
        // Es. "12,450.75" -> la virgola è separatore delle migliaia
        return raw.replace(',', "");
    }

    if comma_count > 1 {
        // Es. "1,250,000" -> virgole come separatore migliaia
        return raw.replace(',', "");
    }

    // Singola virgola senza punti: se seguita da esattamente 3 cifre e la parte sinistra è >= 1 cifra
    // senza suffisso decimale breve, distingue "12,500" (migliaia) da "12,50" / "1,4" (decimale IT/EU)
    if let Some((left, right)) = raw.split_once(',') {
        if right.len() == 3
            && !left.is_empty()
            && left != "0"
            && right.chars().all(|c| c.is_ascii_digit())
        {
            return format!("{}{}", left, right);
        }
        return format!("{}.{}", left, right);
    }

    raw.to_string()
}

/// Parsa l'input dell'utente in Money Scan (numero singolo approssimativo o range `min-max` / `min..max`).
pub fn parse_currency_input(raw: &str, behavior: MoneyBehavior) -> Result<ParsedCurrencyQuery> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(CoreError::InvalidValueInput {
            value_type: "Money".to_string(),
            input: raw.to_string(),
        });
    }

    // Range esplicito con `..` oppure `-` tra due valori
    if let Some((a, b)) = split_explicit_range(trimmed) {
        let low = parse_currency_number(a).ok_or_else(|| CoreError::InvalidValueInput {
            value_type: "Money".to_string(),
            input: raw.to_string(),
        })?;
        let high = parse_currency_number(b).ok_or_else(|| CoreError::InvalidValueInput {
            value_type: "Money".to_string(),
            input: raw.to_string(),
        })?;
        let (min, max) = if low <= high {
            (low, high)
        } else {
            (high, low)
        };
        return Ok(ParsedCurrencyQuery {
            center: (min + max) * 0.5,
            min,
            max: max.max(min + 1.0),
            explicit_range: true,
        });
    }

    let val = parse_currency_number(trimmed).ok_or_else(|| CoreError::InvalidValueInput {
        value_type: "Money".to_string(),
        input: raw.to_string(),
    })?;

    let (min, max) = match behavior {
        // Sbilanciato verso l'alto perché mentre digiti un contatore veloce è già salito,
        // restando abbastanza stretto da evitare milioni di falsi positivi.
        MoneyBehavior::IncreasingFast => {
            let low = (val * 0.90).max(0.0);
            let high = (val * 1.35).max(val + 50.0);
            (low, high)
        }
        MoneyBehavior::DecreasingFast => {
            let low = (val * 0.65).min((val - 50.0).max(0.0));
            let high = (val * 1.10).max(val + 10.0);
            (low, high)
        }
        MoneyBehavior::Fluctuating => {
            let low = (val * 0.78).max(0.0);
            let high = (val * 1.25).max(val + 50.0);
            (low, high)
        }
        MoneyBehavior::Steady => {
            let low = (val * 0.94).max(0.0);
            let high = (val * 1.06).max(val + 10.0);
            (low, high)
        }
    };

    Ok(ParsedCurrencyQuery {
        center: val,
        min,
        max,
        explicit_range: false,
    })
}

/// Calcola una finestra stretta per il pulsante `Narrow by Value`:
/// range esplicito (`10K-15K`) oppure tolleranza compatta (±2% cifre esatte, ±4% con suffissi K/M/B).
pub fn parse_narrow_range(raw: &str) -> Result<(f64, f64)> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(CoreError::InvalidValueInput {
            value_type: "Money".to_string(),
            input: raw.to_string(),
        });
    }
    if let Some((a, b)) = split_explicit_range(trimmed) {
        let low = parse_currency_number(a).ok_or_else(|| CoreError::InvalidValueInput {
            value_type: "Money".to_string(),
            input: raw.to_string(),
        })?;
        let high = parse_currency_number(b).ok_or_else(|| CoreError::InvalidValueInput {
            value_type: "Money".to_string(),
            input: raw.to_string(),
        })?;
        return Ok(if low <= high {
            (low, high)
        } else {
            (high, low)
        });
    }

    let val = parse_currency_number(trimmed).ok_or_else(|| CoreError::InvalidValueInput {
        value_type: "Money".to_string(),
        input: raw.to_string(),
    })?;
    let lower = trimmed.to_ascii_lowercase();
    let has_suffix = lower.ends_with('k')
        || lower.ends_with('m')
        || lower.ends_with('b')
        || lower.ends_with('t')
        || lower.ends_with("qa")
        || lower.ends_with('q')
        || lower.ends_with("qi");
    let tol = if has_suffix { 0.04 } else { 0.02 };
    let min = (val * (1.0 - tol)).max(0.0);
    let max = (val * (1.0 + tol)).max(val + 10.0);
    Ok((min, max))
}

fn split_explicit_range(s: &str) -> Option<(&str, &str)> {
    if let Some((a, b)) = s.split_once("..") {
        let a = a.trim();
        let b = b.trim();
        if !a.is_empty() && !b.is_empty() {
            return Some((a, b));
        }
    }
    let bytes = s.as_bytes();
    for (idx, &b) in bytes.iter().enumerate() {
        if b == b'-' && idx > 0 && idx + 1 < bytes.len() {
            let prev = bytes[idx - 1];
            if prev != b'e' && prev != b'E' {
                let left = s[..idx].trim();
                let right = s[idx + 1..].trim();
                if !left.is_empty() && !right.is_empty() {
                    return Some((left, right));
                }
            }
        }
    }
    None
}

/// Converte un valore logico (tenendo conto dell'eventuale scala `x100`) nei byte nativi da scrivere in RAM.
pub fn encode_scaled_money_bytes(logical_value: f64, vt: ValueType, scale: f64) -> Result<Vec<u8>> {
    if !logical_value.is_finite() || logical_value < 0.0 {
        return Err(CoreError::InvalidValueInput {
            value_type: vt.label().to_string(),
            input: logical_value.to_string(),
        });
    }
    let scaled = logical_value * scale;
    if !scaled.is_finite() {
        return Err(CoreError::InvalidValueInput {
            value_type: vt.label().to_string(),
            input: logical_value.to_string(),
        });
    }
    match vt {
        ValueType::U32 => {
            if scaled > u32::MAX as f64 {
                return Err(CoreError::InvalidValueInput {
                    value_type: vt.label().to_string(),
                    input: logical_value.to_string(),
                });
            }
            Ok((scaled.round() as u32).to_ne_bytes().to_vec())
        }
        ValueType::U64 => {
            if scaled > u64::MAX as f64 {
                return Err(CoreError::InvalidValueInput {
                    value_type: vt.label().to_string(),
                    input: logical_value.to_string(),
                });
            }
            Ok((scaled.round() as u64).to_ne_bytes().to_vec())
        }
        ValueType::F32 => Ok((scaled as f32).to_ne_bytes().to_vec()),
        ValueType::F64 => Ok(scaled.to_ne_bytes().to_vec()),
        _ => Err(CoreError::InvalidScanOperation(format!(
            "Unsupported Money Scan value type: {}",
            vt.label()
        ))),
    }
}

/// Formatta un valore monetario in modo leggibile (`14,350`, `12.50`, `2.45M`).
pub fn format_money_value(v: f64) -> String {
    if !v.is_finite() {
        return "NaN".to_string();
    }
    let abs = v.abs();
    if abs >= 1e12 {
        format!("{:.2}T", v / 1e12)
    } else if abs >= 1e9 {
        format!("{:.2}B", v / 1e9)
    } else if abs >= 1e6 {
        format!("{:.2}M", v / 1e6)
    } else if (v - v.round()).abs() < 1e-3 {
        format_with_thousands(v.round() as i64)
    } else {
        format!("{:.2}", v)
    }
}

pub fn format_money_rate(rate: f64) -> String {
    if !rate.is_finite() || rate.abs() < 0.05 {
        return "0/s".to_string();
    }
    let sign = if rate > 0.0 { "+" } else { "-" };
    let abs = rate.abs();
    if abs >= 1e9 {
        format!("{}{:.2}B/s", sign, abs / 1e9)
    } else if abs >= 1e6 {
        format!("{}{:.2}M/s", sign, abs / 1e6)
    } else if abs >= 1e4 {
        format!("{}{:.1}K/s", sign, abs / 1e3)
    } else if abs >= 100.0 {
        format!("{}{:.0}/s", sign, abs)
    } else {
        format!("{}{:.1}/s", sign, abs)
    }
}

fn format_with_thousands(n: i64) -> String {
    let neg = n < 0;
    let digits = n.unsigned_abs().to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3 + 1);
    if neg {
        out.push('-');
    }
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

#[inline]
fn is_probable_unix_timestamp(v: f64) -> bool {
    (1_500_000_000.0..=2_200_000_000.0).contains(&v)
        || (1_500_000_000_000.0..=2_200_000_000_000.0).contains(&v)
}

#[inline]
fn is_plausible_float(v: f64) -> bool {
    v.is_finite() && (v == 0.0 || v.abs() >= 1e-4) && v.abs() <= 1e18
}

#[inline]
fn decode_logical_value(slice: &[u8], vt: ValueType, scale: f64) -> Option<f64> {
    let raw = match vt {
        ValueType::U32 => u32::from_ne_bytes(slice.try_into().ok()?) as f64,
        ValueType::U64 => u64::from_ne_bytes(slice.try_into().ok()?) as f64,
        ValueType::F32 => {
            let f = f32::from_ne_bytes(slice.try_into().ok()?) as f64;
            if !is_plausible_float(f) {
                return None;
            }
            f
        }
        ValueType::F64 => {
            let f = f64::from_ne_bytes(slice.try_into().ok()?);
            if !is_plausible_float(f) {
                return None;
            }
            f
        }
        _ => return None,
    };
    let logical = raw / scale;
    if logical.is_finite() {
        Some(logical)
    } else {
        None
    }
}

#[inline]
fn is_engine_timer_rate(rate: f64, vt: ValueType) -> bool {
    let abs = rate.abs();
    // Unity/Godot/Unreal Time.time (~1.0 / s), millisecond clock (~1000.0 / s)
    if matches!(vt, ValueType::F32 | ValueType::F64)
        && ((abs - 1.0).abs() <= 0.06 || (abs - 1000.0).abs() <= 45.0)
    {
        return true;
    }
    if matches!(vt, ValueType::U32 | ValueType::U64)
        && ((abs - 1000.0).abs() <= 35.0 || (abs - 1_000_000.0).abs() <= 45_000.0)
    {
        return true;
    }
    false
}

#[inline]
fn is_fps_counter_rate(rate: f64, vt: ValueType) -> bool {
    if !matches!(vt, ValueType::U32 | ValueType::U64) || rate <= 0.0 {
        return false;
    }
    const COMMON_HZ: &[f64] = &[30.0, 60.0, 75.0, 90.0, 120.0, 144.0, 165.0, 240.0];
    COMMON_HZ.iter().any(|&hz| (rate - hz).abs() <= hz * 0.035)
}

fn run_in_rayon_pool<T: Send>(num_threads: Option<usize>, work: impl FnOnce() -> T + Send) -> T {
    let desired = num_threads.filter(|&n| n > 0);
    if let Some(n) = desired {
        if n != rayon::current_num_threads() {
            if let Ok(pool) = rayon::ThreadPoolBuilder::new().num_threads(n).build() {
                return pool.install(work);
            }
        }
    }
    work()
}

#[derive(Debug, Clone, Copy)]
struct MoneyChunk {
    base_address: usize,
    len: usize,
    category: RegionCategory,
}

fn build_money_chunks(regions: &[MemoryRegion], chunk_size: usize) -> (Vec<MoneyChunk>, usize) {
    let mut chunks = Vec::new();
    let mut total_bytes = 0usize;
    let step = chunk_size.max(4096);

    for region in regions {
        let size = region.size();
        if size < 4 {
            continue;
        }
        total_bytes += size;
        let mut offset = 0usize;
        while offset < size {
            let len = (size - offset).min(step);
            if len >= 4 {
                chunks.push(MoneyChunk {
                    base_address: region.start + offset,
                    len,
                    category: region.category,
                });
            }
            offset += len;
        }
    }
    (chunks, total_bytes)
}

fn sleep_interruptible(total_ms: u64, progress: &ScanProgressTracker) -> bool {
    let deadline = Instant::now() + Duration::from_millis(total_ms);
    while Instant::now() < deadline {
        if progress.is_cancelled() {
            return true;
        }
        let rem = deadline.saturating_duration_since(Instant::now());
        std::thread::sleep(rem.min(Duration::from_millis(20)));
    }
    progress.is_cancelled()
}

/// Sessione di Money Scan con discovery iniziale, monitoraggio cinetico live e scoring euristico.
#[derive(Debug, Clone)]
pub struct MoneyTrackerSession {
    behavior: MoneyBehavior,
    approx_center: Option<f64>,
    candidates: Vec<MoneyCandidate>,
    watch_for_spend: bool,
    fell_back_to_static: bool,
    started_at: Instant,
    last_telemetry: ScanTelemetry,
    total_ticks: u32,
}

impl Default for MoneyTrackerSession {
    fn default() -> Self {
        Self::new()
    }
}

impl MoneyTrackerSession {
    pub fn new() -> Self {
        Self {
            behavior: MoneyBehavior::IncreasingFast,
            approx_center: None,
            candidates: Vec::new(),
            watch_for_spend: false,
            fell_back_to_static: false,
            started_at: Instant::now(),
            last_telemetry: ScanTelemetry::default(),
            total_ticks: 0,
        }
    }

    pub fn clear(&mut self) {
        self.candidates.clear();
        self.watch_for_spend = false;
        self.fell_back_to_static = false;
        self.last_telemetry = ScanTelemetry::default();
        self.total_ticks = 0;
    }

    pub fn fell_back_to_static(&self) -> bool {
        self.fell_back_to_static
    }

    pub fn candidates(&self) -> &[MoneyCandidate] {
        &self.candidates
    }

    pub fn behavior(&self) -> MoneyBehavior {
        self.behavior
    }

    pub fn set_behavior(&mut self, behavior: MoneyBehavior) {
        self.behavior = behavior;
        self.rescore_and_sort();
    }

    pub fn watch_for_spend(&self) -> bool {
        self.watch_for_spend
    }

    pub fn set_watch_for_spend(&mut self, enabled: bool) {
        self.watch_for_spend = enabled;
        if enabled {
            for c in &mut self.candidates {
                c.spend_drop_detected = None;
            }
        }
        self.rescore_and_sort();
    }

    pub fn last_telemetry(&self) -> &ScanTelemetry {
        &self.last_telemetry
    }

    pub fn total_ticks(&self) -> u32 {
        self.total_ticks
    }

    /// Pass 1: Discovery iniziale parallelo (valore approssimativo oppure senza numero).
    pub fn discover_with_progress(
        &mut self,
        reader: &dyn MemoryReader,
        cfg: &MoneyDiscoveryConfig,
        progress: &ScanProgressTracker,
    ) -> Result<ScanTelemetry> {
        let start = Instant::now();
        let all_regions = reader.regions()?;
        let regions: Vec<MemoryRegion> = all_regions
            .into_iter()
            .filter(MemoryRegion::is_scannable_rw)
            .collect();

        self.behavior = cfg.behavior;
        self.approx_center = cfg.approx_center;
        self.watch_for_spend = false;
        self.fell_back_to_static = false;
        self.total_ticks = 0;
        self.started_at = Instant::now();

        let (found, telemetry, static_fallback_used) = match cfg.mode {
            MoneyScanMode::ApproxValue => {
                let (min, max) = cfg.range.ok_or_else(|| {
                    CoreError::InvalidScanOperation(
                        "Approximate Money Scan requires a numeric value or range".to_string(),
                    )
                })?;
                self.discover_approx_range(reader, &regions, min, max, cfg, progress, start)?
            }
            MoneyScanMode::AutoDetectNoNumber => {
                let (f, t) = self.discover_blind_kinetic(reader, &regions, cfg, progress, start)?;
                (f, t, false)
            }
        };

        self.candidates = found;
        self.fell_back_to_static = static_fallback_used;
        self.rescore_and_sort();
        self.last_telemetry = telemetry.clone();
        Ok(telemetry)
    }

    #[allow(clippy::too_many_arguments)]
    fn discover_approx_range(
        &self,
        reader: &dyn MemoryReader,
        regions: &[MemoryRegion],
        min: f64,
        max: f64,
        cfg: &MoneyDiscoveryConfig,
        progress: &ScanProgressTracker,
        start: Instant,
    ) -> Result<(Vec<MoneyCandidate>, ScanTelemetry, bool)> {
        let (chunks, total_bytes) = build_money_chunks(regions, cfg.chunk_size);
        let do_kinetic_pass2 =
            cfg.behavior != MoneyBehavior::Steady && cfg.approx_kinetic_window_ms > 0;
        let progress_total = if do_kinetic_pass2 {
            total_bytes.saturating_mul(2)
        } else {
            total_bytes
        };
        progress.reset(progress_total);

        let allow_unix_ts = is_probable_unix_timestamp(min) || is_probable_unix_timestamp(max);
        let check_cents = cfg.include_cents && (0.01..=1e11).contains(&max);
        let cents_min = min * 100.0;
        let cents_max = max * 100.0;

        let found_counter = AtomicUsize::new(0);
        let truncated = AtomicBool::new(false);
        let bytes_scanned = AtomicUsize::new(0);

        // PASS 1 (T0): Scansiona il 100% della RAM in parallelo raccogliendo hit grezzi compatti
        // (fino a 4 milioni = ~96 MB, così anche su giochi UE5/Unity da molti GB raggiunge sempre
        // l'heap ad indirizzi alti 0x7FF8... dove risiedono gli UObject/Blueprint Double!).
        let t0 = Instant::now();
        let mut raw_hits: Vec<RawApproxHit> = run_in_rayon_pool(cfg.num_threads, || {
            chunks
                .par_iter()
                .flat_map_iter(|chunk| {
                    if progress.is_cancelled()
                        || found_counter.load(AtomicOrdering::Relaxed) >= MAX_RAW_APPROX_HITS
                    {
                        return Vec::new();
                    }

                    let mut buf = vec![0u8; chunk.len];
                    let Ok(n) = reader.read_bytes(chunk.base_address, &mut buf) else {
                        return Vec::new();
                    };
                    if n < 4 {
                        return Vec::new();
                    }
                    let data = &buf[..n];
                    bytes_scanned.fetch_add(n, AtomicOrdering::Relaxed);
                    progress.add_scanned(n);

                    let mut local = Vec::new();
                    let mut reported_to_counter = 0usize;
                    let mut off = 0usize;

                    // Passo 4 byte: copre U32/F32 e anche U64/F64 su struct Unity/UE5 allineati a 4 byte
                    while off + 4 <= n {
                        let addr = chunk.base_address + off;

                        // U32 (1x e x100)
                        let u32_val = u32::from_ne_bytes([
                            data[off],
                            data[off + 1],
                            data[off + 2],
                            data[off + 3],
                        ]) as f64;
                        let u32_in_direct = u32_val >= min
                            && u32_val <= max
                            && (allow_unix_ts || !is_probable_unix_timestamp(u32_val));
                        let u32_in_cents = check_cents
                            && !u32_in_direct
                            && u32_val >= cents_min
                            && u32_val <= cents_max
                            && (allow_unix_ts || !is_probable_unix_timestamp(u32_val));

                        if u32_in_direct {
                            local.push(RawApproxHit {
                                address: addr,
                                val0: u32_val,
                                value_type: ValueType::U32,
                                scale_is_cents: false,
                                category: chunk.category,
                            });
                        } else if u32_in_cents {
                            local.push(RawApproxHit {
                                address: addr,
                                val0: u32_val / 100.0,
                                value_type: ValueType::U32,
                                scale_is_cents: true,
                                category: chunk.category,
                            });
                        }

                        // F32 (1x)
                        let f32_val = f32::from_ne_bytes([
                            data[off],
                            data[off + 1],
                            data[off + 2],
                            data[off + 3],
                        ]) as f64;
                        if is_plausible_float(f32_val)
                            && f32_val >= min
                            && f32_val <= max
                            && (allow_unix_ts || !is_probable_unix_timestamp(f32_val))
                        {
                            local.push(RawApproxHit {
                                address: addr,
                                val0: f32_val,
                                value_type: ValueType::F32,
                                scale_is_cents: false,
                                category: chunk.category,
                            });
                        }

                        // 8-byte values (U64 e F64) su tutti gli offset a 4 byte
                        if off + 8 <= n {
                            let u64_raw = u64::from_ne_bytes([
                                data[off],
                                data[off + 1],
                                data[off + 2],
                                data[off + 3],
                                data[off + 4],
                                data[off + 5],
                                data[off + 6],
                                data[off + 7],
                            ]);
                            let u64_val = u64_raw as f64;
                            let overlaps_u32 =
                                u64_raw <= u32::MAX as u64 && (u32_in_direct || u32_in_cents);
                            if !overlaps_u32 {
                                if u64_val >= min
                                    && u64_val <= max
                                    && (allow_unix_ts || !is_probable_unix_timestamp(u64_val))
                                {
                                    local.push(RawApproxHit {
                                        address: addr,
                                        val0: u64_val,
                                        value_type: ValueType::U64,
                                        scale_is_cents: false,
                                        category: chunk.category,
                                    });
                                } else if check_cents
                                    && u64_val >= cents_min
                                    && u64_val <= cents_max
                                    && (allow_unix_ts || !is_probable_unix_timestamp(u64_val))
                                {
                                    local.push(RawApproxHit {
                                        address: addr,
                                        val0: u64_val / 100.0,
                                        value_type: ValueType::U64,
                                        scale_is_cents: true,
                                        category: chunk.category,
                                    });
                                }
                            }

                            let f64_val = f64::from_ne_bytes([
                                data[off],
                                data[off + 1],
                                data[off + 2],
                                data[off + 3],
                                data[off + 4],
                                data[off + 5],
                                data[off + 6],
                                data[off + 7],
                            ]);
                            if is_plausible_float(f64_val)
                                && f64_val >= min
                                && f64_val <= max
                                && (allow_unix_ts || !is_probable_unix_timestamp(f64_val))
                            {
                                local.push(RawApproxHit {
                                    address: addr,
                                    val0: f64_val,
                                    value_type: ValueType::F64,
                                    scale_is_cents: false,
                                    category: chunk.category,
                                });
                            }
                        }

                        let unreported = local.len().saturating_sub(reported_to_counter);
                        if unreported >= 2048 {
                            let prev = found_counter.fetch_add(unreported, AtomicOrdering::Relaxed);
                            if prev >= MAX_RAW_APPROX_HITS {
                                local.truncate(reported_to_counter);
                                truncated.store(true, AtomicOrdering::Relaxed);
                                break;
                            }
                            let allowed = MAX_RAW_APPROX_HITS - prev;
                            if unreported > allowed {
                                local.truncate(reported_to_counter + allowed);
                                reported_to_counter = local.len();
                                truncated.store(true, AtomicOrdering::Relaxed);
                                break;
                            }
                            reported_to_counter = local.len();
                        }
                        off += 4;
                    }

                    let tail_unreported = local.len().saturating_sub(reported_to_counter);
                    if tail_unreported > 0 {
                        let prev =
                            found_counter.fetch_add(tail_unreported, AtomicOrdering::Relaxed);
                        if prev >= MAX_RAW_APPROX_HITS {
                            local.truncate(reported_to_counter);
                            truncated.store(true, AtomicOrdering::Relaxed);
                        } else {
                            let allowed = MAX_RAW_APPROX_HITS - prev;
                            if tail_unreported > allowed {
                                local.truncate(reported_to_counter + allowed);
                                truncated.store(true, AtomicOrdering::Relaxed);
                            }
                        }
                    }

                    local
                })
                .collect()
        });

        let center = cfg.approx_center.unwrap_or((min + max) * 0.5);
        let mut results: Vec<MoneyCandidate> = Vec::new();

        // PASS 2 (T1): Per modalità in movimento (IncreasingFast/DecreasingFast/Fluctuating),
        // attende una breve finestra cinetica (~650ms) e rilegge in parallelo coalescente
        // TUTTI gli hit del Pass 1 tenendo solo quelli che si sono realmente mossi!
        // Questo riduce 1.000.000+ di statici UE5/Unity a poche centinaia di candidati vivi.
        if do_kinetic_pass2 && !raw_hits.is_empty() && !progress.is_cancelled() {
            let cancelled_during_wait = sleep_interruptible(cfg.approx_kinetic_window_ms, progress);
            if !cancelled_during_wait {
                let dt_secs = t0.elapsed().as_secs_f64().max(0.05);
                raw_hits.sort_unstable_by_key(|h| (h.address, h.value_type as u8));

                // Costruisce gli span coalescenti per rileggere in parallelo via Rayon
                let mut spans: Vec<(usize, usize, usize, usize)> = Vec::new();
                let mut i = 0usize;
                while i < raw_hits.len() {
                    let span_start = raw_hits[i].address;
                    let mut span_end = span_start + raw_hits[i].byte_len();
                    let mut j = i + 1;
                    while j < raw_hits.len() {
                        let c_start = raw_hits[j].address;
                        let c_end = c_start + raw_hits[j].byte_len();
                        let new_end = span_end.max(c_end);
                        if c_start.saturating_sub(span_end) <= LIVE_COALESCE_GAP
                            && new_end.saturating_sub(span_start) <= LIVE_MAX_SPAN
                        {
                            span_end = new_end;
                            j += 1;
                        } else {
                            break;
                        }
                    }
                    spans.push((i, j, span_start, span_end - span_start));
                    i = j;
                }

                let pass2_bytes_per_span = if spans.is_empty() {
                    0
                } else {
                    (total_bytes / spans.len()).max(1)
                };

                let mut moving: Vec<MoneyCandidate> = run_in_rayon_pool(cfg.num_threads, || {
                    spans
                        .par_iter()
                        .flat_map_iter(|&(start_idx, end_idx, span_start, span_len)| {
                            if progress.is_cancelled() {
                                return Vec::new();
                            }
                            let mut buf = vec![0u8; span_len];
                            let read_ok = reader.read_bytes(span_start, &mut buf).ok();
                            progress.add_scanned(pass2_bytes_per_span);

                            let mut local = Vec::new();
                            for h in &raw_hits[start_idx..end_idx] {
                                let off = h.address - span_start;
                                let len = h.byte_len();
                                let val1 = if let Some(n) = read_ok {
                                    if off + len <= n {
                                        decode_logical_value(
                                            &buf[off..off + len],
                                            h.value_type,
                                            h.scale(),
                                        )
                                    } else {
                                        None
                                    }
                                } else {
                                    let mut single = [0u8; 8];
                                    reader
                                        .read_bytes(h.address, &mut single[..len])
                                        .ok()
                                        .filter(|&n| n == len)
                                        .and_then(|_| {
                                            decode_logical_value(
                                                &single[..len],
                                                h.value_type,
                                                h.scale(),
                                            )
                                        })
                                };

                                let Some(v1) = val1 else {
                                    continue;
                                };
                                if !v1.is_finite() || v1 < 0.0 || v1 > 1e18 {
                                    continue;
                                }
                                let delta = v1 - h.val0;
                                if delta.abs() <= 1e-4 {
                                    continue;
                                }
                                // Scarta salti caotici da puntatori / buffer grafici (es. 262k -> 4.2B in 1.2s)
                                let baseline = h.val0.abs().max(1000.0);
                                let max_plausible_delta = (baseline * 4.0).max(500_000.0);
                                if delta.abs() > max_plausible_delta {
                                    continue;
                                }
                                local.push(make_candidate(
                                    h.address,
                                    h.value_type,
                                    h.scale(),
                                    h.category,
                                    v1,
                                    Some(h.val0),
                                    dt_secs,
                                ));
                            }
                            local
                        })
                        .collect()
                });

                if moving.len() > MAX_MONEY_CANDIDATES {
                    // Se troppi elementi in movimento, priorità alla direzione scelta dall'utente
                    let preferred: Vec<MoneyCandidate> = moving
                        .iter()
                        .filter(|c| match cfg.behavior {
                            MoneyBehavior::IncreasingFast => c.inc_steps > 0,
                            MoneyBehavior::DecreasingFast => c.dec_steps > 0,
                            _ => true,
                        })
                        .cloned()
                        .collect();
                    if !preferred.is_empty() {
                        moving = preferred;
                    }
                    moving.truncate(MAX_MONEY_CANDIDATES);
                    truncated.store(true, AtomicOrdering::Relaxed);
                }

                results = moving;
            }
        }

        // Fallback statico (modalità Steady oppure gioco temporaneamente in pausa durante Pass 2):
        // mantiene gli indirizzi più vicini al valore cercato senza restituire mai 0 a vuoto.
        let mut used_static_fallback = false;
        if results.is_empty() && !raw_hits.is_empty() && !progress.is_cancelled() {
            if do_kinetic_pass2 {
                used_static_fallback = true;
            }
            if raw_hits.len() > MAX_STATIC_FALLBACK_CANDIDATES {
                raw_hits.sort_unstable_by(|a, b| {
                    (a.val0 - center)
                        .abs()
                        .total_cmp(&(b.val0 - center).abs())
                        .then_with(|| a.address.cmp(&b.address))
                });
                raw_hits.truncate(MAX_STATIC_FALLBACK_CANDIDATES);
            }
            results = raw_hits
                .into_iter()
                .map(|h| {
                    make_candidate(
                        h.address,
                        h.value_type,
                        h.scale(),
                        h.category,
                        h.val0,
                        None,
                        0.0,
                    )
                })
                .collect();
        }

        let telemetry = ScanTelemetry {
            bytes_scanned: bytes_scanned.load(AtomicOrdering::Relaxed),
            total_bytes,
            elapsed_ms: start.elapsed().as_secs_f64() * 1000.0,
            match_count: results.len(),
            truncated: truncated.load(AtomicOrdering::Relaxed),
            cancelled: progress.is_cancelled(),
        };
        Ok((results, telemetry, used_static_fallback))
    }

    /// Pass 1 alternativa senza numero: legge la RAM a batch da ~64 MB, attende `batch_window_ms`
    /// e rileva tutti i valori in movimento coerente, scartando subito timer e rumore.
    fn discover_blind_kinetic(
        &self,
        reader: &dyn MemoryReader,
        regions: &[MemoryRegion],
        cfg: &MoneyDiscoveryConfig,
        progress: &ScanProgressTracker,
        start: Instant,
    ) -> Result<(Vec<MoneyCandidate>, ScanTelemetry)> {
        let (all_chunks, total_bytes) = build_money_chunks(regions, cfg.chunk_size);
        // Due letture per ogni byte nella modalità diff
        progress.reset(total_bytes.saturating_mul(2));

        // Raggruppa i chunk in batch <= 64 MB per mantenere il picco RAM contenuto
        let mut batches: Vec<Vec<MoneyChunk>> = Vec::new();
        let mut current_batch = Vec::new();
        let mut current_batch_bytes = 0usize;
        for chunk in all_chunks {
            if !current_batch.is_empty() && current_batch_bytes + chunk.len > BLIND_BATCH_MAX_BYTES
            {
                batches.push(std::mem::take(&mut current_batch));
                current_batch_bytes = 0;
            }
            current_batch_bytes += chunk.len;
            current_batch.push(chunk);
        }
        if !current_batch.is_empty() {
            batches.push(current_batch);
        }

        let mut results: Vec<MoneyCandidate> = Vec::new();
        let mut bytes_scanned_total = 0usize;
        let mut truncated = false;
        let behavior = cfg.behavior;
        let window_ms = cfg.batch_window_ms.clamp(80, 1500);

        for batch in batches {
            if progress.is_cancelled() || results.len() >= MAX_MONEY_CANDIDATES {
                break;
            }

            // Snapshot T0 del batch in parallelo
            let t0 = Instant::now();
            let snap0: Vec<(MoneyChunk, Vec<u8>)> = run_in_rayon_pool(cfg.num_threads, || {
                batch
                    .par_iter()
                    .filter_map(|&chunk| {
                        if progress.is_cancelled() {
                            return None;
                        }
                        let mut buf = vec![0u8; chunk.len];
                        let Ok(n) = reader.read_bytes(chunk.base_address, &mut buf) else {
                            return None;
                        };
                        if n < 4 {
                            return None;
                        }
                        buf.truncate(n);
                        progress.add_scanned(n);
                        Some((chunk, buf))
                    })
                    .collect()
            });

            let batch_read0: usize = snap0.iter().map(|(_, b)| b.len()).sum();
            bytes_scanned_total += batch_read0;

            if sleep_interruptible(window_ms, progress) {
                break;
            }

            let dt_secs = t0.elapsed().as_secs_f64().max(0.05);
            let remaining_cap = MAX_MONEY_CANDIDATES.saturating_sub(results.len());
            let found_in_batch = AtomicUsize::new(0);
            let batch_read1 = AtomicUsize::new(0);

            // Snapshot T1 + confronto cinetico in parallelo
            let mut batch_hits: Vec<MoneyCandidate> = run_in_rayon_pool(cfg.num_threads, || {
                snap0
                    .par_iter()
                    .flat_map_iter(|(chunk, buf0)| {
                        if progress.is_cancelled()
                            || found_in_batch.load(AtomicOrdering::Relaxed) >= remaining_cap
                        {
                            return Vec::new();
                        }
                        let mut buf1 = vec![0u8; buf0.len()];
                        let Ok(n1) = reader.read_bytes(chunk.base_address, &mut buf1) else {
                            return Vec::new();
                        };
                        let n = n1.min(buf0.len());
                        if n < 4 {
                            return Vec::new();
                        }
                        batch_read1.fetch_add(n, AtomicOrdering::Relaxed);
                        progress.add_scanned(n);

                        let d0 = &buf0[..n];
                        let d1 = &buf1[..n];
                        let mut local = Vec::new();
                        let mut off = 0usize;

                        while off + 4 <= n {
                            // Fast-path: salta subito word identiche a livello di byte
                            let w0 = &d0[off..off + 4];
                            let w1 = &d1[off..off + 4];
                            let addr = chunk.base_address + off;

                            let mut matched_u32 = false;
                            if w0 != w1 {
                                let v0 = u32::from_ne_bytes(w0.try_into().unwrap()) as f64;
                                let v1 = u32::from_ne_bytes(w1.try_into().unwrap()) as f64;
                                if blind_delta_matches(v0, v1, dt_secs, ValueType::U32, behavior) {
                                    matched_u32 = true;
                                    local.push(make_candidate(
                                        addr,
                                        ValueType::U32,
                                        1.0,
                                        chunk.category,
                                        v1,
                                        Some(v0),
                                        dt_secs,
                                    ));
                                }

                                let f0 = f32::from_ne_bytes(w0.try_into().unwrap()) as f64;
                                let f1 = f32::from_ne_bytes(w1.try_into().unwrap()) as f64;
                                if is_plausible_float(f0)
                                    && is_plausible_float(f1)
                                    && blind_delta_matches(
                                        f0,
                                        f1,
                                        dt_secs,
                                        ValueType::F32,
                                        behavior,
                                    )
                                {
                                    local.push(make_candidate(
                                        addr,
                                        ValueType::F32,
                                        1.0,
                                        chunk.category,
                                        f1,
                                        Some(f0),
                                        dt_secs,
                                    ));
                                }
                            }

                            if off + 8 <= n {
                                let q0 = &d0[off..off + 8];
                                let q1 = &d1[off..off + 8];
                                if q0 != q1 {
                                    let u0 = u64::from_ne_bytes(q0.try_into().unwrap());
                                    let u1 = u64::from_ne_bytes(q1.try_into().unwrap());
                                    if !(matched_u32
                                        && u0 <= u32::MAX as u64
                                        && u1 <= u32::MAX as u64)
                                        && blind_delta_matches(
                                            u0 as f64,
                                            u1 as f64,
                                            dt_secs,
                                            ValueType::U64,
                                            behavior,
                                        )
                                    {
                                        local.push(make_candidate(
                                            addr,
                                            ValueType::U64,
                                            1.0,
                                            chunk.category,
                                            u1 as f64,
                                            Some(u0 as f64),
                                            dt_secs,
                                        ));
                                    }

                                    let g0 = f64::from_ne_bytes(q0.try_into().unwrap());
                                    let g1 = f64::from_ne_bytes(q1.try_into().unwrap());
                                    if is_plausible_float(g0)
                                        && is_plausible_float(g1)
                                        && blind_delta_matches(
                                            g0,
                                            g1,
                                            dt_secs,
                                            ValueType::F64,
                                            behavior,
                                        )
                                    {
                                        local.push(make_candidate(
                                            addr,
                                            ValueType::F64,
                                            1.0,
                                            chunk.category,
                                            g1,
                                            Some(g0),
                                            dt_secs,
                                        ));
                                    }
                                }
                            }

                            off += 4;
                        }

                        if !local.is_empty() {
                            let prev =
                                found_in_batch.fetch_add(local.len(), AtomicOrdering::Relaxed);
                            if prev >= remaining_cap {
                                return Vec::new();
                            }
                            let allowed = remaining_cap - prev;
                            if local.len() > allowed {
                                local.truncate(allowed);
                            }
                        }
                        local
                    })
                    .collect()
            });

            bytes_scanned_total += batch_read1.load(AtomicOrdering::Relaxed);
            results.append(&mut batch_hits);
            if results.len() >= MAX_MONEY_CANDIDATES {
                results.truncate(MAX_MONEY_CANDIDATES);
                truncated = true;
                break;
            }
        }

        let telemetry = ScanTelemetry {
            bytes_scanned: bytes_scanned_total,
            total_bytes: total_bytes.saturating_mul(2),
            elapsed_ms: start.elapsed().as_secs_f64() * 1000.0,
            match_count: results.len(),
            truncated,
            cancelled: progress.is_cancelled(),
        };
        Ok((results, telemetry))
    }

    /// Pass 2: Campionamento live coalescente di tutti i candidati attivi + scoring.
    /// Quando `allow_resort == false` (es. cursore fermo sulla tabella o ordine bloccato), aggiorna
    /// valori e punteggi sul posto SENZA spostare le righe!
    pub fn sample_live_tick(
        &mut self,
        reader: &dyn MemoryReader,
        allow_resort: bool,
    ) -> Result<usize> {
        if self.candidates.is_empty() {
            return Ok(0);
        }

        let now_secs = self.started_at.elapsed().as_secs_f64();
        self.total_ticks = self.total_ticks.saturating_add(1);

        // Ordina per indirizzo per coalescere le letture di memoria in pochi syscall `process_vm_readv`
        let mut order: Vec<usize> = (0..self.candidates.len()).collect();
        order.sort_unstable_by_key(|&i| self.candidates[i].address);

        let mut keep = vec![true; self.candidates.len()];
        let mut idx = 0usize;

        while idx < order.len() {
            let first_i = order[idx];
            let span_start = self.candidates[first_i].address;
            let mut span_end = span_start + self.candidates[first_i].byte_len();
            let mut group_end = idx + 1;

            while group_end < order.len() {
                let ci = order[group_end];
                let c_start = self.candidates[ci].address;
                let c_end = c_start + self.candidates[ci].byte_len();
                let new_end = span_end.max(c_end);
                if c_start.saturating_sub(span_end) <= LIVE_COALESCE_GAP
                    && new_end.saturating_sub(span_start) <= LIVE_MAX_SPAN
                {
                    span_end = new_end;
                    group_end += 1;
                } else {
                    break;
                }
            }

            let span_len = span_end.saturating_sub(span_start);
            let mut buf = vec![0u8; span_len];
            let read_ok = reader.read_bytes(span_start, &mut buf).ok();

            for &ci in &order[idx..group_end] {
                let cand = &mut self.candidates[ci];
                let offset = cand.address - span_start;
                let len = cand.byte_len();

                let raw_val = if let Some(n) = read_ok {
                    if offset + len <= n {
                        decode_logical_value(
                            &buf[offset..offset + len],
                            cand.value_type,
                            cand.scale,
                        )
                    } else {
                        None
                    }
                } else {
                    // Fallback su lettura singola se uno span parziale interseca una pagina non mappata
                    let mut single = [0u8; 8];
                    reader
                        .read_bytes(cand.address, &mut single[..len])
                        .ok()
                        .filter(|&n| n == len)
                        .and_then(|_| {
                            decode_logical_value(&single[..len], cand.value_type, cand.scale)
                        })
                };

                let Some(new_val) = raw_val else {
                    keep[ci] = false;
                    continue;
                };

                // Scarta valori chiaramente corrotti o negativi/overflow
                if !new_val.is_finite() || new_val < 0.0 || new_val > 1e18 {
                    keep[ci] = false;
                    continue;
                }

                let prev_val = cand.current_value;
                let dt = (now_secs - cand.last_seen_secs).max(0.01);
                let delta = new_val - prev_val;

                // Scarta salti caotici da puntatori o buffer binari (es. >10x in 200ms)
                let jump_baseline = prev_val.abs().max(1000.0);
                if delta.abs() > (jump_baseline * 10.0).max(500_000.0) {
                    keep[ci] = false;
                    continue;
                }

                cand.previous_value = prev_val;
                cand.current_value = new_val;
                cand.min_seen = cand.min_seen.min(new_val);
                cand.max_seen = cand.max_seen.max(new_val);
                cand.last_seen_secs = now_secs;
                cand.total_samples = cand.total_samples.saturating_add(1);

                if delta.abs() > 1e-4 {
                    cand.changes_count = cand.changes_count.saturating_add(1);
                    cand.last_change_secs = now_secs;
                    cand.total_abs_delta += delta.abs();
                    let new_dir: i8 = if delta > 0.0 { 1 } else { -1 };
                    if cand.last_dir != 0 && cand.last_dir != new_dir {
                        cand.oscillation_flips = cand.oscillation_flips.saturating_add(1);
                    }
                    cand.last_dir = new_dir;

                    if delta > 0.0 {
                        cand.inc_steps = cand.inc_steps.saturating_add(1);
                    } else {
                        cand.dec_steps = cand.dec_steps.saturating_add(1);

                        // Rilevazione spesa SOLO quando `watch_for_spend` è attivo esplicitamente
                        // E il candidato NON è puro rumore oscillante a media nulla!
                        let drop_mag = -delta;
                        let drop_ratio = if prev_val > 0.0 {
                            drop_mag / prev_val
                        } else {
                            0.0
                        };
                        let net_eff = (cand.current_value - cand.initial_value)
                            / cand.total_abs_delta.max(1e-6);
                        let is_pure_oscillator =
                            cand.oscillation_flips >= 4 && net_eff.abs() < 0.20;
                        if self.watch_for_spend
                            && !is_pure_oscillator
                            && drop_mag >= 1.0
                            && drop_ratio <= 0.995
                        {
                            cand.spend_drop_detected = Some(drop_mag);
                        }
                    }

                    // Revoca badge SPEND! solo se si rivela un vero oscillatore a trend netto quasi nullo
                    let net_eff =
                        (cand.current_value - cand.initial_value) / cand.total_abs_delta.max(1e-6);
                    if cand.oscillation_flips >= 4 && net_eff.abs() < 0.20 {
                        cand.spend_drop_detected = None;
                    }

                    let inst_rate = delta / dt;
                    cand.rate_per_sec = if cand.changes_count == 1 {
                        inst_rate
                    } else {
                        cand.rate_per_sec * 0.65 + inst_rate * 0.35
                    };
                } else {
                    // Smorza dolcemente il rate se fermo
                    cand.rate_per_sec *= 0.80;
                }

                if delta.abs() > 1e-4 || !cand.recent_values.is_empty() {
                    if cand.recent_values.len() >= MAX_SAMPLE_HISTORY {
                        cand.recent_values.remove(0);
                    }
                    cand.recent_values.push((now_secs, new_val));
                }
            }

            idx = group_end;
        }

        // Mantiene tutti i candidati validi (scarta solo pagine non mappate, NaN o salti da puntatori):
        // i candidati statici scendono in fondo tramite il punteggio, così un gioco che aggiorna
        // i soldi lentamente o va in pausa su Alt-Tab non perde mai l'indirizzo reale prima del
        // raffinamento esplicito (Still Growing / Just Dropped / Narrow by Value).
        let mut retained = Vec::with_capacity(self.candidates.len());
        for (i, cand) in self.candidates.drain(..).enumerate() {
            if keep[i] {
                retained.push(cand);
            }
        }

        self.candidates = retained;
        if allow_resort {
            self.rescore_and_sort();
        } else {
            self.rescore_in_place();
        }
        Ok(self.candidates.len())
    }

    /// Riordina esplicitamente i candidati per punteggio (es. premendo "Sort Now").
    pub fn sort_candidates_now(&mut self) {
        self.rescore_and_sort();
    }

    /// Mantiene solo i candidati che hanno subito un calo (es. subito dopo una spesa).
    pub fn refine_dropped(&mut self) -> usize {
        self.candidates.retain(|c| {
            c.spend_drop_detected.is_some()
                || c.dec_steps > 0
                || c.current_value + 1e-4 < c.initial_value
        });
        self.rescore_and_sort();
        self.candidates.len()
    }

    /// Mantiene solo i candidati che stanno crescendo.
    pub fn refine_increased(&mut self) -> usize {
        self.candidates
            .retain(|c| c.inc_steps > 0 || c.current_value > c.initial_value + 1e-4);
        self.rescore_and_sort();
        self.candidates.len()
    }

    /// Mantiene solo i candidati rimasti invariati nell'ultimo intervallo.
    pub fn refine_unchanged(&mut self) -> usize {
        self.candidates
            .retain(|c| (c.current_value - c.previous_value).abs() <= 1e-4);
        self.rescore_and_sort();
        self.candidates.len()
    }

    /// Restringe ulteriormente i candidati attuali a un nuovo intervallo approssimativo.
    pub fn refine_by_range(&mut self, min: f64, max: f64) -> usize {
        self.approx_center = Some((min + max) * 0.5);
        self.candidates
            .retain(|c| c.current_value >= min && c.current_value <= max);
        self.rescore_and_sort();
        self.candidates.len()
    }

    fn rescore_in_place(&mut self) {
        let behavior = self.behavior;
        let center = self.approx_center;

        let replica_key = |c: &MoneyCandidate| -> (u8, i64, i64) {
            let v_step = (c.current_value.abs() * 0.005).max(10.0);
            let r_step = (c.rate_per_sec.abs() * 0.08).max(5.0);
            (
                c.value_type as u8,
                (c.current_value / v_step).round() as i64,
                (c.rate_per_sec / r_step).round() as i64,
            )
        };
        let mut replica_counts: HashMap<(u8, i64, i64), usize> =
            HashMap::with_capacity(self.candidates.len().min(4096));
        for c in &self.candidates {
            if c.changes_count > 0 {
                *replica_counts.entry(replica_key(c)).or_insert(0) += 1;
            }
        }

        for c in &mut self.candidates {
            let replicas = if c.changes_count > 0 {
                replica_counts.get(&replica_key(c)).copied().unwrap_or(1)
            } else {
                1
            };
            let (conf, timer_flag) = score_candidate(c, behavior, center, replicas);
            c.confidence = conf;
            c.likely_timer_or_fps = timer_flag;
        }
    }

    fn rescore_and_sort(&mut self) {
        self.rescore_in_place();

        self.candidates.sort_by(|a, b| {
            b.spend_drop_detected
                .is_some()
                .cmp(&a.spend_drop_detected.is_some())
                .then_with(|| b.confidence.cmp(&a.confidence))
                .then_with(|| a.likely_timer_or_fps.cmp(&b.likely_timer_or_fps))
                .then_with(|| a.oscillation_flips.cmp(&b.oscillation_flips))
                .then_with(|| a.address.cmp(&b.address))
        });
    }
}

fn make_candidate(
    address: usize,
    value_type: ValueType,
    scale: f64,
    region_category: RegionCategory,
    current_value: f64,
    prev_opt: Option<f64>,
    dt_secs: f64,
) -> MoneyCandidate {
    let initial = prev_opt.unwrap_or(current_value);
    let delta = current_value - initial;
    let changed = prev_opt.is_some() && delta.abs() > 1e-4;
    let rate = if changed && dt_secs > 0.0 {
        delta / dt_secs
    } else {
        0.0
    };
    let recent = if let Some(p) = prev_opt {
        vec![(0.0, p), (dt_secs, current_value)]
    } else {
        // Zero allocazioni heap finché il candidato non cambia davvero!
        Vec::new()
    };

    MoneyCandidate {
        address,
        value_type,
        scale,
        region_category,
        initial_value: initial,
        current_value,
        previous_value: initial,
        min_seen: initial.min(current_value),
        max_seen: initial.max(current_value),
        first_seen_secs: 0.0,
        last_seen_secs: dt_secs,
        last_change_secs: if changed { dt_secs } else { 0.0 },
        total_samples: if prev_opt.is_some() { 2 } else { 1 },
        changes_count: if changed { 1 } else { 0 },
        inc_steps: if changed && delta > 0.0 { 1 } else { 0 },
        dec_steps: if changed && delta < 0.0 { 1 } else { 0 },
        oscillation_flips: 0,
        total_abs_delta: if changed { delta.abs() } else { 0.0 },
        last_dir: if changed {
            if delta > 0.0 {
                1
            } else {
                -1
            }
        } else {
            0
        },
        rate_per_sec: rate,
        confidence: 50,
        spend_drop_detected: None,
        likely_timer_or_fps: false,
        recent_values: recent,
    }
}

fn blind_delta_matches(
    v0: f64,
    v1: f64,
    dt_secs: f64,
    vt: ValueType,
    behavior: MoneyBehavior,
) -> bool {
    if !v0.is_finite() || !v1.is_finite() || v0 < 0.0 || v1 < 1.0 || v1 > 1e15 {
        return false;
    }
    if is_probable_unix_timestamp(v0) || is_probable_unix_timestamp(v1) {
        return false;
    }

    let delta = v1 - v0;
    if delta.abs() < 1e-3 {
        return false;
    }

    let dir_ok = match behavior {
        MoneyBehavior::IncreasingFast => delta > 0.0,
        MoneyBehavior::DecreasingFast => delta < 0.0,
        MoneyBehavior::Fluctuating | MoneyBehavior::Steady => true,
    };
    if !dir_ok {
        return false;
    }

    // Esclude salti implausibili da puntatori o dati binari
    let max_reasonable_delta = (v0.abs() * 2.5).max(50_000.0);
    if delta.abs() > max_reasonable_delta {
        return false;
    }

    let rate = delta / dt_secs;
    !(is_engine_timer_rate(rate, vt) || is_fps_counter_rate(rate, vt))
}

fn score_candidate(
    c: &MoneyCandidate,
    behavior: MoneyBehavior,
    approx_center: Option<f64>,
    replica_count: usize,
) -> (u8, bool) {
    // Scala calibrata 1..=99: i candidati monotonici puliti stanno su 72..92%,
    // mentre solo una spesa confermata sotto `Watch for Spend` raggiunge 95..99% (niente 50 pareggi al 99%!).
    let mut score: i32 = 34;
    let mut timer_or_fps = false;

    // 1. Categoria regione memoria (Heap / Anonymous / Module .data molto più probabili dello Stack)
    match c.region_category {
        RegionCategory::Heap | RegionCategory::Anonymous => score += 8,
        RegionCategory::ExecutableOrLib => score += 6,
        RegionCategory::Stack => score -= 18,
        _ => score -= 10,
    }

    // 2. Corrispondenza con il valore approssimativo fornito dall'utente
    if let Some(center) = approx_center {
        let rel_err = (c.current_value - center).abs() / center.abs().max(1.0);
        if rel_err <= 0.015 {
            score += 22;
        } else if rel_err <= 0.05 {
            score += 17;
        } else if rel_err <= 0.14 {
            score += 10;
        } else if rel_err <= 0.35 {
            score += 4;
        } else if rel_err > 3.0 {
            score -= 10;
        }
    }

    // 2b. Penalità per sciami di contatori interni engine replicati (es. 7-50 copie identiche in UE5).
    // Soglia >= 7 così copie legittime della valuta (GameState + HUD + Widget + Save = 2-6 copie) non vengono penalizzate.
    if replica_count >= 14 {
        score -= 32;
    } else if replica_count >= 7 {
        score -= 20;
    }

    // 2c. Analisi efficienza del trend netto:
    // distingue soldi tycoon con bollette/spese periodiche (netto positivo, efficiency >= 0.30)
    // dal puro rumore oscillante dell'engine (audio/render/fisica a media quasi nulla, |efficiency| < 0.25).
    let net_delta = c.current_value - c.initial_value;
    let net_efficiency = if c.total_abs_delta > 1e-4 {
        net_delta / c.total_abs_delta
    } else {
        0.0
    };
    let is_zero_net_oscillator = c.oscillation_flips >= 3 && net_efficiency.abs() < 0.25;

    if behavior != MoneyBehavior::Fluctuating && is_zero_net_oscillator {
        if c.oscillation_flips >= 5 {
            score -= 55;
        } else {
            score -= 38;
        }
    }

    // 3. Analisi cinetica del movimento
    let span_dt = (c.last_seen_secs - c.first_seen_secs).max(0.05);
    let overall_rate = net_delta / span_dt;
    let effective_rate = if c.changes_count >= 2 {
        overall_rate
    } else {
        c.rate_per_sec
    };

    if c.changes_count > 0 {
        if is_engine_timer_rate(effective_rate, c.value_type) {
            score -= 48;
            timer_or_fps = true;
        } else if is_fps_counter_rate(effective_rate, c.value_type) {
            score -= 42;
            timer_or_fps = true;
        } else {
            match behavior {
                MoneyBehavior::IncreasingFast => {
                    if c.inc_steps >= 2 && c.dec_steps == 0 && c.oscillation_flips == 0 {
                        score += 24;
                    } else if net_delta > 0.0 && net_efficiency >= 0.30 {
                        // Crescita netta reale nonostante bollette/spese periodiche (tipico dei tycoon!)
                        score += 21;
                    } else if c.inc_steps >= 2 && c.spend_drop_detected.is_some() {
                        score += 20;
                    } else if c.inc_steps >= 1 && net_delta > 0.0 {
                        score += 14;
                    } else if is_zero_net_oscillator || net_delta < 0.0 {
                        score -= 22;
                    } else {
                        score -= 8;
                    }
                }
                MoneyBehavior::DecreasingFast => {
                    if c.dec_steps >= 2 && c.inc_steps == 0 && c.oscillation_flips == 0 {
                        score += 24;
                    } else if net_delta < 0.0 && net_efficiency <= -0.30 {
                        score += 21;
                    } else if c.dec_steps >= 1 && net_delta < 0.0 {
                        score += 14;
                    } else {
                        score -= 22;
                    }
                }
                MoneyBehavior::Fluctuating => {
                    if c.inc_steps >= 1 && c.dec_steps >= 1 {
                        score += 22;
                    } else {
                        score += 10;
                    }
                }
                MoneyBehavior::Steady => {
                    if c.spend_drop_detected.is_some() {
                        score += 18;
                    } else if c.changes_count <= 2 {
                        score += 8;
                    } else {
                        score -= 12;
                    }
                }
            }
        }
    } else if c.total_samples >= 4 {
        match behavior {
            MoneyBehavior::Steady => score += 14,
            _ => score -= 24,
        }
    }

    // 4. Bonus tipo: i tipi nativi diretti prevalgono leggermente su x100 a parità di segnali
    if (c.scale - 1.0).abs() < 0.01 {
        score += 3;
    }

    // 5. Conferma tramite spesa sotto `Watch for Spend` (solo su candidati NON puro rumore oscillante!)
    if c.spend_drop_detected.is_some() && !timer_or_fps && !is_zero_net_oscillator {
        score = score.clamp(65, 92) + 30;
    } else {
        // Senza conferma spesa, limita il tetto a 92% così il 95-99% è riservato ai veri SPEND!
        score = score.min(92);
    }

    (score.clamp(1, 99) as u8, timer_or_fps)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::memory::ProcessVmIo;
    use std::sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    };

    #[test]
    fn parses_currency_shorthands_and_ranges() {
        let q1 = parse_currency_input("14.3K", MoneyBehavior::IncreasingFast).unwrap();
        assert!((q1.center - 14_300.0).abs() < 1e-3);
        assert!(q1.min < 14_300.0 && q1.max > 19_000.0);
        assert!(!q1.explicit_range);

        let q2 = parse_currency_input("$2.5M", MoneyBehavior::Fluctuating).unwrap();
        assert!((q2.center - 2_500_000.0).abs() < 1e-3);

        let q3 = parse_currency_input("€12,450", MoneyBehavior::Steady).unwrap();
        assert!((q3.center - 12_450.0).abs() < 1e-3);

        let q4 = parse_currency_input("12,50", MoneyBehavior::Steady).unwrap();
        assert!((q4.center - 12.5).abs() < 1e-3);

        let q5 = parse_currency_input("10K - 15K", MoneyBehavior::IncreasingFast).unwrap();
        assert!(q5.explicit_range);
        assert!((q5.min - 10_000.0).abs() < 1e-3);
        assert!((q5.max - 15_000.0).abs() < 1e-3);
    }

    #[test]
    fn kinetic_tracker_ranks_real_currency_above_timer_and_fps() {
        // Simuliamo 4 indirizzi in memoria:
        // 1) Soldi reali (crescono +120/s, poi subiscono una spesa di -400)
        // 2) Timer engine f32 (+1.0/s)
        // 3) Contatore FPS u32 (+60/s)
        // 4) Valore statico fermo
        let mut money = make_candidate(
            0x1000,
            ValueType::U32,
            1.0,
            RegionCategory::Heap,
            12_000.0,
            None,
            0.0,
        );
        money.initial_value = 12_000.0;
        money.previous_value = 12_360.0;
        money.current_value = 11_960.0; // spesa -400
        money.first_seen_secs = 0.0;
        money.last_seen_secs = 3.0;
        money.total_samples = 10;
        money.changes_count = 6;
        money.inc_steps = 5;
        money.dec_steps = 1;
        money.rate_per_sec = 120.0;
        money.spend_drop_detected = Some(400.0);

        let mut timer = make_candidate(
            0x2000,
            ValueType::F32,
            1.0,
            RegionCategory::Heap,
            12_003.0,
            Some(12_000.0),
            3.0,
        );
        timer.total_samples = 10;
        timer.changes_count = 9;
        timer.inc_steps = 9;
        timer.rate_per_sec = 1.0;

        let mut fps = make_candidate(
            0x3000,
            ValueType::U32,
            1.0,
            RegionCategory::Heap,
            12_180.0,
            Some(12_000.0),
            3.0,
        );
        fps.total_samples = 10;
        fps.changes_count = 9;
        fps.inc_steps = 9;
        fps.rate_per_sec = 60.0;

        let mut static_val = make_candidate(
            0x4000,
            ValueType::U32,
            1.0,
            RegionCategory::Heap,
            12_000.0,
            None,
            3.0,
        );
        static_val.total_samples = 10;

        let mut session = MoneyTrackerSession::new();
        session.behavior = MoneyBehavior::IncreasingFast;
        session.approx_center = Some(12_000.0);
        session.candidates = vec![static_val, timer, fps, money];
        session.rescore_and_sort();

        assert_eq!(session.candidates[0].address, 0x1000);
        assert!(session.candidates[0].confidence >= 95);
        assert!(!session.candidates[0].likely_timer_or_fps);

        let timer_entry = session
            .candidates
            .iter()
            .find(|c| c.address == 0x2000)
            .unwrap();
        assert!(timer_entry.likely_timer_or_fps);
        assert!(timer_entry.confidence < 40);

        let fps_entry = session
            .candidates
            .iter()
            .find(|c| c.address == 0x3000)
            .unwrap();
        assert!(fps_entry.likely_timer_or_fps);
        assert!(fps_entry.confidence < 45);
    }

    #[test]
    fn approx_scan_matches_cents_scaled_currency_and_encodes_write() {
        // $847.29 salvato in memoria come intero x100 = 84_729
        let mut boxed_cents: Box<u32> = Box::new(84_729);
        let addr = (&*boxed_cents as *const u32) as usize;

        let io = ProcessVmIo::new(std::process::id());
        let progress = ScanProgressTracker::new();
        let mut session = MoneyTrackerSession::new();
        let cfg = MoneyDiscoveryConfig {
            mode: MoneyScanMode::ApproxValue,
            behavior: MoneyBehavior::Steady,
            range: Some((840.0, 855.0)),
            approx_center: Some(847.29),
            include_cents: true,
            ..Default::default()
        };

        session
            .discover_with_progress(&io, &cfg, &progress)
            .expect("approx cents discovery should succeed");

        let found = session
            .candidates()
            .iter()
            .find(|c| c.address == addr && c.value_type == ValueType::U32);
        assert!(found.is_some(), "should find cents-scaled currency address");
        let cand = found.unwrap();
        assert!((cand.scale - 100.0).abs() < 0.01);
        assert!((cand.current_value - 847.29).abs() < 0.01);

        // Verifica encoding scrittura logica ($999.50 -> 99_950)
        let bytes = encode_scaled_money_bytes(999.50, cand.value_type, cand.scale).unwrap();
        assert_eq!(u32::from_ne_bytes(bytes.try_into().unwrap()), 99_950);
        *boxed_cents = 99_950;
        assert_eq!(*boxed_cents, 99_950);
    }

    #[test]
    fn live_tick_detects_spend_drop_on_live_process_memory() {
        let mut wallet = Box::new(45_678_u32);
        let addr = (&*wallet as *const u32) as usize;

        let io = ProcessVmIo::new(std::process::id());
        let mut session = MoneyTrackerSession::new();
        session.behavior = MoneyBehavior::IncreasingFast;
        session.approx_center = Some(45_678.0);
        session.candidates.push(make_candidate(
            addr,
            ValueType::U32,
            1.0,
            RegionCategory::Heap,
            45_678.0,
            None,
            0.0,
        ));

        // 1. Soldi aumentano
        *wallet = 46_200;
        session.sample_live_tick(&io, true).unwrap();
        assert_eq!(session.candidates[0].inc_steps, 1);
        assert!(session.candidates[0].spend_drop_detected.is_none());

        // 2. Spesa improvvisa (-1_200)
        session.set_watch_for_spend(true);
        *wallet = 45_000;
        session.sample_live_tick(&io, true).unwrap();
        assert_eq!(session.candidates[0].spend_drop_detected, Some(1200.0));
        assert!(session.candidates[0].confidence >= 95);
    }

    #[test]
    fn oscillating_noise_never_triggers_fake_spend_or_beats_monotonic_money() {
        let mut money = Box::new(250_000.0_f64);
        let mut osc = Box::new(250_000.0_f32);
        let money_addr = (&*money as *const f64) as usize;
        let osc_addr = (&*osc as *const f32) as usize;

        let io = ProcessVmIo::new(std::process::id());
        let mut session = MoneyTrackerSession::new();
        session.behavior = MoneyBehavior::IncreasingFast;
        session.approx_center = Some(250_000.0);
        session.candidates = vec![
            make_candidate(
                osc_addr,
                ValueType::F32,
                1.0,
                RegionCategory::Anonymous,
                250_000.0,
                None,
                0.0,
            ),
            make_candidate(
                money_addr,
                ValueType::F64,
                1.0,
                RegionCategory::Anonymous,
                250_000.0,
                None,
                0.0,
            ),
        ];

        // 4 tick: money sale in modo monotonico, osc oscilla su/giù/su/giù
        let osc_vals = [250_500.0_f32, 249_800.0, 250_400.0, 249_700.0];
        for (step, &ov) in osc_vals.iter().enumerate() {
            *money += 40.0;
            *osc = ov;
            session.sample_live_tick(&io, step == 3).unwrap();
        }

        // Senza Watch for Spend, l'oscillatore NON deve avere badge SPEND! e deve stare ben sotto `money`
        assert_eq!(session.candidates[0].address, money_addr);
        let osc_c = session
            .candidates
            .iter()
            .find(|c| c.address == osc_addr)
            .unwrap();
        assert!(osc_c.spend_drop_detected.is_none());
        assert!(osc_c.oscillation_flips >= 3);
        assert!(session.candidates[0].confidence > osc_c.confidence + 30);

        // Verifica anche il range stretto di Narrow by Value (±4% per 255k)
        let (n_lo, n_hi) = parse_narrow_range("255k").unwrap();
        assert!(n_lo > 240_000.0 && n_hi < 268_000.0);
    }

    #[test]
    fn tycoon_money_with_periodic_upkeep_bills_beats_oscillating_noise() {
        // Simula Data Center Tycoon: i soldi salgono di +25 (ricavi) e scendono di -6 (elettricità)
        // alternandosi -> crescita netta forte (+57 su 93 totale, efficiency ~0.61), NON deve essere
        // affossato come rumore oscillante!
        let mut money = Box::new(9_900_u32);
        let mut jitter = Box::new(9_900_u32);
        let money_addr = (&*money as *const u32) as usize;
        let jitter_addr = (&*jitter as *const u32) as usize;

        let io = ProcessVmIo::new(std::process::id());
        let mut session = MoneyTrackerSession::new();
        session.behavior = MoneyBehavior::IncreasingFast;
        session.approx_center = Some(9_900.0);
        session.candidates = vec![
            make_candidate(
                jitter_addr,
                ValueType::U32,
                1.0,
                RegionCategory::Anonymous,
                9_900.0,
                None,
                0.0,
            ),
            make_candidate(
                money_addr,
                ValueType::U32,
                1.0,
                RegionCategory::Anonymous,
                9_900.0,
                None,
                0.0,
            ),
        ];

        let money_seq = [9_925, 9_919, 9_944, 9_938, 9_963, 9_957];
        let jitter_seq = [9_940, 9_870, 9_935, 9_865, 9_930, 9_880];
        for i in 0..money_seq.len() {
            *money = money_seq[i];
            *jitter = jitter_seq[i];
            session
                .sample_live_tick(&io, i + 1 == money_seq.len())
                .unwrap();
        }

        assert_eq!(session.candidates[0].address, money_addr);
        assert!(
            session.candidates[0].confidence >= 75,
            "tycoon money with periodic upkeep should score high, got {}",
            session.candidates[0].confidence
        );
        let jitter_c = session
            .candidates
            .iter()
            .find(|c| c.address == jitter_addr)
            .unwrap();
        assert!(
            session.candidates[0].confidence > jitter_c.confidence + 35,
            "tycoon money ({}) must strongly outrank zero-net jitter ({})",
            session.candidates[0].confidence,
            jitter_c.confidence
        );
    }

    #[test]
    fn blind_kinetic_discovery_finds_mutating_money_without_input() {
        // Test sintetico leggero sul solo filtro cinetico + live memory senza numero:
        // verifichiamo che un contatore che sale di +250 ogni 30ms venga trovato dal blind matcher.
        let stop = Arc::new(AtomicBool::new(false));
        let stop_bg = Arc::clone(&stop);
        let wallet = Arc::new(std::sync::atomic::AtomicU32::new(50_000));
        let wallet_bg = Arc::clone(&wallet);
        let addr = (Arc::as_ptr(&wallet) as *const std::sync::atomic::AtomicU32) as usize;

        let handle = std::thread::spawn(move || {
            while !stop_bg.load(Ordering::Relaxed) {
                wallet_bg.fetch_add(250, Ordering::Relaxed);
                std::thread::sleep(Duration::from_millis(25));
            }
        });

        let io = ProcessVmIo::new(std::process::id());
        let progress = ScanProgressTracker::new();
        let mut session = MoneyTrackerSession::new();
        let cfg = MoneyDiscoveryConfig {
            mode: MoneyScanMode::AutoDetectNoNumber,
            behavior: MoneyBehavior::IncreasingFast,
            batch_window_ms: 120,
            ..Default::default()
        };

        session
            .discover_with_progress(&io, &cfg, &progress)
            .expect("blind kinetic scan should succeed");

        stop.store(true, Ordering::Relaxed);
        let _ = handle.join();

        assert!(
            session
                .candidates()
                .iter()
                .any(|c| c.address == addr && c.value_type == ValueType::U32),
            "blind kinetic discovery should detect rapidly increasing wallet at 0x{:X}",
            addr
        );
    }

    #[test]
    fn approx_scan_does_not_drop_matches_when_chunk_exceeds_1024_hits() {
        // Regression test: un blocco con >1024 match (es. 2500 interi a 130_700) NON deve
        // far esplodere `found_counter` né scartare gli indirizzi del blocco o i blocchi successivi.
        let mut block: Vec<u32> = vec![130_700; 2_500];
        let last_addr = (&block[2_499] as *const u32) as usize;

        let io = ProcessVmIo::new(std::process::id());
        let progress = ScanProgressTracker::new();
        let mut session = MoneyTrackerSession::new();
        let q = parse_currency_input("130k", MoneyBehavior::IncreasingFast).unwrap();
        let cfg = MoneyDiscoveryConfig {
            mode: MoneyScanMode::ApproxValue,
            behavior: MoneyBehavior::Steady,
            range: Some((q.min, q.max)),
            approx_center: Some(q.center),
            include_cents: false,
            ..Default::default()
        };

        session
            .discover_with_progress(&io, &cfg, &progress)
            .expect("approx scan should succeed without counter explosion");

        assert!(
            session
                .candidates()
                .iter()
                .any(|c| c.address == last_addr && c.value_type == ValueType::U32),
            "must preserve matches even after >1024 hits in the same chunk (addr 0x{:X})",
            last_addr
        );
        // Mantiene vivo `block` fino a fine test
        block[0] = 130_701;
        assert_eq!(block[0], 130_701);
    }

    #[test]
    fn approx_scan_finds_4byte_aligned_double_and_never_wipes_paused_game_pool() {
        // Regression test: `f64` allineato a 4 byte (offset 4 dentro buffer da 16 byte) +
        // verifica che il pruning NON cancelli tutti i candidati se il gioco è fermo in background.
        let mut raw_buf = Box::new([0u32; 4]);
        let f64_bytes = 130_700.5_f64.to_ne_bytes();
        // Scrive il double all'offset +4 (addr % 8 == 4 se raw_buf è allineato a 8)
        let base_ptr = raw_buf.as_mut_ptr() as *mut u8;
        let offset = if (base_ptr as usize).is_multiple_of(8) {
            4
        } else {
            0
        };
        let target_addr = (base_ptr as usize) + offset;
        unsafe {
            std::ptr::copy_nonoverlapping(f64_bytes.as_ptr(), base_ptr.add(offset), 8);
        }

        let io = ProcessVmIo::new(std::process::id());
        let progress = ScanProgressTracker::new();
        let mut session = MoneyTrackerSession::new();
        let cfg = MoneyDiscoveryConfig {
            mode: MoneyScanMode::ApproxValue,
            behavior: MoneyBehavior::Steady,
            range: Some((125_000.0, 140_000.0)),
            approx_center: Some(130_000.0),
            include_cents: false,
            ..Default::default()
        };

        session
            .discover_with_progress(&io, &cfg, &progress)
            .expect("approx scan should find 4-byte-aligned f64");

        assert!(
            session
                .candidates()
                .iter()
                .any(|c| c.address == target_addr && c.value_type == ValueType::F64),
            "should find 4-byte aligned f64 currency at 0x{:X}",
            target_addr
        );

        // Simula 15 tick senza movimenti (gioco in pausa / Alt-Tab): i candidati NON devono azzerarsi
        session.started_at = Instant::now() - Duration::from_secs(10);
        session.total_ticks = 15;
        let remaining = session.sample_live_tick(&io, true).unwrap();
        assert!(
            remaining > 0
                && session
                    .candidates()
                    .iter()
                    .any(|c| c.address == target_addr && c.value_type == ValueType::F64),
            "stagnant pruning must never wipe candidates when game is paused or slow-ticking"
        );
    }

    #[test]
    fn two_pass_kinetic_approx_scan_isolates_growing_double_from_static_decoys() {
        // 3000 decoy statici + 1 vero double in crescita continua -> Pass 2 deve isolare il vero double!
        let decoys: Vec<u32> = vec![258_000; 3_000];
        let stop = Arc::new(AtomicBool::new(false));
        let stop_bg = Arc::clone(&stop);
        let money_bits = Arc::new(std::sync::atomic::AtomicU64::new(258_100.25_f64.to_bits()));
        let money_bg = Arc::clone(&money_bits);
        let addr = (Arc::as_ptr(&money_bits) as *const std::sync::atomic::AtomicU64) as usize;

        let handle = std::thread::spawn(move || {
            let mut val = 258_100.25_f64;
            while !stop_bg.load(Ordering::Relaxed) {
                val += 29.60;
                money_bg.store(val.to_bits(), Ordering::Relaxed);
                std::thread::sleep(Duration::from_millis(30));
            }
        });

        let io = ProcessVmIo::new(std::process::id());
        let progress = ScanProgressTracker::new();
        let mut session = MoneyTrackerSession::new();
        let cfg = MoneyDiscoveryConfig {
            mode: MoneyScanMode::ApproxValue,
            behavior: MoneyBehavior::IncreasingFast,
            range: Some((230_000.0, 340_000.0)),
            approx_center: Some(258_000.0),
            include_cents: false,
            approx_kinetic_window_ms: 140,
            ..Default::default()
        };

        session
            .discover_with_progress(&io, &cfg, &progress)
            .expect("2-pass kinetic approx scan should succeed");

        stop.store(true, Ordering::Relaxed);
        let _ = handle.join();
        assert_eq!(decoys.len(), 3_000);

        let found = session
            .candidates()
            .iter()
            .find(|c| c.address == addr && c.value_type == ValueType::F64);
        assert!(
            found.is_some(),
            "2-pass kinetic approx scan should find growing f64 wallet at 0x{:X}",
            addr
        );
        let cand = found.unwrap();
        assert!(cand.inc_steps >= 1 && cand.rate_per_sec > 0.0);
        // Nessuno dei 3000 decoy statici deve sopravvivere al Pass 2 cinetico
        let decoy_start = decoys.as_ptr() as usize;
        let decoy_end = decoy_start + decoys.len() * 4;
        assert!(
            !session
                .candidates()
                .iter()
                .any(|c| c.address >= decoy_start && c.address < decoy_end),
            "static decoys should be eliminated by 2-pass kinetic discovery"
        );
    }
}
