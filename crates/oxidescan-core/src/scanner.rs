//! Motore di scansione parallela con `rayon` (con supporto Cheat Engine completo,
//! thread pool configurabile, cancellazione istantanea e `next_scan` coalescente).

use std::cmp::Ordering;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering as AtomicOrdering};
use std::time::Instant;

use rayon::prelude::*;

use crate::error::{CoreError, Result};
use crate::memory::{MemoryReader, MemoryRegion};
use crate::types::{ScanType, ScanValue, ValueTrend, ValueType};

/// Limite globale massimo di match trattenuti in RAM da una singola scansione
/// (evita OOM su `UnknownInitialValue` o range molto ampi su processi da molti GB).
pub const MAX_SCAN_MATCHES: usize = 1_500_000;

/// Singolo match trovato in memoria.
#[derive(Debug, Clone, PartialEq)]
pub struct ScanMatch {
    pub address: usize,
    pub current: ScanValue,
    pub previous: Option<ScanValue>,
}

impl ScanMatch {
    pub fn trend(&self) -> ValueTrend {
        match &self.previous {
            Some(prev) => match self.current.cmp_values(prev) {
                Some(Ordering::Greater) => ValueTrend::Increased,
                Some(Ordering::Less) => ValueTrend::Decreased,
                _ => ValueTrend::Unchanged,
            },
            None => ValueTrend::Unchanged,
        }
    }
}

/// Telemetria di una scansione completata o in corso.
#[derive(Debug, Clone, Default)]
pub struct ScanTelemetry {
    pub bytes_scanned: usize,
    pub total_bytes: usize,
    pub elapsed_ms: f64,
    pub match_count: usize,
    pub truncated: bool,
    pub cancelled: bool,
}

impl ScanTelemetry {
    pub fn progress_ratio(&self) -> f32 {
        if self.total_bytes == 0 {
            return 0.0;
        }
        (self.bytes_scanned as f64 / self.total_bytes as f64).clamp(0.0, 1.0) as f32
    }

    pub fn throughput_gbps(&self) -> f64 {
        if self.elapsed_ms <= 0.0 || self.bytes_scanned == 0 {
            return 0.0;
        }
        let gigabytes = self.bytes_scanned as f64 / (1024.0 * 1024.0 * 1024.0);
        let seconds = self.elapsed_ms / 1000.0;
        gigabytes / seconds
    }

    /// Stringa telemetria compatta: `"100% - 1.8 GB scanned in 34ms (52.9 GB/s)"`
    pub fn summary_text(&self) -> String {
        if self.total_bytes == 0 {
            return String::new();
        }
        let pct = (self.progress_ratio() * 100.0).round() as u32;
        let vol_str = format_bytes_volume(self.bytes_scanned);
        let gbps = self.throughput_gbps();
        let suffix = if self.cancelled {
            " [cancelled]"
        } else if self.truncated {
            " [capped]"
        } else {
            ""
        };
        format!(
            "{}% - {} scanned in {:.0}ms ({:.1} GB/s){}",
            pct,
            vol_str,
            self.elapsed_ms.max(1.0),
            gbps,
            suffix
        )
    }
}

pub fn format_bytes_volume(bytes: usize) -> String {
    const GB: f64 = 1024.0 * 1024.0 * 1024.0;
    const MB: f64 = 1024.0 * 1024.0;
    const KB: f64 = 1024.0;

    let b = bytes as f64;
    if b >= GB * 0.1 {
        format!("{:.1} GB", b / GB)
    } else if b >= MB {
        format!("{:.1} MB", b / MB)
    } else if b >= KB {
        format!("{:.1} KB", b / KB)
    } else {
        format!("{} B", bytes)
    }
}

/// Tracker atomico condiviso tra i worker Rayon e la GUI per progresso live e cancellazione.
#[derive(Debug, Default)]
pub struct ScanProgressTracker {
    bytes_scanned: AtomicUsize,
    total_bytes: AtomicUsize,
    cancelled: AtomicBool,
}

impl ScanProgressTracker {
    pub fn new() -> Self {
        Self::default()
    }

    /// Inizializza i contatori di avanzamento per una scansione senza cancellare un eventuale
    /// segnale di annullamento arrivato prima dell'avvio dei worker.
    pub fn reset(&self, total_bytes: usize) {
        self.bytes_scanned.store(0, AtomicOrdering::SeqCst);
        self.total_bytes.store(total_bytes, AtomicOrdering::SeqCst);
    }

    #[inline]
    pub fn add_scanned(&self, bytes: usize) {
        self.bytes_scanned.fetch_add(bytes, AtomicOrdering::Relaxed);
    }

    pub fn cancel(&self) {
        self.cancelled.store(true, AtomicOrdering::SeqCst);
    }

    #[inline]
    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(AtomicOrdering::Relaxed)
    }

    pub fn snapshot(&self) -> (usize, usize) {
        (
            self.bytes_scanned.load(AtomicOrdering::Relaxed),
            self.total_bytes.load(AtomicOrdering::Relaxed),
        )
    }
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
struct ScanWorkChunk {
    base_address: usize,
    scan_len: usize,
    read_len: usize,
}

fn build_work_chunks(
    regions: &[MemoryRegion],
    chunk_size: usize,
    pattern_len: usize,
) -> (Vec<ScanWorkChunk>, usize) {
    let mut chunks = Vec::new();
    let mut total_bytes = 0usize;
    let overlap = pattern_len.saturating_sub(1);

    for region in regions {
        let size = region.size();
        if size < pattern_len {
            continue;
        }
        total_bytes += size;

        let mut offset = 0usize;
        while offset < size {
            let remaining = size - offset;
            let scan_len = remaining.min(chunk_size);
            let read_len = (scan_len + overlap).min(remaining);
            if read_len >= pattern_len {
                chunks.push(ScanWorkChunk {
                    base_address: region.start + offset,
                    scan_len,
                    read_len,
                });
            }
            offset += scan_len;
        }
    }

    (chunks, total_bytes)
}

#[inline]
fn slice_matches_target(slice: &[u8], target: &ScanValue, needle: &[u8]) -> bool {
    match target {
        ScanValue::F32(target_f32) => {
            if let Ok(arr) = <[u8; 4]>::try_from(slice) {
                let val = f32::from_ne_bytes(arr);
                val.is_finite() && (val - *target_f32).abs() <= 1e-3
            } else {
                false
            }
        }
        ScanValue::F64(target_f64) => {
            if let Ok(arr) = <[u8; 8]>::try_from(slice) {
                let val = f64::from_ne_bytes(arr);
                val.is_finite() && (val - *target_f64).abs() <= 1e-6
            } else {
                false
            }
        }
        _ => slice == needle,
    }
}

fn evaluate_condition(
    new_val: &ScanValue,
    old_val: Option<&ScanValue>,
    scan_type: ScanType,
    target: Option<&ScanValue>,
    secondary: Option<&ScanValue>,
) -> bool {
    match scan_type {
        ScanType::ExactValue => {
            if let Some(t) = target {
                new_val.cmp_values(t) == Some(Ordering::Equal)
            } else {
                false
            }
        }
        ScanType::BiggerThan => {
            if let Some(t) = target {
                new_val.cmp_values(t) == Some(Ordering::Greater)
            } else {
                false
            }
        }
        ScanType::SmallerThan => {
            if let Some(t) = target {
                new_val.cmp_values(t) == Some(Ordering::Less)
            } else {
                false
            }
        }
        ScanType::ValueBetween => {
            if let (Some(low), Some(high)) = (target, secondary) {
                let ge_low = matches!(
                    new_val.cmp_values(low),
                    Some(Ordering::Greater | Ordering::Equal)
                );
                let le_high = matches!(
                    new_val.cmp_values(high),
                    Some(Ordering::Less | Ordering::Equal)
                );
                ge_low && le_high
            } else {
                false
            }
        }
        ScanType::UnknownInitialValue => true,
        ScanType::Increased => {
            if let Some(old) = old_val {
                new_val.cmp_values(old) == Some(Ordering::Greater)
            } else {
                false
            }
        }
        ScanType::IncreasedBy => {
            if let (Some(old), Some(delta)) = (old_val, target) {
                if let (Some(n), Some(o), Some(d)) =
                    (new_val.as_f64(), old.as_f64(), delta.as_f64())
                {
                    ((n - o) - d).abs() <= 1e-3
                } else {
                    false
                }
            } else {
                false
            }
        }
        ScanType::Decreased => {
            if let Some(old) = old_val {
                new_val.cmp_values(old) == Some(Ordering::Less)
            } else {
                false
            }
        }
        ScanType::DecreasedBy => {
            if let (Some(old), Some(delta)) = (old_val, target) {
                if let (Some(n), Some(o), Some(d)) =
                    (new_val.as_f64(), old.as_f64(), delta.as_f64())
                {
                    ((o - n) - d).abs() <= 1e-3
                } else {
                    false
                }
            } else {
                false
            }
        }
        ScanType::Changed => {
            if let Some(old) = old_val {
                new_val.cmp_values(old) != Some(Ordering::Equal)
            } else {
                false
            }
        }
        ScanType::Unchanged => {
            if let Some(old) = old_val {
                new_val.cmp_values(old) == Some(Ordering::Equal)
            } else {
                false
            }
        }
    }
}

/// Sessione di scansione che mantiene i risultati tra `New Scan` e `Next Scan` (incluso Undo Scan).
#[derive(Debug, Default, Clone)]
pub struct ScannerSession {
    value_type: ValueType,
    pattern_len: usize,
    num_threads: Option<usize>,
    matches: Vec<ScanMatch>,
    previous_matches: Vec<ScanMatch>,
    last_telemetry: ScanTelemetry,
}

impl ScannerSession {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn set_num_threads(&mut self, threads: Option<usize>) {
        self.num_threads = threads.filter(|&n| n > 0);
    }

    pub fn num_threads(&self) -> Option<usize> {
        self.num_threads
    }

    pub fn value_type(&self) -> ValueType {
        self.value_type
    }

    pub fn matches(&self) -> &[ScanMatch] {
        &self.matches
    }

    pub fn can_undo(&self) -> bool {
        !self.previous_matches.is_empty()
    }

    pub fn undo_scan(&mut self) -> bool {
        if self.previous_matches.is_empty() {
            return false;
        }
        self.matches = std::mem::take(&mut self.previous_matches);
        self.last_telemetry.match_count = self.matches.len();
        true
    }

    pub fn last_telemetry(&self) -> &ScanTelemetry {
        &self.last_telemetry
    }

    pub fn clear(&mut self) {
        self.matches.clear();
        self.previous_matches.clear();
        self.last_telemetry = ScanTelemetry::default();
    }

    /// Scansione multi-tipo simultanea (`ValueType::All`).
    pub fn new_scan_all<R: MemoryReader>(
        &mut self,
        reader: &R,
        candidates: &[ScanValue],
        progress: Option<&ScanProgressTracker>,
    ) -> Result<ScanTelemetry> {
        let regions = reader.scannable_regions()?;
        self.new_scan_all_in_regions(reader, &regions, candidates, progress)
    }

    pub fn new_scan_all_in_regions<R: MemoryReader>(
        &mut self,
        reader: &R,
        regions: &[MemoryRegion],
        candidates: &[ScanValue],
        progress: Option<&ScanProgressTracker>,
    ) -> Result<ScanTelemetry> {
        if candidates.is_empty() {
            return Err(CoreError::InvalidScanOperation(
                "Nessun candidato valido per ValueType::All".into(),
            ));
        }

        let prepared: Vec<(ScanValue, Vec<u8>, usize)> = candidates
            .iter()
            .map(|c| {
                let bytes = c.to_bytes();
                let step = c.value_type().alignment().max(1);
                (c.clone(), bytes, step)
            })
            .filter(|(_, b, _)| !b.is_empty())
            .collect();

        let max_len = prepared.iter().map(|(_, b, _)| b.len()).max().unwrap_or(8);
        self.value_type = ValueType::All;
        self.pattern_len = max_len;
        self.previous_matches.clear();

        let chunk_size = reader.chunk_size().max(64 * 1024);
        let (work_chunks, total_bytes) = build_work_chunks(regions, chunk_size, max_len);

        if let Some(tracker) = progress {
            tracker.reset(total_bytes);
        }

        let started = Instant::now();
        let global_found = AtomicUsize::new(0);
        let truncated_flag = AtomicBool::new(false);

        let mut found: Vec<ScanMatch> = run_in_rayon_pool(self.num_threads, || {
            work_chunks
                .par_iter()
                .flat_map_iter(|chunk| {
                    if progress.is_some_and(ScanProgressTracker::is_cancelled) {
                        return Vec::new();
                    }
                    if global_found.load(AtomicOrdering::Relaxed) >= MAX_SCAN_MATCHES {
                        truncated_flag.store(true, AtomicOrdering::Relaxed);
                        if let Some(tracker) = progress {
                            tracker.add_scanned(chunk.scan_len);
                        }
                        return Vec::new();
                    }

                    let mut local_matches = Vec::new();
                    let mut buf = vec![0u8; chunk.read_len];

                    if let Ok(n) = reader.read_bytes(chunk.base_address, &mut buf) {
                        'cand: for (cand, needle, step) in &prepared {
                            let pat_len = needle.len();
                            if n < pat_len {
                                continue;
                            }
                            let limit = (n - pat_len).min(chunk.scan_len.saturating_sub(1));
                            let mut idx = 0usize;
                            while idx <= limit {
                                let window = &buf[idx..idx + pat_len];
                                if slice_matches_target(window, cand, needle) {
                                    let prev_total =
                                        global_found.fetch_add(1, AtomicOrdering::Relaxed);
                                    if prev_total >= MAX_SCAN_MATCHES {
                                        truncated_flag.store(true, AtomicOrdering::Relaxed);
                                        break 'cand;
                                    }
                                    let matched_val =
                                        ScanValue::from_bytes(cand.value_type(), window)
                                            .unwrap_or_else(|| cand.clone());
                                    local_matches.push(ScanMatch {
                                        address: chunk.base_address + idx,
                                        current: matched_val,
                                        previous: None,
                                    });
                                }
                                idx += *step;
                            }
                        }
                    }

                    if let Some(tracker) = progress {
                        tracker.add_scanned(chunk.scan_len);
                    }

                    local_matches
                })
                .collect()
        });

        found.sort_unstable_by_key(|m| (m.address, m.current.byte_len()));

        let cancelled = progress.is_some_and(ScanProgressTracker::is_cancelled);
        let bytes_scanned = progress
            .map(|p| p.snapshot().0.min(total_bytes))
            .unwrap_or(total_bytes);
        let elapsed_ms = started.elapsed().as_secs_f64() * 1000.0;
        let telemetry = ScanTelemetry {
            bytes_scanned,
            total_bytes,
            elapsed_ms,
            match_count: found.len(),
            truncated: truncated_flag.load(AtomicOrdering::Relaxed),
            cancelled,
        };

        self.matches = found;
        self.last_telemetry = telemetry.clone();
        Ok(telemetry)
    }

    pub fn new_scan<R: MemoryReader>(
        &mut self,
        reader: &R,
        value_type: ValueType,
        target: &ScanValue,
        progress: Option<&ScanProgressTracker>,
    ) -> Result<ScanTelemetry> {
        let regions = reader.scannable_regions()?;
        self.new_scan_in_regions(reader, &regions, value_type, target, progress)
    }

    pub fn new_scan_with_condition<R: MemoryReader>(
        &mut self,
        reader: &R,
        value_type: ValueType,
        scan_type: ScanType,
        target: Option<&ScanValue>,
        secondary: Option<&ScanValue>,
        progress: Option<&ScanProgressTracker>,
    ) -> Result<ScanTelemetry> {
        let regions = reader.scannable_regions()?;
        self.new_scan_with_condition_in_regions(
            reader, &regions, value_type, scan_type, target, secondary, progress,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn new_scan_with_condition_in_regions<R: MemoryReader>(
        &mut self,
        reader: &R,
        regions: &[MemoryRegion],
        value_type: ValueType,
        scan_type: ScanType,
        target: Option<&ScanValue>,
        secondary: Option<&ScanValue>,
        progress: Option<&ScanProgressTracker>,
    ) -> Result<ScanTelemetry> {
        if scan_type == ScanType::ExactValue {
            if let Some(t) = target {
                return self.new_scan_in_regions(reader, regions, value_type, t, progress);
            }
        }

        // Per ValueType::All su range/UnknownInitialValue scansioniamo i 3 tipi principali (4 Bytes, Float, Double)
        let types_to_scan: Vec<ValueType> = if value_type == ValueType::All {
            vec![ValueType::U32, ValueType::F32, ValueType::F64]
        } else {
            vec![value_type]
        };

        let max_item_len = types_to_scan
            .iter()
            .filter_map(|vt| vt.fixed_size())
            .max()
            .or_else(|| target.map(|t| t.byte_len()))
            .unwrap_or(4);

        self.value_type = value_type;
        self.pattern_len = max_item_len;
        self.previous_matches.clear();

        let chunk_size = reader.chunk_size().max(64 * 1024);
        let (work_chunks, total_bytes) = build_work_chunks(regions, chunk_size, max_item_len);

        if let Some(tracker) = progress {
            tracker.reset(total_bytes);
        }

        let started = Instant::now();
        let global_found = AtomicUsize::new(0);
        let truncated_flag = AtomicBool::new(false);

        let mut found: Vec<ScanMatch> = run_in_rayon_pool(self.num_threads, || {
            work_chunks
                .par_iter()
                .flat_map_iter(|chunk| {
                    if progress.is_some_and(ScanProgressTracker::is_cancelled) {
                        return Vec::new();
                    }
                    if global_found.load(AtomicOrdering::Relaxed) >= MAX_SCAN_MATCHES {
                        truncated_flag.store(true, AtomicOrdering::Relaxed);
                        if let Some(tracker) = progress {
                            tracker.add_scanned(chunk.scan_len);
                        }
                        return Vec::new();
                    }

                    let mut local_matches = Vec::new();
                    let mut buf = vec![0u8; chunk.read_len];

                    if let Ok(n) = reader.read_bytes(chunk.base_address, &mut buf) {
                        'types: for &concrete_vt in &types_to_scan {
                            let item_len = concrete_vt
                                .fixed_size()
                                .or_else(|| target.map(|t| t.byte_len()))
                                .unwrap_or(4);
                            if n < item_len {
                                continue;
                            }
                            let step = concrete_vt.alignment().max(1);
                            let limit = (n - item_len).min(chunk.scan_len.saturating_sub(1));
                            let mut idx = 0usize;
                            while idx <= limit {
                                let window = &buf[idx..idx + item_len];
                                if let Some(val) = ScanValue::from_bytes(concrete_vt, window) {
                                    if evaluate_condition(&val, None, scan_type, target, secondary)
                                    {
                                        let prev_total =
                                            global_found.fetch_add(1, AtomicOrdering::Relaxed);
                                        if prev_total >= MAX_SCAN_MATCHES {
                                            truncated_flag.store(true, AtomicOrdering::Relaxed);
                                            break 'types;
                                        }
                                        local_matches.push(ScanMatch {
                                            address: chunk.base_address + idx,
                                            current: val,
                                            previous: None,
                                        });
                                    }
                                }
                                idx += step;
                            }
                        }
                    }

                    if let Some(tracker) = progress {
                        tracker.add_scanned(chunk.scan_len);
                    }

                    local_matches
                })
                .collect()
        });

        found.sort_unstable_by_key(|m| (m.address, m.current.byte_len()));

        let cancelled = progress.is_some_and(ScanProgressTracker::is_cancelled);
        let bytes_scanned = progress
            .map(|p| p.snapshot().0.min(total_bytes))
            .unwrap_or(total_bytes);
        let elapsed_ms = started.elapsed().as_secs_f64() * 1000.0;
        let telemetry = ScanTelemetry {
            bytes_scanned,
            total_bytes,
            elapsed_ms,
            match_count: found.len(),
            truncated: truncated_flag.load(AtomicOrdering::Relaxed),
            cancelled,
        };

        self.matches = found;
        self.last_telemetry = telemetry.clone();
        Ok(telemetry)
    }

    pub fn new_scan_in_regions<R: MemoryReader>(
        &mut self,
        reader: &R,
        regions: &[MemoryRegion],
        value_type: ValueType,
        target: &ScanValue,
        progress: Option<&ScanProgressTracker>,
    ) -> Result<ScanTelemetry> {
        let needle = target.to_bytes();
        let pattern_len = needle.len();
        if pattern_len == 0 {
            return Err(CoreError::InvalidScanOperation(
                "Il pattern di ricerca non può essere vuoto".into(),
            ));
        }

        self.value_type = value_type;
        self.pattern_len = pattern_len;
        self.previous_matches.clear();

        let step = value_type.alignment().max(1);
        let chunk_size = reader.chunk_size().max(64 * 1024);
        let (work_chunks, total_bytes) = build_work_chunks(regions, chunk_size, pattern_len);

        if let Some(tracker) = progress {
            tracker.reset(total_bytes);
        }

        let started = Instant::now();
        let global_found = AtomicUsize::new(0);
        let truncated_flag = AtomicBool::new(false);

        let mut found: Vec<ScanMatch> = run_in_rayon_pool(self.num_threads, || {
            work_chunks
                .par_iter()
                .flat_map_iter(|chunk| {
                    if progress.is_some_and(ScanProgressTracker::is_cancelled) {
                        return Vec::new();
                    }
                    if global_found.load(AtomicOrdering::Relaxed) >= MAX_SCAN_MATCHES {
                        truncated_flag.store(true, AtomicOrdering::Relaxed);
                        if let Some(tracker) = progress {
                            tracker.add_scanned(chunk.scan_len);
                        }
                        return Vec::new();
                    }

                    let mut local_matches = Vec::new();
                    let mut buf = vec![0u8; chunk.read_len];

                    if let Ok(n) = reader.read_bytes(chunk.base_address, &mut buf) {
                        if n >= pattern_len {
                            let limit = (n - pattern_len).min(chunk.scan_len.saturating_sub(1));
                            let mut idx = 0usize;
                            while idx <= limit {
                                let window = &buf[idx..idx + pattern_len];
                                if slice_matches_target(window, target, &needle) {
                                    let prev_total =
                                        global_found.fetch_add(1, AtomicOrdering::Relaxed);
                                    if prev_total >= MAX_SCAN_MATCHES {
                                        truncated_flag.store(true, AtomicOrdering::Relaxed);
                                        break;
                                    }
                                    let matched_val = ScanValue::from_bytes(value_type, window)
                                        .unwrap_or_else(|| target.clone());
                                    local_matches.push(ScanMatch {
                                        address: chunk.base_address + idx,
                                        current: matched_val,
                                        previous: None,
                                    });
                                }
                                idx += step;
                            }
                        }
                    }

                    if let Some(tracker) = progress {
                        tracker.add_scanned(chunk.scan_len);
                    }

                    local_matches
                })
                .collect()
        });

        found.sort_unstable_by_key(|m| (m.address, m.current.byte_len()));

        let cancelled = progress.is_some_and(ScanProgressTracker::is_cancelled);
        let bytes_scanned = progress
            .map(|p| p.snapshot().0.min(total_bytes))
            .unwrap_or(total_bytes);
        let elapsed_ms = started.elapsed().as_secs_f64() * 1000.0;
        let telemetry = ScanTelemetry {
            bytes_scanned,
            total_bytes,
            elapsed_ms,
            match_count: found.len(),
            truncated: truncated_flag.load(AtomicOrdering::Relaxed),
            cancelled,
        };

        self.matches = found;
        self.last_telemetry = telemetry.clone();
        Ok(telemetry)
    }

    pub fn next_scan<R: MemoryReader>(
        &mut self,
        reader: &R,
        scan_type: ScanType,
        target: Option<&ScanValue>,
        progress: Option<&ScanProgressTracker>,
    ) -> Result<ScanTelemetry> {
        self.next_scan_with_secondary(reader, scan_type, target, None, progress)
    }

    pub fn next_scan_with_secondary<R: MemoryReader>(
        &mut self,
        reader: &R,
        scan_type: ScanType,
        target: Option<&ScanValue>,
        secondary: Option<&ScanValue>,
        progress: Option<&ScanProgressTracker>,
    ) -> Result<ScanTelemetry> {
        if scan_type.requires_target_value() && target.is_none() {
            return Err(CoreError::InvalidScanOperation(
                "Questa modalità di scansione richiede un valore di confronto".into(),
            ));
        }

        let default_len = self
            .pattern_len
            .max(self.value_type.fixed_size().unwrap_or(4));
        let total_bytes = self.matches.len() * default_len;

        if let Some(tracker) = progress {
            tracker.reset(total_bytes);
        }

        let started = Instant::now();
        let max_span_bytes = reader.chunk_size().clamp(4096, 64 * 1024);
        const MAX_GAP_BYTES: usize = 4096;

        let filtered: Vec<ScanMatch> = run_in_rayon_pool(self.num_threads, || {
            self.matches
                .par_chunks(512)
                .flat_map_iter(|batch| {
                    if progress.is_some_and(ScanProgressTracker::is_cancelled) {
                        return Vec::new();
                    }

                    let mut kept = Vec::new();
                    let mut span_buf = Vec::new();
                    let mut single_buf = vec![0u8; 64];

                    let mut i = 0usize;
                    while i < batch.len() {
                        // Raggruppa indirizzi vicini in un'unica lettura process_vm_readv (riduce le syscall di 50x-500x)
                        let span_start = batch[i].address;
                        let mut span_end = span_start + batch[i].current.byte_len().max(1);
                        let mut j = i + 1;

                        while j < batch.len() {
                            let next_addr = batch[j].address;
                            let next_end = next_addr + batch[j].current.byte_len().max(1);
                            if next_addr >= span_start
                                && next_addr.saturating_sub(span_end) <= MAX_GAP_BYTES
                                && next_end.saturating_sub(span_start) <= max_span_bytes
                            {
                                span_end = span_end.max(next_end);
                                j += 1;
                            } else {
                                break;
                            }
                        }

                        let span_len = span_end.saturating_sub(span_start);
                        let read_ok = if j - i > 1 && span_len > 0 {
                            if span_buf.len() < span_len {
                                span_buf.resize(span_len, 0);
                            }
                            reader
                                .read_bytes(span_start, &mut span_buf[..span_len])
                                .ok()
                                .unwrap_or(0)
                        } else {
                            0
                        };

                        for old_match in &batch[i..j] {
                            let match_vt = old_match.current.value_type();
                            let item_len = old_match.current.byte_len().max(1);
                            let rel_off = old_match.address.saturating_sub(span_start);

                            let new_val_opt = if rel_off + item_len <= read_ok {
                                ScanValue::from_bytes(
                                    match_vt,
                                    &span_buf[rel_off..rel_off + item_len],
                                )
                            } else {
                                if single_buf.len() < item_len {
                                    single_buf.resize(item_len, 0);
                                }
                                let slice = &mut single_buf[..item_len];
                                if reader.read_exact(old_match.address, slice).is_ok() {
                                    ScanValue::from_bytes(match_vt, slice)
                                } else {
                                    None
                                }
                            };

                            if let Some(new_val) = new_val_opt {
                                if evaluate_condition(
                                    &new_val,
                                    Some(&old_match.current),
                                    scan_type,
                                    target,
                                    secondary,
                                ) {
                                    kept.push(ScanMatch {
                                        address: old_match.address,
                                        current: new_val,
                                        previous: Some(old_match.current.clone()),
                                    });
                                }
                            }
                        }

                        i = j;
                    }

                    if let Some(tracker) = progress {
                        tracker.add_scanned(batch.len() * default_len);
                    }

                    kept
                })
                .collect()
        });

        let cancelled = progress.is_some_and(ScanProgressTracker::is_cancelled);
        let elapsed_ms = started.elapsed().as_secs_f64() * 1000.0;
        let bytes_scanned = progress
            .map(|p| p.snapshot().0.min(total_bytes))
            .unwrap_or(total_bytes);
        let telemetry = ScanTelemetry {
            bytes_scanned,
            total_bytes,
            elapsed_ms,
            match_count: filtered.len(),
            truncated: false,
            cancelled,
        };

        if !cancelled {
            self.previous_matches = std::mem::replace(&mut self.matches, filtered);
        }
        self.last_telemetry = telemetry.clone();
        Ok(telemetry)
    }

    /// Aggiorna dal vivo i primi `limit` risultati (usato dalla tabella risultati della GUI).
    pub fn refresh_visible_matches<R: MemoryReader>(
        &mut self,
        reader: &R,
        limit: usize,
    ) -> Result<()> {
        let mut buf = vec![0u8; 64];
        for m in self.matches.iter_mut().take(limit) {
            let match_vt = m.current.value_type();
            let item_len = m.current.byte_len().max(1);
            if buf.len() < item_len {
                buf.resize(item_len, 0);
            }
            let slice = &mut buf[..item_len];
            if reader.read_exact(m.address, slice).is_ok() {
                if let Some(new_val) = ScanValue::from_bytes(match_vt, slice) {
                    if new_val != m.current {
                        m.previous = Some(m.current.clone());
                        m.current = new_val;
                    }
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::memory::{ProcessVmIo, RegionCategory, RegionPerms};

    #[repr(align(8))]
    struct AlignedBuffer([u8; 64 * 1024]);

    fn region_for_slice(slice: &[u8]) -> MemoryRegion {
        let start = slice.as_ptr() as usize;
        MemoryRegion {
            start,
            end: start + slice.len(),
            perms: RegionPerms {
                read: true,
                write: true,
                execute: false,
                private: true,
            },
            offset: 0,
            dev: "00:00".into(),
            inode: 0,
            pathname: Some("[heap]".into()),
            category: RegionCategory::Heap,
        }
    }

    #[test]
    fn parallel_new_scan_and_next_scan_track_value_changes_in_memory() {
        let mut buf = Box::new(AlignedBuffer([0u8; 64 * 1024]));
        let offsets = [128usize, 4096usize, 32768usize];
        for &off in &offsets {
            buf.0[off..off + 4].copy_from_slice(&2675u32.to_ne_bytes());
        }

        let region = region_for_slice(&buf.0);
        let io = ProcessVmIo::with_chunk_size(std::process::id(), 16 * 1024);
        let mut session = ScannerSession::new();
        let tracker = ScanProgressTracker::new();

        let telem = session
            .new_scan_in_regions(
                &io,
                std::slice::from_ref(&region),
                ValueType::U32,
                &ScanValue::U32(2675),
                Some(&tracker),
            )
            .expect("new_scan should succeed");

        assert_eq!(telem.match_count, 3);
        assert_eq!(session.matches().len(), 3);
        assert!(telem.summary_text().contains("100%"));

        buf.0[offsets[1]..offsets[1] + 4].copy_from_slice(&3300u32.to_ne_bytes());
        buf.0[offsets[2]..offsets[2] + 4].copy_from_slice(&2270u32.to_ne_bytes());

        let next_telem = session
            .next_scan(&io, ScanType::Increased, None, None)
            .expect("next_scan Increased should succeed");

        assert_eq!(next_telem.match_count, 1);
        let m = &session.matches()[0];
        assert_eq!(m.address, region.start + offsets[1]);
        assert_eq!(m.current, ScanValue::U32(3300));
        assert_eq!(m.previous, Some(ScanValue::U32(2675)));
        assert_eq!(m.trend(), ValueTrend::Increased);

        assert!(session.undo_scan());
        assert_eq!(session.matches().len(), 3);
    }

    #[test]
    fn parallel_scan_finds_utf8_strings_and_byte_arrays() {
        let mut buf = vec![0u8; 32 * 1024];
        let secret = b"OXIDESCAN_TEST_TOKEN";
        buf[777..777 + secret.len()].copy_from_slice(secret);

        let aob = [0xDE, 0xAD, 0xC0, 0xDE, 0x99];
        buf[19000..19000 + aob.len()].copy_from_slice(&aob);

        let region = region_for_slice(&buf);
        let io = ProcessVmIo::new(std::process::id());
        let mut session = ScannerSession::new();

        session
            .new_scan_in_regions(
                &io,
                std::slice::from_ref(&region),
                ValueType::Utf8String,
                &ScanValue::Utf8String("OXIDESCAN_TEST_TOKEN".into()),
                None,
            )
            .unwrap();
        assert_eq!(session.matches().len(), 1);
        assert_eq!(session.matches()[0].address, region.start + 777);

        session
            .new_scan_in_regions(
                &io,
                std::slice::from_ref(&region),
                ValueType::ByteArray,
                &ScanValue::ByteArray(aob.to_vec()),
                None,
            )
            .unwrap();
        assert_eq!(session.matches().len(), 1);
        assert_eq!(session.matches()[0].address, region.start + 19000);
    }

    #[test]
    fn parallel_scan_with_value_type_all_finds_u32_and_float_simultaneously() {
        let mut buf = Box::new(AlignedBuffer([0u8; 64 * 1024]));
        buf.0[256..260].copy_from_slice(&777u32.to_ne_bytes());
        buf.0[1024..1028].copy_from_slice(&777.0f32.to_ne_bytes());

        let region = region_for_slice(&buf.0);
        let io = ProcessVmIo::new(std::process::id());
        let mut session = ScannerSession::new();

        let candidates = ScanValue::parse_all_candidates("777", false).unwrap();
        let telem = session
            .new_scan_all_in_regions(&io, std::slice::from_ref(&region), &candidates, None)
            .expect("new_scan_all_in_regions should succeed");

        assert!(telem.match_count >= 2);
        assert!(session
            .matches()
            .iter()
            .any(|m| m.address == region.start + 256 && m.current == ScanValue::U32(777)));
        assert!(session
            .matches()
            .iter()
            .any(|m| m.address == region.start + 1024 && m.current == ScanValue::F32(777.0)));
    }

    #[test]
    fn custom_thread_count_and_coalesced_next_scan_work_accurately() {
        let mut buf = Box::new(AlignedBuffer([0u8; 64 * 1024]));
        // Indirizzi vicini nello stesso blocco (verranno letti in un singolo span coalescente!)
        for idx in 0..10 {
            let off = 64 + idx * 16;
            buf.0[off..off + 4].copy_from_slice(&500u32.to_ne_bytes());
        }

        let region = region_for_slice(&buf.0);
        let io = ProcessVmIo::new(std::process::id());
        let mut session = ScannerSession::new();
        session.set_num_threads(Some(2));
        assert_eq!(session.num_threads(), Some(2));

        session
            .new_scan_in_regions(
                &io,
                std::slice::from_ref(&region),
                ValueType::U32,
                &ScanValue::U32(500),
                None,
            )
            .unwrap();
        assert_eq!(session.matches().len(), 10);

        // Aumenta di esattamente 25 solo l'elemento #4
        let target_off = 64 + 4 * 16;
        buf.0[target_off..target_off + 4].copy_from_slice(&525u32.to_ne_bytes());

        session
            .next_scan(&io, ScanType::IncreasedBy, Some(&ScanValue::U32(25)), None)
            .unwrap();
        assert_eq!(session.matches().len(), 1);
        assert_eq!(session.matches()[0].address, region.start + target_off);
        assert_eq!(session.matches()[0].current, ScanValue::U32(525));
    }

    #[test]
    fn value_between_and_cancellation_behave_correctly() {
        let mut buf = Box::new(AlignedBuffer([0u8; 64 * 1024]));
        buf.0[100..104].copy_from_slice(&150u32.to_ne_bytes());
        buf.0[200..204].copy_from_slice(&175.5f32.to_ne_bytes());
        buf.0[300..304].copy_from_slice(&999u32.to_ne_bytes());

        let region = region_for_slice(&buf.0);
        let io = ProcessVmIo::new(std::process::id());
        let mut session = ScannerSession::new();

        session
            .new_scan_with_condition_in_regions(
                &io,
                std::slice::from_ref(&region),
                ValueType::All,
                ScanType::ValueBetween,
                Some(&ScanValue::F64(140.0)),
                Some(&ScanValue::F64(180.0)),
                None,
            )
            .unwrap();

        assert!(session
            .matches()
            .iter()
            .any(|m| m.address == region.start + 100 && m.current == ScanValue::U32(150)));
        assert!(session
            .matches()
            .iter()
            .any(|m| m.address == region.start + 200 && m.current == ScanValue::F32(175.5)));
        assert!(!session
            .matches()
            .iter()
            .any(|m| m.address == region.start + 300));

        // Verifica cancellazione immediata tramite ScanProgressTracker
        let tracker = ScanProgressTracker::new();
        tracker.cancel();
        let telem = session
            .next_scan(&io, ScanType::Changed, None, Some(&tracker))
            .unwrap();
        assert!(telem.cancelled);
    }
}
