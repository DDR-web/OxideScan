use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use crossbeam_channel::{bounded, Receiver};
use eframe::egui::{self, Key, Modifiers, RichText, Rounding, Stroke, TextureHandle, Vec2};
use egui_extras::{Column, TableBuilder};
use oxidescan_core::{
    check_ptrace_scope, encode_scaled_money_bytes, format_bytes_volume, list_processes,
    parse_currency_input, parse_currency_number, parse_narrow_range, pause_process, resume_process,
    DesktopIconIndex, FreezerHandle, FrozenTarget, MemoryReader, MemoryRegion, MemoryWriter,
    MoneyBehavior, MoneyCandidate, MoneyDiscoveryConfig, MoneyScanMode, MoneyTrackerSession,
    ProcessVmIo, PtraceScopeStatus, Result as CoreResult, ScanMatch, ScanProgressTracker,
    ScanTelemetry, ScanType, ScanValue, ScannerSession, ValueType,
};

use crate::components::{
    cheat_list::{show_cheat_list, CheatEntry, CheatSelectionState},
    money_scan::show_money_scan_panel,
    process_picker::{
        show_header_and_process_picker, show_process_picker_modal, ProcessListEntry,
        ProcessPickerTab,
    },
    results_table::{show_results_table, ResultsSelectionState},
    scan_controls::show_scan_controls,
    sidebar::{show_sidebar, SidebarTab},
    telemetry_plots::{show_telemetry_plots, PlotExpandMode, TelemetryChannel},
};
use crate::config::{AppConfig, MIN_WINDOW_HEIGHT, MIN_WINDOW_WIDTH};
use crate::i18n::Language;
use crate::icon_cache::ProcessIconCache;
use crate::theme;

struct ActiveScanJob {
    progress: Arc<ScanProgressTracker>,
    result_rx: Receiver<(ScannerSession, CoreResult<ScanTelemetry>)>,
    is_first_scan: bool,
    started: Instant,
    last_sample_at: Instant,
    last_bytes: usize,
    pushed_live_samples: bool,
}

struct ActiveMoneyJob {
    progress: Arc<ScanProgressTracker>,
    result_rx: Receiver<(MoneyTrackerSession, CoreResult<ScanTelemetry>)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ParsedHotkey {
    ctrl: bool,
    alt: bool,
    shift: bool,
    key: Key,
}

fn parse_hotkey(spec: &str) -> Option<ParsedHotkey> {
    let mut ctrl = false;
    let mut alt = false;
    let mut shift = false;
    let mut main_key: Option<Key> = None;

    for raw_tok in spec.split('+') {
        let tok = raw_tok.trim().to_ascii_uppercase();
        if tok.is_empty() {
            continue;
        }
        match tok.as_str() {
            "CTRL" | "CONTROL" => ctrl = true,
            "ALT" => alt = true,
            "SHIFT" => shift = true,
            _ => {
                main_key = parse_key_token(&tok);
                main_key?;
            }
        }
    }

    Some(ParsedHotkey {
        ctrl,
        alt,
        shift,
        key: main_key?,
    })
}

fn parse_key_token(tok: &str) -> Option<Key> {
    match tok {
        "A" => Some(Key::A),
        "B" => Some(Key::B),
        "C" => Some(Key::C),
        "D" => Some(Key::D),
        "E" => Some(Key::E),
        "F" => Some(Key::F),
        "G" => Some(Key::G),
        "H" => Some(Key::H),
        "I" => Some(Key::I),
        "J" => Some(Key::J),
        "K" => Some(Key::K),
        "L" => Some(Key::L),
        "M" => Some(Key::M),
        "N" => Some(Key::N),
        "O" => Some(Key::O),
        "P" => Some(Key::P),
        "Q" => Some(Key::Q),
        "R" => Some(Key::R),
        "S" => Some(Key::S),
        "T" => Some(Key::T),
        "U" => Some(Key::U),
        "V" => Some(Key::V),
        "W" => Some(Key::W),
        "X" => Some(Key::X),
        "Y" => Some(Key::Y),
        "Z" => Some(Key::Z),
        "0" => Some(Key::Num0),
        "1" => Some(Key::Num1),
        "2" => Some(Key::Num2),
        "3" => Some(Key::Num3),
        "4" => Some(Key::Num4),
        "5" => Some(Key::Num5),
        "6" => Some(Key::Num6),
        "7" => Some(Key::Num7),
        "8" => Some(Key::Num8),
        "9" => Some(Key::Num9),
        "F1" => Some(Key::F1),
        "F2" => Some(Key::F2),
        "F3" => Some(Key::F3),
        "F4" => Some(Key::F4),
        "F5" => Some(Key::F5),
        "F6" => Some(Key::F6),
        "F7" => Some(Key::F7),
        "F8" => Some(Key::F8),
        "F9" => Some(Key::F9),
        "F10" => Some(Key::F10),
        "F11" => Some(Key::F11),
        "F12" => Some(Key::F12),
        _ => None,
    }
}

fn modifiers_match(mods: Modifiers, hk: ParsedHotkey) -> bool {
    mods.ctrl == hk.ctrl && mods.alt == hk.alt && mods.shift == hk.shift
}

pub struct OxideScanApp {
    lang: Language,
    logo_texture: Option<TextureHandle>,
    is_maximized: bool,

    // Geometria finestra persistente + stato resize fluido anti-stretching
    window_width: f32,
    window_height: f32,
    window_x: Option<f32>,
    window_y: Option<f32>,
    last_viewport_size: Vec2,
    resizing_until: Option<Instant>,
    window_config_dirty_since: Option<Instant>,

    active_tab: SidebarTab,
    icon_index: DesktopIconIndex,
    icon_cache: ProcessIconCache,
    process_entries: Vec<ProcessListEntry>,
    show_process_picker: bool,
    picker_just_opened: bool,
    picker_tab: ProcessPickerTab,
    picker_highlighted_pid: Option<u32>,
    process_filter: String,
    selected_pid: Option<u32>,
    selected_process_label: String,
    ptrace_status: PtraceScopeStatus,

    value_type: ValueType,
    scan_type: ScanType,
    hex_input: bool,
    query_input: String,
    secondary_input: String,
    has_active_scan: bool,

    scanner: ScannerSession,
    active_scan: Option<ActiveScanJob>,
    display_matches: Vec<ScanMatch>,
    results_selection: ResultsSelectionState,
    progress_ratio: f32,
    anim_progress_ratio: f32,
    scan_shimmer_started: Option<Instant>,
    telemetry_text: String,
    status_banner: Option<(String, bool)>,

    bandwidth_plot: TelemetryChannel,
    value_plot: TelemetryChannel,
    cheat_entries: Vec<CheatEntry>,
    cheat_selection: CheatSelectionState,
    editing_cheat_id: Option<u64>,
    next_cheat_id: u64,
    freezer: FreezerHandle,

    // Stato Money Scan (Scanner Cinetico Valute Veloci) + Pausa sicura SIGSTOP/SIGCONT
    money_session: MoneyTrackerSession,
    active_money_job: Option<ActiveMoneyJob>,
    money_mode: MoneyScanMode,
    money_behavior: MoneyBehavior,
    money_value_input: String,
    money_include_cents: bool,
    money_progress_ratio: f32,
    money_anim_progress_ratio: f32,
    money_shimmer_started: Option<Instant>,
    money_telemetry_text: String,
    money_status_banner: Option<(String, bool)>,
    money_quick_set_inputs: HashMap<(usize, ValueType), String>,
    money_table_filter: String,
    money_lock_order: bool,
    money_table_interacted: bool,
    last_money_live_tick: Instant,
    last_money_resort: Instant,
    paused_pid: Option<u32>,

    // Stato di espansione / ridimensionamento dinamico + animazione fluida delle sezioni Home
    left_col_ratio: f32,
    anim_left_col_ratio: f32,
    user_left_col_ratio: f32,
    footer_ratio: f32,
    anim_footer_ratio: f32,
    user_footer_ratio: f32,
    plot_split_ratio: f32,
    results_expanded: bool,
    cheat_expanded: bool,
    plot_expand_mode: PlotExpandMode,
    config_dirty: bool,

    // Finestra modale Mappa Memoria (/proc/pid/maps)
    show_maps_window: bool,
    regions: Vec<MemoryRegion>,
    maps_only_scannable: bool,

    // Impostazioni
    chunk_size_kb: usize,
    freeze_interval_ms: u64,
    rayon_threads: usize,
    detected_cpu_threads: usize,
    copied_cmd_feedback: Option<Instant>,

    // Dialog aggiunta manuale indirizzo
    show_add_dialog: bool,
    manual_desc: String,
    manual_addr_hex: String,
    manual_type: ValueType,
    manual_value: String,
    manual_hotkey: String,
    manual_error: Option<String>,

    // Telemetria temporale
    start_instant: Instant,
    last_frame_at: Instant,
    last_live_tick: Instant,
    last_picker_refresh: Instant,
    last_ptrace_check: Instant,
    scan_step_counter: u64,
}

impl OxideScanApp {
    pub fn new(cc: &eframe::CreationContext<'_>, logo_png_bytes: &[u8], cfg: AppConfig) -> Self {
        theme::apply_oxide_theme(&cc.egui_ctx);
        let logo_texture = theme::load_logo_texture(&cc.egui_ctx, logo_png_bytes);

        let mut icon_index = DesktopIconIndex::build();
        let process_entries = build_process_entries(&mut icon_index);
        let ptrace_status = check_ptrace_scope();
        let freezer = FreezerHandle::spawn(None, cfg.freeze_interval_ms);
        let detected_threads = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(4);
        let active_threads = cfg
            .rayon_threads
            .map(|n| n.clamp(1, detected_threads.max(1)))
            .unwrap_or(detected_threads);

        let mut scanner = ScannerSession::new();
        scanner.set_num_threads(Some(active_threads));
        let now = Instant::now();

        Self {
            lang: cfg.language,
            logo_texture,
            is_maximized: cfg.window_maximized,

            window_width: cfg.window_width,
            window_height: cfg.window_height,
            window_x: cfg.window_x,
            window_y: cfg.window_y,
            last_viewport_size: Vec2::new(cfg.window_width, cfg.window_height),
            resizing_until: None,
            window_config_dirty_since: None,

            active_tab: SidebarTab::Home,
            icon_index,
            icon_cache: ProcessIconCache::default(),
            process_entries,
            show_process_picker: false,
            picker_just_opened: false,
            picker_tab: ProcessPickerTab::AppsAndGames,
            picker_highlighted_pid: None,
            process_filter: String::new(),
            selected_pid: None,
            selected_process_label: String::new(),
            ptrace_status,

            value_type: ValueType::U32,
            scan_type: ScanType::ExactValue,
            hex_input: false,
            query_input: String::new(),
            secondary_input: String::new(),
            has_active_scan: false,

            scanner,
            active_scan: None,
            display_matches: Vec::new(),
            results_selection: ResultsSelectionState::default(),
            progress_ratio: 0.0,
            anim_progress_ratio: 0.0,
            scan_shimmer_started: None,
            telemetry_text: String::new(),
            status_banner: None,

            bandwidth_plot: TelemetryChannel::default(),
            value_plot: TelemetryChannel::default(),
            cheat_entries: Vec::new(),
            cheat_selection: CheatSelectionState::default(),
            editing_cheat_id: None,
            next_cheat_id: 1,
            freezer,

            money_session: MoneyTrackerSession::new(),
            active_money_job: None,
            money_mode: MoneyScanMode::ApproxValue,
            money_behavior: MoneyBehavior::IncreasingFast,
            money_value_input: String::new(),
            money_include_cents: false,
            money_progress_ratio: 0.0,
            money_anim_progress_ratio: 0.0,
            money_shimmer_started: None,
            money_telemetry_text: String::new(),
            money_status_banner: None,
            money_quick_set_inputs: HashMap::new(),
            money_table_filter: String::new(),
            money_lock_order: false,
            money_table_interacted: false,
            last_money_live_tick: now,
            last_money_resort: now,
            paused_pid: None,

            left_col_ratio: cfg.left_col_ratio,
            anim_left_col_ratio: cfg.left_col_ratio,
            user_left_col_ratio: cfg.left_col_ratio,
            footer_ratio: cfg.footer_ratio,
            anim_footer_ratio: cfg.footer_ratio,
            user_footer_ratio: cfg.footer_ratio,
            plot_split_ratio: cfg.plot_split_ratio,
            results_expanded: false,
            cheat_expanded: false,
            plot_expand_mode: PlotExpandMode::Balanced,
            config_dirty: false,

            show_maps_window: false,
            regions: Vec::new(),
            maps_only_scannable: true,

            chunk_size_kb: cfg.chunk_size_kb,
            freeze_interval_ms: cfg.freeze_interval_ms,
            rayon_threads: active_threads,
            detected_cpu_threads: detected_threads,
            copied_cmd_feedback: None,

            show_add_dialog: false,
            manual_desc: "Address".to_string(),
            manual_addr_hex: "0x".to_string(),
            manual_type: ValueType::U32,
            manual_value: "0".to_string(),
            manual_hotkey: "Ctrl+F1".to_string(),
            manual_error: None,

            start_instant: now,
            last_frame_at: now,
            last_live_tick: now,
            last_picker_refresh: now,
            last_ptrace_check: now,
            scan_step_counter: 0,
        }
    }

    fn persist_config(&mut self) {
        let cfg = AppConfig {
            language: self.lang,
            left_col_ratio: self.user_left_col_ratio,
            footer_ratio: self.user_footer_ratio,
            plot_split_ratio: self.plot_split_ratio,
            chunk_size_kb: self.chunk_size_kb,
            freeze_interval_ms: self.freeze_interval_ms,
            rayon_threads: if self.rayon_threads == self.detected_cpu_threads {
                None
            } else {
                Some(self.rayon_threads)
            },
            window_width: self.window_width,
            window_height: self.window_height,
            window_x: self.window_x,
            window_y: self.window_y,
            window_maximized: self.is_maximized,
        };
        cfg.save();
        self.config_dirty = false;
        self.window_config_dirty_since = None;
    }

    fn ensure_target_resumed(&mut self) {
        if let Some(pid) = self.paused_pid.take() {
            let _ = resume_process(pid);
        }
    }

    fn toggle_pause_target(&mut self) {
        let Some(pid) = self.selected_pid else {
            self.money_status_banner =
                Some((self.lang.no_process_selected_err().to_string(), true));
            return;
        };

        if self.paused_pid == Some(pid) {
            match resume_process(pid) {
                Ok(()) => {
                    self.paused_pid = None;
                    self.money_status_banner = None;
                }
                Err(err) => {
                    self.paused_pid = None;
                    self.money_status_banner = Some((err.to_string(), true));
                }
            }
        } else {
            self.ensure_target_resumed();
            match pause_process(pid) {
                Ok(()) => {
                    self.paused_pid = Some(pid);
                    self.money_status_banner = None;
                }
                Err(err) => {
                    self.money_status_banner = Some((err.to_string(), true));
                }
            }
        }
    }

    fn start_money_scan(&mut self) {
        if self.active_money_job.is_some() {
            return;
        }
        let Some(io) = self.current_io() else {
            self.money_status_banner =
                Some((self.lang.no_process_selected_err().to_string(), true));
            return;
        };

        let (range, approx_center) = match self.money_mode {
            MoneyScanMode::ApproxValue => {
                match parse_currency_input(&self.money_value_input, self.money_behavior) {
                    Ok(parsed) => (Some((parsed.min, parsed.max)), Some(parsed.center)),
                    Err(_) => {
                        self.money_status_banner =
                            Some((self.lang.money_invalid_input_err().to_string(), true));
                        return;
                    }
                }
            }
            MoneyScanMode::AutoDetectNoNumber => (None, None),
        };

        let cfg = MoneyDiscoveryConfig {
            mode: self.money_mode,
            behavior: self.money_behavior,
            range,
            approx_center,
            include_cents: self.money_include_cents,
            chunk_size: self.chunk_size_kb * 1024,
            batch_window_ms: 220,
            approx_kinetic_window_ms: 1600,
            num_threads: Some(self.rayon_threads),
        };

        let mut session = std::mem::take(&mut self.money_session);
        let progress = Arc::new(ScanProgressTracker::new());
        let progress_worker = Arc::clone(&progress);
        let (tx, rx) = bounded(1);

        std::thread::spawn(move || {
            let res = session.discover_with_progress(&io, &cfg, &progress_worker);
            let _ = tx.send((session, res));
        });

        self.active_money_job = Some(ActiveMoneyJob {
            progress,
            result_rx: rx,
        });
        self.money_progress_ratio = 0.02;
        self.money_anim_progress_ratio = 0.02;
        self.money_shimmer_started = None;
        self.money_telemetry_text = self.lang.scanning_status().to_string();
        self.money_status_banner = None;
        self.money_quick_set_inputs.clear();
        self.money_table_filter.clear();
    }

    fn reset_money_scan(&mut self) {
        if let Some(job) = self.active_money_job.take() {
            job.progress.cancel();
        }
        self.money_session.clear();
        self.money_progress_ratio = 0.0;
        self.money_anim_progress_ratio = 0.0;
        self.money_shimmer_started = None;
        self.money_telemetry_text.clear();
        self.money_status_banner = None;
        self.money_quick_set_inputs.clear();
        self.money_table_filter.clear();
    }

    fn poll_active_money_job(&mut self) {
        let mut completed = None;
        if let Some(job) = self.active_money_job.as_ref() {
            let (scanned, total) = job.progress.snapshot();
            if total > 0 {
                self.money_progress_ratio =
                    (scanned as f64 / total as f64).clamp(0.02, 0.99) as f32;
                let pct = (self.money_progress_ratio * 100.0).round() as u32;
                self.money_telemetry_text = format!(
                    "{} {}% ({} / {})",
                    self.lang.scanning_status(),
                    pct,
                    format_bytes_volume(scanned),
                    format_bytes_volume(total)
                );
            }
            if let Ok(done) = job.result_rx.try_recv() {
                completed = Some(done);
            }
        }

        if let Some((session, res)) = completed {
            self.active_money_job = None;
            self.money_session = session;
            self.last_money_live_tick = Instant::now();
            self.last_money_resort = Instant::now();
            self.money_lock_order = false;
            match res {
                Ok(telem) => {
                    self.money_progress_ratio = if telem.cancelled {
                        telem.progress_ratio()
                    } else {
                        1.0
                    };
                    if !telem.cancelled {
                        self.money_shimmer_started = Some(Instant::now());
                    }
                    self.money_telemetry_text = telem.summary_text();
                    if telem.cancelled {
                        self.money_status_banner =
                            Some((self.lang.scan_cancelled_info().to_string(), false));
                    } else if self.money_session.fell_back_to_static() {
                        self.money_status_banner =
                            Some((self.lang.money_no_moving_warning().to_string(), true));
                    } else {
                        self.money_status_banner = None;
                    }
                }
                Err(err) => {
                    self.money_progress_ratio = 0.0;
                    self.money_telemetry_text.clear();
                    self.money_status_banner = Some((err.to_string(), true));
                }
            }
        }
    }

    fn tick_money_live_tracker(&mut self) {
        if self.active_money_job.is_some()
            || self.money_session.candidates().is_empty()
            || self.paused_pid.is_some()
        {
            return;
        }
        // Campionamento adattivo: rapido con pochi candidati, più disteso se il pool iniziale è molto ampio
        let n_cands = self.money_session.candidates().len();
        let interval_ms = if n_cands > 40_000 {
            650
        } else if n_cands > 10_000 {
            400
        } else if self.money_session.total_ticks() < 12 {
            200
        } else {
            280
        };
        if self.last_money_live_tick.elapsed() < Duration::from_millis(interval_ms) {
            return;
        }
        self.last_money_live_tick = Instant::now();

        if let Some(io) = self.current_io() {
            // Riordina al massimo ogni 2.5s e MAI mentre il cursore è sulla tabella o l'ordine è bloccato!
            let allow_resort = !self.money_lock_order
                && !self.money_table_interacted
                && self.last_money_resort.elapsed() >= Duration::from_millis(2500);
            let _ = self.money_session.sample_live_tick(&io, allow_resort);
            if allow_resort {
                self.last_money_resort = Instant::now();
            }
        }
    }

    fn add_money_candidate_to_cheat_list(&mut self, cand: &MoneyCandidate) {
        if self
            .cheat_entries
            .iter()
            .any(|e| e.address == cand.address && e.value_type == cand.value_type)
        {
            self.money_status_banner =
                Some((self.lang.already_in_cheat_list_info().to_string(), false));
            return;
        }

        let raw_val = cand.current_value * cand.scale;
        let value_text = match cand.value_type {
            ValueType::U32 => format!("{}", raw_val.round() as u32),
            ValueType::U64 => format!("{}", raw_val.round() as u64),
            ValueType::F32 => format!("{:.2}", raw_val as f32),
            ValueType::F64 => format!("{:.2}", raw_val),
            _ => format!("{:.0}", raw_val.round()),
        };
        let desc = if (cand.scale - 100.0).abs() < 0.5 {
            format!("Money x100 (0x{:X})", cand.address)
        } else {
            format!("Money (0x{:X})", cand.address)
        };

        let id = self.next_cheat_id;
        self.next_cheat_id += 1;
        self.cheat_entries.push(CheatEntry {
            id,
            active: false,
            description: desc,
            address: cand.address,
            value_type: cand.value_type,
            value_text,
            value_dirty: false,
            hotkey: format!("Ctrl+F{}", ((id - 1) % 12) + 1),
            accent_cyan: true,
        });
        self.sync_freezer();
        self.money_status_banner = Some((self.lang.money_added_to_cheat_list(cand.address), false));
    }

    fn step_animations(&mut self) -> bool {
        let dt = self
            .last_frame_at
            .elapsed()
            .as_secs_f32()
            .clamp(0.001, 0.05);
        self.last_frame_at = Instant::now();

        let k_panel = 1.0 - (-13.5 * dt).exp();
        let k_prog = 1.0 - (-10.0 * dt).exp();

        let mut animating = false;

        let d_left = self.left_col_ratio - self.anim_left_col_ratio;
        if d_left.abs() > 0.0008 {
            self.anim_left_col_ratio += d_left * k_panel;
            animating = true;
        } else {
            self.anim_left_col_ratio = self.left_col_ratio;
        }

        let d_footer = self.footer_ratio - self.anim_footer_ratio;
        if d_footer.abs() > 0.0008 {
            self.anim_footer_ratio += d_footer * k_panel;
            animating = true;
        } else {
            self.anim_footer_ratio = self.footer_ratio;
        }

        let d_prog = self.progress_ratio - self.anim_progress_ratio;
        if d_prog.abs() > 0.002 {
            self.anim_progress_ratio += d_prog * k_prog;
            animating = true;
        } else {
            self.anim_progress_ratio = self.progress_ratio;
        }

        let d_mprog = self.money_progress_ratio - self.money_anim_progress_ratio;
        if d_mprog.abs() > 0.002 {
            self.money_anim_progress_ratio += d_mprog * k_prog;
            animating = true;
        } else {
            self.money_anim_progress_ratio = self.money_progress_ratio;
        }

        if let Some(started) = self.scan_shimmer_started {
            if started.elapsed() < Duration::from_millis(650) {
                animating = true;
            } else {
                self.scan_shimmer_started = None;
            }
        }
        if let Some(started) = self.money_shimmer_started {
            if started.elapsed() < Duration::from_millis(650) {
                animating = true;
            } else {
                self.money_shimmer_started = None;
            }
        }

        animating
    }

    fn current_io(&self) -> Option<ProcessVmIo> {
        let pid = self.selected_pid?;
        Some(ProcessVmIo::with_chunk_size(pid, self.chunk_size_kb * 1024))
    }

    fn sync_freezer(&self) {
        let targets: Vec<FrozenTarget> = self
            .cheat_entries
            .iter()
            .filter_map(|e| {
                let val = ScanValue::parse(e.value_type, &e.value_text).ok()?;
                Some(FrozenTarget {
                    id: e.id,
                    address: e.address,
                    value: val,
                    active: e.active,
                })
            })
            .collect();
        self.freezer.sync_targets(targets);
    }

    fn refresh_process_list(&mut self) {
        self.process_entries = build_process_entries(&mut self.icon_index);
        self.last_picker_refresh = Instant::now();
    }

    fn select_process(&mut self, pid: u32) {
        if let Some(job) = self.active_scan.take() {
            job.progress.cancel();
        }
        // Riprende sempre un eventuale processo precedente lasciato in pausa (SIGCONT)
        self.ensure_target_resumed();
        // Sicurezza critica: disattiva eventuali freeze attivi del processo precedente prima di cambiare PID
        if self.selected_pid != Some(pid) {
            for entry in &mut self.cheat_entries {
                entry.active = false;
            }
            self.sync_freezer();
            self.reset_money_scan();
        }
        self.selected_pid = Some(pid);
        self.freezer.set_pid(Some(pid));
        if let Some(p) = self.process_entries.iter().find(|p| p.info.pid == pid) {
            self.selected_process_label = p.header_label();
        } else {
            self.selected_process_label = format!("PID: {}", pid);
        }

        // Reset sessione di scansione quando si cambia processo
        self.reset_scan_session();

        if let Some(io) = self.current_io() {
            match io.regions() {
                Ok(regs) => {
                    self.regions = regs;
                    self.status_banner = None;
                }
                Err(err) => {
                    self.status_banner = Some((err.to_string(), true));
                }
            }
        }
    }

    fn reset_scan_session(&mut self) {
        if let Some(job) = self.active_scan.take() {
            job.progress.cancel();
        }
        self.scanner.clear();
        self.display_matches.clear();
        self.results_selection.clear();
        self.has_active_scan = false;
        self.progress_ratio = 0.0;
        self.anim_progress_ratio = 0.0;
        self.scan_shimmer_started = None;
        self.telemetry_text.clear();
        self.bandwidth_plot.clear();
        self.value_plot.clear();
        self.status_banner = None;
        let valid = ScanType::valid_types(self.value_type, false);
        if !valid.contains(&self.scan_type) {
            self.scan_type = valid[0];
        }
    }

    fn record_bandwidth_burst(&mut self, gbps: f64) {
        self.bandwidth_plot.enabled = true;
        let peak = gbps.max(0.05);
        let profile = [
            0.0,
            peak * 0.45,
            peak * 0.88,
            peak,
            peak * 0.92,
            peak * 0.60,
            0.0,
        ];
        for &val in &profile {
            self.scan_step_counter += 1;
            self.bandwidth_plot
                .push_sample(self.scan_step_counter as f64, val);
        }
    }

    fn start_first_scan(&mut self) {
        if self.active_scan.is_some() {
            return;
        }
        let io = match self.current_io() {
            Some(io) => io,
            None => {
                self.status_banner = Some((self.lang.no_process_selected_err().to_string(), true));
                return;
            }
        };

        let value_type = self.value_type;
        let scan_type = self.scan_type;
        let hex_input = self.hex_input;

        // Pre-validazione sincrona dell'input prima di avviare il thread in background
        let job_kind = if value_type == ValueType::All && scan_type == ScanType::ExactValue {
            match ScanValue::parse_all_candidates(&self.query_input, hex_input) {
                Ok(candidates) => FirstScanParams::AllExact(candidates),
                Err(err) => {
                    self.status_banner = Some((err.to_string(), true));
                    return;
                }
            }
        } else {
            let parse_vt = if value_type == ValueType::All {
                ValueType::F64
            } else {
                value_type
            };

            let target = if scan_type.requires_target_value() {
                match ScanValue::parse_with_radix(parse_vt, &self.query_input, hex_input) {
                    Ok(v) => Some(v),
                    Err(err) => {
                        self.status_banner = Some((err.to_string(), true));
                        return;
                    }
                }
            } else {
                None
            };

            let secondary = if scan_type.requires_secondary_value() {
                match ScanValue::parse_with_radix(parse_vt, &self.secondary_input, hex_input) {
                    Ok(v) => Some(v),
                    Err(err) => {
                        self.status_banner = Some((err.to_string(), true));
                        return;
                    }
                }
            } else {
                None
            };

            FirstScanParams::Condition {
                value_type,
                scan_type,
                target,
                secondary,
            }
        };

        self.scanner.set_num_threads(Some(self.rayon_threads));
        let mut scanner = std::mem::take(&mut self.scanner);
        let progress = Arc::new(ScanProgressTracker::new());
        let progress_worker = Arc::clone(&progress);
        let (tx, rx) = bounded(1);

        self.status_banner = None;
        self.progress_ratio = 0.05;
        self.anim_progress_ratio = 0.05;
        self.scan_shimmer_started = None;
        self.telemetry_text = self.lang.scanning_status().to_string();
        self.bandwidth_plot.enabled = true;

        std::thread::Builder::new()
            .name("oxidescan-first-scan".into())
            .spawn(move || {
                let res = match job_kind {
                    FirstScanParams::AllExact(candidates) => {
                        scanner.new_scan_all(&io, &candidates, Some(progress_worker.as_ref()))
                    }
                    FirstScanParams::Condition {
                        value_type,
                        scan_type,
                        target,
                        secondary,
                    } => scanner.new_scan_with_condition(
                        &io,
                        value_type,
                        scan_type,
                        target.as_ref(),
                        secondary.as_ref(),
                        Some(progress_worker.as_ref()),
                    ),
                };
                let _ = tx.send((scanner, res));
            })
            .expect("failed to spawn first-scan thread");

        let now = Instant::now();
        self.active_scan = Some(ActiveScanJob {
            progress,
            result_rx: rx,
            is_first_scan: true,
            started: now,
            last_sample_at: now,
            last_bytes: 0,
            pushed_live_samples: false,
        });
    }

    fn start_next_scan(&mut self) {
        if self.active_scan.is_some() {
            return;
        }
        if !self.has_active_scan {
            self.start_first_scan();
            return;
        }

        let io = match self.current_io() {
            Some(io) => io,
            None => {
                self.status_banner = Some((self.lang.no_process_selected_err().to_string(), true));
                return;
            }
        };

        let scan_type = self.scan_type;
        let target = if scan_type.requires_target_value() {
            match ScanValue::parse_next_scan_target(
                self.value_type,
                &self.query_input,
                self.hex_input,
            ) {
                Ok(v) => Some(v),
                Err(err) => {
                    self.status_banner = Some((err.to_string(), true));
                    return;
                }
            }
        } else {
            None
        };

        let secondary = if scan_type.requires_secondary_value() {
            match ScanValue::parse_next_scan_target(
                self.value_type,
                &self.secondary_input,
                self.hex_input,
            ) {
                Ok(v) => Some(v),
                Err(err) => {
                    self.status_banner = Some((err.to_string(), true));
                    return;
                }
            }
        } else {
            None
        };

        self.scanner.set_num_threads(Some(self.rayon_threads));
        let mut scanner = std::mem::take(&mut self.scanner);
        let progress = Arc::new(ScanProgressTracker::new());
        let progress_worker = Arc::clone(&progress);
        let (tx, rx) = bounded(1);

        self.status_banner = None;
        self.progress_ratio = 0.05;
        self.anim_progress_ratio = 0.05;
        self.scan_shimmer_started = None;
        self.telemetry_text = self.lang.scanning_status().to_string();
        self.bandwidth_plot.enabled = true;

        std::thread::Builder::new()
            .name("oxidescan-next-scan".into())
            .spawn(move || {
                let res = scanner.next_scan_with_secondary(
                    &io,
                    scan_type,
                    target.as_ref(),
                    secondary.as_ref(),
                    Some(progress_worker.as_ref()),
                );
                let _ = tx.send((scanner, res));
            })
            .expect("failed to spawn next-scan thread");

        let now = Instant::now();
        self.active_scan = Some(ActiveScanJob {
            progress,
            result_rx: rx,
            is_first_scan: false,
            started: now,
            last_sample_at: now,
            last_bytes: 0,
            pushed_live_samples: false,
        });
    }

    fn poll_active_scan(&mut self) {
        let mut finished: Option<(bool, bool, ScannerSession, CoreResult<ScanTelemetry>)> = None;

        if let Some(job) = self.active_scan.as_mut() {
            if let Ok((scanner, res)) = job.result_rx.try_recv() {
                finished = Some((job.is_first_scan, job.pushed_live_samples, scanner, res));
            } else {
                let (scanned, total) = job.progress.snapshot();
                if total > 0 {
                    let ratio = (scanned as f64 / total as f64).clamp(0.02, 0.99) as f32;
                    self.progress_ratio = ratio;
                    let elapsed_ms = job.started.elapsed().as_secs_f64() * 1000.0;
                    let gbps = if elapsed_ms > 0.0 {
                        (scanned as f64 / (1024.0 * 1024.0 * 1024.0)) / (elapsed_ms / 1000.0)
                    } else {
                        0.0
                    };
                    self.telemetry_text = format!(
                        "{}% - {} / {} ({:.1} GB/s)",
                        (ratio * 100.0).round() as u32,
                        format_bytes_volume(scanned),
                        format_bytes_volume(total),
                        gbps
                    );

                    // Campiona la banda istantanea in tempo reale nel grafico superiore
                    let dt = job.last_sample_at.elapsed().as_secs_f64();
                    if dt >= 0.05 && scanned >= job.last_bytes {
                        let delta_bytes = scanned - job.last_bytes;
                        let inst_gbps =
                            (delta_bytes as f64 / (1024.0 * 1024.0 * 1024.0)) / dt.max(0.001);
                        self.scan_step_counter += 1;
                        self.bandwidth_plot
                            .push_sample(self.scan_step_counter as f64, inst_gbps.max(0.05));
                        job.last_bytes = scanned;
                        job.last_sample_at = Instant::now();
                        job.pushed_live_samples = true;
                    }
                }
            }
        }

        if let Some((is_first_scan, pushed_live, scanner, res)) = finished {
            self.active_scan = None;
            self.scanner = scanner;

            match res {
                Ok(telem) => {
                    self.progress_ratio = if telem.cancelled {
                        telem.progress_ratio()
                    } else {
                        self.scan_shimmer_started = Some(Instant::now());
                        1.0
                    };
                    self.telemetry_text = telem.summary_text();
                    self.display_matches =
                        self.scanner.matches().iter().take(5000).cloned().collect();

                    if is_first_scan && !telem.cancelled {
                        self.has_active_scan = true;
                        self.results_selection.clear();
                        // Dopo UnknownInitialValue passa automaticamente a Changed per la Next Scan
                        if self.scan_type == ScanType::UnknownInitialValue {
                            self.scan_type = ScanType::Changed;
                        }
                    } else if !telem.cancelled {
                        self.results_selection
                            .retain_valid(self.display_matches.len());
                    }

                    if pushed_live {
                        self.scan_step_counter += 1;
                        self.bandwidth_plot
                            .push_sample(self.scan_step_counter as f64, 0.0);
                    } else if !telem.cancelled {
                        self.record_bandwidth_burst(telem.throughput_gbps());
                    }

                    if telem.cancelled {
                        self.status_banner =
                            Some((self.lang.scan_cancelled_info().to_string(), false));
                    } else if telem.truncated {
                        self.status_banner =
                            Some((self.lang.scan_truncated_warning().to_string(), true));
                    } else {
                        self.status_banner = None;
                    }
                }
                Err(err) => {
                    self.progress_ratio = 0.0;
                    self.telemetry_text.clear();
                    self.status_banner = Some((err.to_string(), true));
                }
            }
        }
    }

    fn periodic_live_refresh(&mut self) {
        if self.last_ptrace_check.elapsed() >= Duration::from_secs(2) {
            self.last_ptrace_check = Instant::now();
            self.ptrace_status = check_ptrace_scope();
        }
        if self.active_scan.is_some() {
            return;
        }
        if self.last_live_tick.elapsed() < Duration::from_millis(80) {
            return;
        }
        self.last_live_tick = Instant::now();

        let io = match self.current_io() {
            Some(io) => io,
            None => return,
        };

        if self.has_active_scan && !self.scanner.matches().is_empty() {
            let _ = self.scanner.refresh_visible_matches(&io, 120);
            for (dst, src) in self
                .display_matches
                .iter_mut()
                .zip(self.scanner.matches().iter())
                .take(120)
            {
                *dst = src.clone();
            }
        }

        // Aggiorna dal vivo i valori non congelati della Cheat List (senza disturbare la cella in modifica)
        let mut live_buf = vec![0u8; 64];
        for entry in &mut self.cheat_entries {
            if entry.active || self.editing_cheat_id == Some(entry.id) {
                continue;
            }
            let Some(len) = entry.value_type.fixed_size() else {
                continue;
            };
            if live_buf.len() < len {
                live_buf.resize(len, 0);
            }
            if io.read_exact(entry.address, &mut live_buf[..len]).is_ok() {
                if let Some(val) = ScanValue::from_bytes(entry.value_type, &live_buf[..len]) {
                    entry.value_text = val.to_string();
                }
            }
        }

        // Il grafico inferiore campiona il valore con l'esatto tipo associato all'indirizzo selezionato
        if self.value_plot.enabled {
            if let Some(addr) = self.value_plot.bound_address {
                let vt = self.value_plot.bound_value_type.unwrap_or(self.value_type);
                if let Some(y) = self.read_address_as_f64(&io, addr, vt) {
                    let t = self.start_instant.elapsed().as_secs_f64();
                    self.value_plot.push_sample(t, y);
                }
            }
        }
    }

    fn read_address_as_f64(&self, io: &ProcessVmIo, address: usize, vt: ValueType) -> Option<f64> {
        let concrete = if vt == ValueType::All {
            ValueType::U32
        } else {
            vt
        };
        let len = concrete.fixed_size().unwrap_or(4);
        let mut buf = vec![0u8; len];
        io.read_exact(address, &mut buf).ok()?;
        ScanValue::from_bytes(concrete, &buf)?.as_f64()
    }

    fn handle_global_hotkeys(&mut self, ctx: &egui::Context) {
        let typing_in_text = ctx.wants_keyboard_input();
        let mut toggled_any = false;

        ctx.input(|input| {
            for entry in &mut self.cheat_entries {
                let Some(hk) = parse_hotkey(&entry.hotkey) else {
                    continue;
                };
                // Non rubare tasti normali o Ctrl+C/V/X/A mentre l'utente sta scrivendo in un campo di testo
                if typing_in_text {
                    let has_mod = hk.ctrl || hk.alt;
                    let is_edit_shortcut = hk.ctrl
                        && !hk.alt
                        && !hk.shift
                        && matches!(hk.key, Key::A | Key::C | Key::V | Key::X | Key::Z);
                    if !has_mod || is_edit_shortcut {
                        continue;
                    }
                }
                if modifiers_match(input.modifiers, hk) && input.key_pressed(hk.key) {
                    entry.active = !entry.active;
                    toggled_any = true;
                }
            }
        });

        if toggled_any {
            self.sync_freezer();
        }
    }

    fn add_match_to_cheat_list(&mut self, m: &ScanMatch, notify_duplicate: bool) {
        let vt = m.current.value_type();
        if self
            .cheat_entries
            .iter()
            .any(|e| e.address == m.address && e.value_type == vt)
        {
            if notify_duplicate {
                self.status_banner =
                    Some((self.lang.already_in_cheat_list_info().to_string(), false));
            }
            return;
        }

        let id = self.next_cheat_id;
        self.next_cheat_id += 1;
        self.cheat_entries.push(CheatEntry {
            id,
            active: false,
            description: format!("0x{:X}", m.address),
            address: m.address,
            value_type: vt,
            value_text: m.current.to_string(),
            value_dirty: false,
            hotkey: format!("Ctrl+F{}", ((id - 1) % 12) + 1),
            accent_cyan: false,
        });
        self.sync_freezer();
    }

    fn show_home_view(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let ptrace_warn = if self.ptrace_status.can_inspect_other_processes() {
            None
        } else {
            Some(
                self.lang
                    .limited_permissions_tooltip(self.ptrace_status.scope),
            )
        };
        let current_proc_label = if self.selected_pid.is_some() {
            self.selected_process_label.clone()
        } else {
            self.lang.select_process_prompt().to_string()
        };
        let is_scanning = self.active_scan.is_some();
        let selected_entry = self
            .selected_pid
            .and_then(|pid| self.process_entries.iter().find(|e| e.info.pid == pid))
            .cloned();

        let picker_action = show_header_and_process_picker(
            ui,
            ctx,
            self.lang,
            selected_entry.as_ref(),
            self.selected_pid,
            &current_proc_label,
            &mut self.icon_cache,
            self.has_active_scan,
            is_scanning,
            true,
            ptrace_warn.as_deref(),
            &mut self.is_maximized,
        );

        if picker_action.toggle_picker_clicked {
            self.show_process_picker = !self.show_process_picker;
            if self.show_process_picker {
                self.refresh_process_list();
                self.picker_highlighted_pid = self.selected_pid;
                self.picker_just_opened = true;
            }
        }
        if picker_action.refresh_requested {
            self.refresh_process_list();
        }
        if picker_action.open_maps_clicked {
            if let Some(io) = self.current_io() {
                if let Ok(regs) = io.regions() {
                    self.regions = regs;
                }
            }
            self.show_maps_window = true;
        }
        if picker_action.open_settings_clicked {
            self.active_tab = SidebarTab::Settings;
        }
        if picker_action.first_or_new_scan_clicked {
            if self.has_active_scan {
                self.reset_scan_session();
            } else {
                self.start_first_scan();
            }
        }
        if picker_action.next_scan_clicked {
            self.start_next_scan();
        }

        ui.add_space(5.0);

        let telem_str = if self.telemetry_text.is_empty() {
            self.lang.idle_telemetry().to_string()
        } else {
            self.telemetry_text.clone()
        };

        let shimmer_t = self
            .scan_shimmer_started
            .map(|s| (s.elapsed().as_secs_f32() / 0.65).clamp(0.0, 1.0));

        let scan_action = show_scan_controls(
            ui,
            self.lang,
            &mut self.value_type,
            &mut self.scan_type,
            &mut self.hex_input,
            &mut self.query_input,
            &mut self.secondary_input,
            self.has_active_scan,
            is_scanning,
            self.scanner.can_undo(),
            self.anim_progress_ratio,
            shimmer_t,
            &telem_str,
        );

        if scan_action.cancel_triggered {
            if let Some(job) = self.active_scan.as_ref() {
                job.progress.cancel();
            }
        }
        if scan_action.search_triggered {
            if self.has_active_scan {
                self.start_next_scan();
            } else {
                self.start_first_scan();
            }
        }
        if scan_action.undo_triggered && self.scanner.undo_scan() {
            self.display_matches = self.scanner.matches().iter().take(5000).cloned().collect();
        }

        if let Some((msg, is_err)) = &self.status_banner {
            ui.add_space(3.0);
            let col = if *is_err {
                theme::ACCENT_AMBER
            } else {
                theme::ACCENT_CYAN
            };
            ui.label(RichText::new(msg).size(12.0).color(col));
        }

        ui.add_space(6.0);

        // Divisione dinamica/espandibile tra Centro e Footer con budget esatto al pixel
        // (considerando gli spacing verticali impliciti tra centro, splitter e footer: il footer non tocca mai il bordo inferiore!)
        let avail_h = ui.available_height();
        let avail_w = ui.available_width();
        let h_splitter_space = 8.0;
        let spacing_y = ui.spacing().item_spacing.y;
        let usable_h = (avail_h - h_splitter_space - spacing_y * 2.0 - 2.0).max(260.0);

        let footer_h =
            (usable_h * self.anim_footer_ratio).clamp(115.0, (usable_h - 150.0).max(120.0));
        let center_h = (usable_h - footer_h).max(140.0);

        let total_found = self.scanner.matches().len();
        let v_splitter_w = 8.0;
        let left_w = ((avail_w - v_splitter_w) * self.anim_left_col_ratio)
            .clamp(220.0, (avail_w - v_splitter_w - 220.0).max(220.0));
        let right_w = (avail_w - v_splitter_w - left_w).max(200.0);

        let prev_plot_mode = self.plot_expand_mode;
        let prev_plot_split = self.plot_split_ratio;

        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;

            // Colonna sinistra: Tabella Risultati espandibile
            ui.allocate_ui_with_layout(
                Vec2::new(left_w, center_h),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.set_width(left_w);
                    ui.set_height(center_h);
                    let table_action = show_results_table(
                        ui,
                        self.lang,
                        &self.display_matches,
                        total_found,
                        &mut self.results_selection,
                        self.results_expanded,
                        center_h,
                    );

                    if table_action.toggle_expand_clicked {
                        self.results_expanded = !self.results_expanded;
                        if self.results_expanded {
                            self.cheat_expanded = false;
                            self.plot_expand_mode = PlotExpandMode::Balanced;
                            self.left_col_ratio = 0.72;
                            self.footer_ratio = 0.22;
                        } else {
                            self.left_col_ratio = self.user_left_col_ratio;
                            self.footer_ratio = self.user_footer_ratio;
                        }
                    }

                    if let Some(idx) = table_action.focused_index {
                        if let Some(m) = self.display_matches.get(idx) {
                            self.value_plot.bound_address = Some(m.address);
                            self.value_plot.bound_value_type = Some(m.current.value_type());
                            self.value_plot.samples.clear();
                            self.value_plot.enabled = true;
                        }
                    }

                    if let Some(addr) = table_action.copy_address {
                        ctx.copy_text(format!("0x{:X}", addr));
                    }

                    if !table_action.add_matches.is_empty() {
                        let notify_dup = table_action.add_matches.len() == 1;
                        for m in &table_action.add_matches {
                            self.add_match_to_cheat_list(m, notify_dup);
                        }
                    }
                },
            );

            // Splitter verticale trascinabile tra Risultati e Grafici
            let v_resp = theme::vertical_splitter(ui, "home_v_splitter", center_h);
            let dx = v_resp.drag_delta().x;
            if v_resp.dragged() && dx.abs() > 0.0 && avail_w > 100.0 {
                let updated = (self.left_col_ratio + dx / avail_w).clamp(0.24, 0.76);
                self.left_col_ratio = updated;
                self.anim_left_col_ratio = updated;
                self.user_left_col_ratio = updated;
                self.results_expanded = false;
                self.config_dirty = true;
            }

            // Colonna destra: Due Grafici indipendentemente espandibili
            ui.allocate_ui_with_layout(
                Vec2::new(right_w, center_h),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.set_width(right_w);
                    ui.set_height(center_h);
                    show_telemetry_plots(
                        ui,
                        self.lang,
                        &mut self.bandwidth_plot,
                        &mut self.value_plot,
                        &mut self.plot_split_ratio,
                        &mut self.plot_expand_mode,
                        center_h,
                    );
                },
            );
        });

        if (self.plot_split_ratio - prev_plot_split).abs() > 0.001 {
            self.config_dirty = true;
        }

        // Se l'utente ha espanso uno dei due grafici, riduciamo fluidamente la colonna sinistra e il footer
        if self.plot_expand_mode != prev_plot_mode {
            if self.plot_expand_mode != PlotExpandMode::Balanced {
                self.results_expanded = false;
                self.cheat_expanded = false;
                self.left_col_ratio = 0.35;
                self.footer_ratio = 0.24;
            } else if !self.results_expanded {
                self.left_col_ratio = self.user_left_col_ratio;
                self.footer_ratio = self.user_footer_ratio;
            }
        }

        // Splitter orizzontale trascinabile tra Centro e Cheat List
        let h_resp = theme::horizontal_splitter(ui, avail_w);
        let dy = h_resp.drag_delta().y;
        if h_resp.dragged() && dy.abs() > 0.0 && avail_h > 100.0 {
            let updated = (self.footer_ratio - dy / avail_h).clamp(0.18, 0.65);
            self.footer_ratio = updated;
            self.anim_footer_ratio = updated;
            self.user_footer_ratio = updated;
            self.cheat_expanded = false;
            self.config_dirty = true;
        }

        let cheat_action = show_cheat_list(
            ui,
            self.lang,
            &mut self.cheat_entries,
            &mut self.cheat_selection,
            self.cheat_expanded,
            footer_h,
        );
        self.editing_cheat_id = cheat_action.editing_value_id;

        if cheat_action.toggle_expand_clicked {
            self.cheat_expanded = !self.cheat_expanded;
            if self.cheat_expanded {
                self.results_expanded = false;
                self.plot_expand_mode = PlotExpandMode::Balanced;
                self.footer_ratio = 0.58;
            } else {
                self.footer_ratio = self.user_footer_ratio;
            }
        }
        if cheat_action.add_manual_requested {
            self.manual_error = None;
            self.show_add_dialog = true;
        }
        if cheat_action.clear_all_requested {
            self.cheat_entries.clear();
            self.cheat_selection.selected_ids.clear();
            self.sync_freezer();
        }
        if let Some(addr) = cheat_action.copy_address {
            ctx.copy_text(format!("0x{:X}", addr));
        }
        if !cheat_action.delete_entry_ids.is_empty() {
            self.cheat_entries
                .retain(|e| !cheat_action.delete_entry_ids.contains(&e.id));
            self.sync_freezer();
        }
        if cheat_action.toggled_any {
            self.sync_freezer();
        }
        if !cheat_action.values_committed.is_empty() {
            let io_opt = self.current_io();
            for (_id, addr, vt, val_str) in cheat_action.values_committed {
                match ScanValue::parse_with_radix(vt, &val_str, false) {
                    Ok(parsed) => {
                        if let Some(ref io) = io_opt {
                            if let Err(err) = io.write_all(addr, &parsed.to_bytes()) {
                                self.status_banner = Some((err.to_string(), true));
                            }
                        }
                    }
                    Err(err) => {
                        self.status_banner = Some((err.to_string(), true));
                    }
                }
            }
            self.sync_freezer();
        }
    }

    fn show_money_scan_view(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let ptrace_warn = if self.ptrace_status.can_inspect_other_processes() {
            None
        } else {
            Some(
                self.lang
                    .limited_permissions_tooltip(self.ptrace_status.scope),
            )
        };
        let current_proc_label = if self.selected_pid.is_some() {
            self.selected_process_label.clone()
        } else {
            self.lang.select_process_prompt().to_string()
        };
        let selected_entry = self
            .selected_pid
            .and_then(|pid| self.process_entries.iter().find(|e| e.info.pid == pid))
            .cloned();
        let is_scanning = self.active_money_job.is_some();

        let picker_action = show_header_and_process_picker(
            ui,
            ctx,
            self.lang,
            selected_entry.as_ref(),
            self.selected_pid,
            &current_proc_label,
            &mut self.icon_cache,
            false,
            is_scanning,
            false,
            ptrace_warn.as_deref(),
            &mut self.is_maximized,
        );

        if picker_action.toggle_picker_clicked {
            self.show_process_picker = !self.show_process_picker;
            if self.show_process_picker {
                self.refresh_process_list();
                self.picker_highlighted_pid = self.selected_pid;
                self.picker_just_opened = true;
            }
        }
        if picker_action.refresh_requested {
            self.refresh_process_list();
        }
        if picker_action.open_maps_clicked {
            if let Some(io) = self.current_io() {
                if let Ok(regs) = io.regions() {
                    self.regions = regs;
                }
            }
            self.show_maps_window = true;
        }
        if picker_action.open_settings_clicked {
            self.active_tab = SidebarTab::Settings;
        }

        ui.add_space(6.0);

        let prev_behavior = self.money_behavior;
        let telem_str = if self.money_telemetry_text.is_empty() {
            self.lang.idle_telemetry().to_string()
        } else {
            self.money_telemetry_text.clone()
        };
        let shimmer_t = self
            .money_shimmer_started
            .map(|s| (s.elapsed().as_secs_f32() / 0.65).clamp(0.0, 1.0));
        let is_paused = self.selected_pid.is_some() && self.paused_pid == self.selected_pid;

        let action = show_money_scan_panel(
            ui,
            self.lang,
            self.selected_pid.is_some(),
            is_scanning,
            is_paused,
            &mut self.money_mode,
            &mut self.money_behavior,
            &mut self.money_value_input,
            &mut self.money_include_cents,
            self.money_session.watch_for_spend(),
            self.money_lock_order,
            &mut self.money_table_filter,
            self.money_anim_progress_ratio,
            shimmer_t,
            &telem_str,
            self.money_status_banner.as_ref(),
            self.money_session.candidates(),
            &mut self.money_quick_set_inputs,
        );
        self.money_table_interacted = action.table_interacted;

        if self.money_behavior != prev_behavior {
            self.money_session.set_behavior(self.money_behavior);
        }
        if action.start_scan {
            self.start_money_scan();
        }
        if action.cancel_scan {
            if let Some(job) = self.active_money_job.as_ref() {
                job.progress.cancel();
            }
        }
        if action.toggle_pause_game {
            self.toggle_pause_target();
        }
        if action.toggle_watch_spend {
            let next = !self.money_session.watch_for_spend();
            self.money_session.set_watch_for_spend(next);
            self.last_money_resort = Instant::now();
        }
        if action.toggle_lock_order {
            self.money_lock_order = !self.money_lock_order;
        }
        if action.sort_now {
            self.money_session.sort_candidates_now();
            self.last_money_resort = Instant::now();
        }
        if action.refine_dropped {
            if let Some(io) = self.current_io() {
                let _ = self.money_session.sample_live_tick(&io, true);
            }
            self.money_session.refine_dropped();
            self.last_money_resort = Instant::now();
        }
        if action.refine_growing {
            if let Some(io) = self.current_io() {
                let _ = self.money_session.sample_live_tick(&io, true);
            }
            self.money_session.refine_increased();
            self.last_money_resort = Instant::now();
        }
        if action.refine_unchanged {
            if let Some(io) = self.current_io() {
                let _ = self.money_session.sample_live_tick(&io, true);
            }
            self.money_session.refine_unchanged();
            self.last_money_resort = Instant::now();
        }
        if action.refine_by_value {
            match parse_narrow_range(&self.money_value_input) {
                Ok((min, max)) => {
                    if let Some(io) = self.current_io() {
                        let _ = self.money_session.sample_live_tick(&io, false);
                    }
                    self.money_session.refine_by_range(min, max);
                    self.last_money_resort = Instant::now();
                    self.money_status_banner = None;
                }
                Err(_) => {
                    self.money_status_banner =
                        Some((self.lang.money_invalid_input_err().to_string(), true));
                }
            }
        }
        if action.reset_session {
            self.reset_money_scan();
        }
        if let Some(addr) = action.copy_address {
            ctx.copy_text(format!("0x{:X}", addr));
        }
        if let Some((addr, vt, scale, val_str)) = action.write_candidate {
            match parse_currency_number(&val_str) {
                Some(logical_val) => match encode_scaled_money_bytes(logical_val, vt, scale) {
                    Ok(bytes) => {
                        if let Some(io) = self.current_io() {
                            match io.write_all(addr, &bytes) {
                                Ok(()) => {
                                    self.money_status_banner = Some((
                                        self.lang.money_wrote_value(addr, val_str.trim()),
                                        false,
                                    ));
                                    let _ = self.money_session.sample_live_tick(&io, false);
                                }
                                Err(err) => {
                                    self.money_status_banner = Some((err.to_string(), true));
                                }
                            }
                        }
                    }
                    Err(err) => {
                        self.money_status_banner = Some((err.to_string(), true));
                    }
                },
                None => {
                    self.money_status_banner =
                        Some((self.lang.money_invalid_input_err().to_string(), true));
                }
            }
        }
        if let Some(cand) = action.add_to_cheat_list {
            self.add_money_candidate_to_cheat_list(&cand);
        }
    }

    fn show_settings_view(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        // Barra superiore con titolo e pulsanti finestra (– □ ×) anche nelle Impostazioni
        ui.horizontal(|ui| {
            let resp =
                ui.heading(RichText::new(self.lang.settings_title()).color(theme::TEXT_PRIMARY));
            let drag_w = (ui.available_width() - 78.0).max(20.0);
            let (_, drag_resp) =
                ui.allocate_exact_size(Vec2::new(drag_w, 26.0), egui::Sense::click_and_drag());
            if drag_resp.drag_started() || resp.drag_started() {
                ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_space(4.0);
                theme::macos_window_controls_rtl(ui, ctx, self.lang, &mut self.is_maximized);
            });
        });

        ui.add_space(10.0);

        let card_w = ui.available_width();

        egui::ScrollArea::vertical()
            .id_salt("settings_scroll_area")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                // Card 1: Lingua & Parametri Prestazioni con spiegazioni semplici integrate
                egui::Frame::none()
                    .fill(theme::BG_PANEL)
                    .stroke(Stroke::new(1.0_f32, theme::BORDER_SUBTLE))
                    .rounding(Rounding::same(8.0))
                    .inner_margin(egui::Margin::symmetric(16.0, 14.0))
                    .show(ui, |ui| {
                        ui.set_min_width((card_w - 32.0).max(280.0));

                        // 1. Lingua Interfaccia
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 10.0;
                            ui.label(
                                RichText::new(self.lang.language_label())
                                    .strong()
                                    .size(13.5)
                                    .color(theme::ACCENT_CYAN),
                            );
                            ui.add_space(6.0);

                            for (target_lang, label) in [
                                (Language::Italian, "Italiano"),
                                (Language::English, "English"),
                            ] {
                                let selected = self.lang == target_lang;
                                let fill = if selected {
                                    theme::BG_ROW_SELECTED
                                } else {
                                    theme::BG_INPUT
                                };
                                let border = if selected {
                                    theme::ACCENT_CYAN
                                } else {
                                    theme::BORDER_SUBTLE
                                };
                                let text_col = if selected {
                                    theme::TEXT_PRIMARY
                                } else {
                                    theme::TEXT_MUTED
                                };
                                if ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new(label)
                                                .size(12.5)
                                                .strong()
                                                .color(text_col),
                                        )
                                        .fill(fill)
                                        .stroke(Stroke::new(1.2_f32, border))
                                        .rounding(Rounding::same(6.0))
                                        .min_size(Vec2::new(92.0, 27.0)),
                                    )
                                    .clicked()
                                {
                                    self.lang = target_lang;
                                    self.config_dirty = true;
                                }
                            }
                        });

                        ui.add_space(6.0);
                        ui.separator();
                        ui.add_space(6.0);

                        // 2. Dimensione Blocco Lettura RAM (KB)
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 8.0;
                            ui.label(
                                RichText::new(self.lang.chunk_size_label())
                                    .strong()
                                    .size(13.0)
                                    .color(theme::TEXT_PRIMARY),
                            );
                            theme::info_badge(ui, self.lang.chunk_size_info());
                            ui.add_space(8.0);
                            if ui
                                .add(
                                    egui::Slider::new(&mut self.chunk_size_kb, 64..=512)
                                        .step_by(64.0)
                                        .suffix(" KB"),
                                )
                                .changed()
                            {
                                self.config_dirty = true;
                            }
                        });
                        ui.label(
                            RichText::new(self.lang.chunk_size_info())
                                .size(11.5)
                                .color(theme::TEXT_MUTED),
                        );

                        ui.add_space(8.0);
                        ui.separator();
                        ui.add_space(6.0);

                        // 3. Frequenza Blocco Valori / Freeze (ms)
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 8.0;
                            ui.label(
                                RichText::new(self.lang.freeze_interval_label())
                                    .strong()
                                    .size(13.0)
                                    .color(theme::TEXT_PRIMARY),
                            );
                            theme::info_badge(ui, self.lang.freeze_interval_info());
                            ui.add_space(8.0);
                            if ui
                                .add(
                                    egui::Slider::new(&mut self.freeze_interval_ms, 5..=250)
                                        .suffix(" ms"),
                                )
                                .changed()
                            {
                                self.freezer.set_interval_ms(self.freeze_interval_ms);
                                self.config_dirty = true;
                            }
                        });
                        ui.label(
                            RichText::new(self.lang.freeze_interval_info())
                                .size(11.5)
                                .color(theme::TEXT_MUTED),
                        );

                        ui.add_space(8.0);
                        ui.separator();
                        ui.add_space(6.0);

                        // 4. Thread Paralleli CPU (effettivamente applicati al thread pool Rayon!)
                        let max_threads = self.detected_cpu_threads.max(1);
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 8.0;
                            ui.label(
                                RichText::new(self.lang.threads_label())
                                    .strong()
                                    .size(13.0)
                                    .color(theme::TEXT_PRIMARY),
                            );
                            theme::info_badge(ui, self.lang.threads_info());
                            ui.add_space(8.0);
                            if ui
                                .add(
                                    egui::Slider::new(&mut self.rayon_threads, 1..=max_threads)
                                        .suffix(" threads"),
                                )
                                .changed()
                            {
                                self.scanner.set_num_threads(Some(self.rayon_threads));
                                self.config_dirty = true;
                            }

                            let auto_badge = match self.lang {
                                Language::Italian => {
                                    format!("Rilevati sul PC: {} (Auto)", max_threads)
                                }
                                Language::English => {
                                    format!("Detected on PC: {} (Auto)", max_threads)
                                }
                            };
                            ui.label(
                                RichText::new(auto_badge)
                                    .size(12.0)
                                    .strong()
                                    .color(theme::ACCENT_EMERALD),
                            );
                        });
                        ui.label(
                            RichText::new(self.lang.threads_info())
                                .size(11.5)
                                .color(theme::TEXT_MUTED),
                        );
                    });

                ui.add_space(12.0);

                // Card 2: Permessi di Lettura Memoria (Pronta alla pubblicazione, zero percorsi personali)
                egui::Frame::none()
                    .fill(theme::BG_PANEL)
                    .stroke(Stroke::new(1.0_f32, theme::BORDER_SUBTLE))
                    .rounding(Rounding::same(8.0))
                    .inner_margin(egui::Margin::symmetric(16.0, 14.0))
                    .show(ui, |ui| {
                        ui.set_min_width((card_w - 32.0).max(280.0));

                        let has_full_access = self.ptrace_status.can_inspect_other_processes();

                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 10.0;
                            ui.label(
                                RichText::new(self.lang.permissions_card_title())
                                    .strong()
                                    .size(14.0)
                                    .color(theme::ACCENT_CYAN),
                            );

                            let (status_label, status_col) = match (self.lang, has_full_access) {
                                (Language::Italian, true) => {
                                    ("Accesso Completo Attivo", theme::ACCENT_EMERALD)
                                }
                                (Language::English, true) => {
                                    ("Full Access Enabled", theme::ACCENT_EMERALD)
                                }
                                (Language::Italian, false) => {
                                    ("Protezione Standard Linux Attiva", theme::ACCENT_AMBER)
                                }
                                (Language::English, false) => {
                                    ("Standard Linux Protection Active", theme::ACCENT_AMBER)
                                }
                            };

                            egui::Frame::none()
                                .fill(theme::BG_INPUT)
                                .stroke(Stroke::new(1.0_f32, status_col))
                                .rounding(Rounding::same(5.0))
                                .inner_margin(egui::Margin::symmetric(8.0, 2.0))
                                .show(ui, |ui| {
                                    ui.label(
                                        RichText::new(status_label)
                                            .size(11.5)
                                            .strong()
                                            .color(status_col),
                                    );
                                });

                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new(self.lang.recheck_permissions_btn())
                                            .size(11.5)
                                            .color(theme::TEXT_PRIMARY),
                                    )
                                    .fill(theme::BG_INPUT)
                                    .stroke(Stroke::new(1.0_f32, theme::BORDER_SUBTLE))
                                    .rounding(Rounding::same(5.0))
                                    .min_size(Vec2::new(72.0, 22.0)),
                                )
                                .clicked()
                            {
                                self.ptrace_status = check_ptrace_scope();
                            }
                        });

                        ui.add_space(6.0);
                        ui.label(
                            RichText::new(self.lang.permissions_card_explanation())
                                .size(12.0)
                                .color(theme::TEXT_MUTED),
                        );

                        if !has_full_access {
                            ui.add_space(8.0);
                            let cmd_setcap = "sudo setcap cap_sys_ptrace+ep $(which oxidescan)";
                            let cmd_yama = "echo 0 | sudo tee /proc/sys/kernel/yama/ptrace_scope";

                            for cmd in [cmd_setcap, cmd_yama] {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 8.0;
                                    egui::Frame::none()
                                        .fill(theme::BG_INPUT)
                                        .stroke(Stroke::new(1.0_f32, theme::BORDER_SUBTLE))
                                        .rounding(Rounding::same(5.0))
                                        .inner_margin(egui::Margin::symmetric(10.0, 4.0))
                                        .show(ui, |ui| {
                                            ui.label(
                                                RichText::new(cmd)
                                                    .monospace()
                                                    .size(12.0)
                                                    .color(theme::ACCENT_AMBER),
                                            );
                                        });

                                    let copy_label = match self.lang {
                                        Language::Italian => "Copia",
                                        Language::English => "Copy",
                                    };
                                    if ui
                                        .add(
                                            egui::Button::new(
                                                RichText::new(copy_label)
                                                    .size(11.5)
                                                    .color(theme::ACCENT_CYAN),
                                            )
                                            .fill(theme::BG_INPUT)
                                            .stroke(Stroke::new(1.0_f32, theme::BORDER_SUBTLE))
                                            .rounding(Rounding::same(5.0))
                                            .min_size(Vec2::new(56.0, 24.0)),
                                        )
                                        .clicked()
                                    {
                                        ctx.copy_text(cmd.to_string());
                                        self.copied_cmd_feedback = Some(Instant::now());
                                    }
                                });
                                ui.add_space(4.0);
                            }

                            if let Some(t) = self.copied_cmd_feedback {
                                if t.elapsed() < Duration::from_secs(3) {
                                    let copied_msg = match self.lang {
                                        Language::Italian => "Comando copiato negli appunti!",
                                        Language::English => "Command copied to clipboard!",
                                    };
                                    ui.label(
                                        RichText::new(copied_msg)
                                            .size(11.5)
                                            .color(theme::ACCENT_EMERALD),
                                    );
                                }
                            }
                        }
                    });
            });
    }

    fn try_commit_manual_entry(&mut self) {
        let clean_hex = self
            .manual_addr_hex
            .trim()
            .strip_prefix("0x")
            .or_else(|| self.manual_addr_hex.trim().strip_prefix("0X"))
            .unwrap_or(self.manual_addr_hex.trim());

        let Ok(addr) = usize::from_str_radix(clean_hex, 16) else {
            self.manual_error = Some(self.lang.manual_invalid_addr_err().to_string());
            return;
        };

        if ScanValue::parse_with_radix(self.manual_type, &self.manual_value, false).is_err() {
            self.manual_error = Some(self.lang.manual_invalid_value_err().to_string());
            return;
        }

        let id = self.next_cheat_id;
        self.next_cheat_id += 1;
        self.cheat_entries.push(CheatEntry {
            id,
            active: false,
            description: if self.manual_desc.trim().is_empty() {
                format!("0x{:X}", addr)
            } else {
                self.manual_desc.trim().to_string()
            },
            address: addr,
            value_type: self.manual_type,
            value_text: self.manual_value.trim().to_string(),
            value_dirty: false,
            hotkey: self.manual_hotkey.trim().to_string(),
            accent_cyan: false,
        });
        self.sync_freezer();
        self.manual_error = None;
        self.show_add_dialog = false;
    }
}

fn build_process_entries(icon_index: &mut DesktopIconIndex) -> Vec<ProcessListEntry> {
    let mut entries: Vec<ProcessListEntry> = list_processes()
        .unwrap_or_default()
        .into_iter()
        .map(|info| {
            let meta = icon_index.resolve_process(&info);
            ProcessListEntry {
                is_game: info.is_game || meta.is_game,
                is_desktop_app: meta.is_desktop_app,
                display_name: meta.display_name,
                icon: meta.icon,
                info,
            }
        })
        .collect();
    entries.sort_by_key(ProcessListEntry::sort_rank);
    entries
}

enum FirstScanParams {
    AllExact(Vec<ScanValue>),
    Condition {
        value_type: ValueType,
        scan_type: ScanType,
        target: Option<ScanValue>,
        secondary: Option<ScanValue>,
    },
}

impl Drop for OxideScanApp {
    fn drop(&mut self) {
        self.ensure_target_resumed();
    }
}

impl eframe::App for OxideScanApp {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0.0, 0.0, 0.0, 0.0]
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.ensure_target_resumed();
        self.persist_config();
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // 1. Legge geometria finestra e rileva immediatamente qualsiasi cambio dimensione
        let (screen_size, inner_rect, outer_rect, actual_max) = ctx.input(|i| {
            let vp = i.viewport();
            (
                i.screen_rect().size(),
                vp.inner_rect,
                vp.outer_rect,
                vp.maximized,
            )
        });

        let prev_maximized = self.is_maximized;
        if let Some(max_flag) = actual_max {
            self.is_maximized = max_flag;
        }
        if self.is_maximized != prev_maximized {
            self.window_config_dirty_since = Some(Instant::now());
        }

        // Fast-path anti-stretching/tearing durante il resize:
        // al cambio dimensione scarta subito la cache layout di 1 frame (request_discard sul pass 0)
        // così TableBuilder, ScrollArea e grafici si ridisegnano esattamente nella nuova dimensione
        // nello stesso frame, senza ritardi né strappi visivi.
        let size_changed = (screen_size - self.last_viewport_size).length_sq() > 0.25;
        if size_changed {
            self.last_viewport_size = screen_size;
            self.resizing_until = Some(Instant::now() + Duration::from_millis(200));
            self.anim_left_col_ratio = self.left_col_ratio;
            self.anim_footer_ratio = self.footer_ratio;
            if ctx.cumulative_pass_nr() == 0 {
                ctx.request_discard("window_resized");
            }
            ctx.request_repaint();
        }

        let is_resizing = self
            .resizing_until
            .map(|until| Instant::now() < until)
            .unwrap_or(false);
        if !is_resizing {
            self.resizing_until = None;
        }

        // Registra la dimensione e posizione esatta della finestra (solo quando non massimizzata)
        if !self.is_maximized {
            if let Some(ir) = inner_rect {
                let w = ir.width().round();
                let h = ir.height().round();
                if w >= MIN_WINDOW_WIDTH
                    && h >= MIN_WINDOW_HEIGHT
                    && ((w - self.window_width).abs() >= 1.0
                        || (h - self.window_height).abs() >= 1.0)
                {
                    self.window_width = w;
                    self.window_height = h;
                    self.window_config_dirty_since = Some(Instant::now());
                }
            }
            if let Some(or) = outer_rect {
                let x = or.min.x.round();
                let y = or.min.y.round();
                if x.is_finite() && y.is_finite() {
                    let changed_pos = self
                        .window_x
                        .map(|px| (px - x).abs() >= 2.0)
                        .unwrap_or(true)
                        || self
                            .window_y
                            .map(|py| (py - y).abs() >= 2.0)
                            .unwrap_or(true);
                    if changed_pos {
                        self.window_x = Some(x);
                        self.window_y = Some(y);
                        self.window_config_dirty_since = Some(Instant::now());
                    }
                }
            }
        }

        self.icon_cache.begin_frame();
        self.poll_active_scan();
        self.poll_active_money_job();
        self.handle_global_hotkeys(ctx);

        // Durante il trascinamento dei bordi finestra sospendiamo le letture `/proc` non essenziali
        // per mantenere il frame time sotto 0.5ms ed evitare qualsiasi lag di ridisegno.
        if !is_resizing {
            self.periodic_live_refresh();
            self.tick_money_live_tracker();
        }

        let animating = self.step_animations();
        let pointer_down = ctx.input(|i| i.pointer.primary_down());
        let window_save_ready = self
            .window_config_dirty_since
            .map(|since| since.elapsed() >= Duration::from_millis(350))
            .unwrap_or(false);
        if (self.config_dirty || window_save_ready) && !pointer_down && !is_resizing {
            self.persist_config();
        }

        let money_live_active = self.active_tab == SidebarTab::MoneyScan
            && !self.money_session.candidates().is_empty()
            && self.paused_pid.is_none();
        let refresh_ms = if is_resizing
            || self.active_scan.is_some()
            || self.active_money_job.is_some()
            || animating
        {
            16
        } else if money_live_active {
            50
        } else {
            80
        };
        ctx.request_repaint_after(Duration::from_millis(refresh_ms));

        let outer_rounding = if self.is_maximized {
            Rounding::ZERO
        } else {
            Rounding::same(16.0)
        };

        egui::CentralPanel::default()
            .frame(
                egui::Frame::none().outer_margin(egui::Margin::same(if self.is_maximized {
                    0.0
                } else {
                    4.0
                })),
            )
            .show(ctx, |ui| {
                let full_rect = ui.max_rect();

                // Ridimensionamento fluido dai bordi e dagli angoli della finestra borderless
                theme::handle_frameless_window_resize(ctx, full_rect, self.is_maximized);

                // Lo stroke del bordo esterno viene disegnato su `full_rect.shrink(0.75)` SENZA
                // tagliarlo con `set_clip_rect(full_rect)`, così tutti i 4 lati e i 4 angoli arrotondati
                // risultano sempre nitidi e perfettamente simmetrici.
                let border_rect = if self.is_maximized {
                    full_rect
                } else {
                    full_rect.shrink(0.75)
                };
                ui.painter()
                    .rect_filled(border_rect, outer_rounding, theme::BG_PRIMARY);

                let sidebar_w = 120.0;
                let sidebar_rect = egui::Rect::from_min_size(
                    border_rect.min,
                    Vec2::new(sidebar_w, border_rect.height()),
                );
                let sidebar_rounding = if self.is_maximized {
                    Rounding::ZERO
                } else {
                    Rounding {
                        nw: 16.0,
                        sw: 16.0,
                        ne: 0.0,
                        se: 0.0,
                    }
                };
                ui.painter()
                    .rect_filled(sidebar_rect, sidebar_rounding, theme::BG_SIDEBAR);
                ui.painter().vline(
                    sidebar_rect.right(),
                    sidebar_rect.y_range(),
                    Stroke::new(1.0_f32, theme::BORDER_SUBTLE),
                );

                // Layout interno clippato con margine interno rispetto al bordo arrotondato
                let inner_clip = border_rect.shrink(1.0);
                ui.allocate_ui_with_layout(
                    full_rect.size(),
                    egui::Layout::left_to_right(egui::Align::Min),
                    |ui| {
                        ui.set_clip_rect(inner_clip);
                        ui.spacing_mut().item_spacing = Vec2::ZERO;

                        // Colonna Sidebar (120px)
                        ui.allocate_ui_with_layout(
                            Vec2::new(sidebar_w, full_rect.height()),
                            egui::Layout::top_down(egui::Align::Center),
                            |ui| {
                                ui.spacing_mut().item_spacing = Vec2::new(8.0, 6.0);
                                ui.set_min_size(Vec2::new(sidebar_w, full_rect.height()));
                                ui.set_max_size(Vec2::new(sidebar_w, full_rect.height()));
                                egui::Frame::none()
                                    .inner_margin(egui::Margin::symmetric(8.0, 8.0))
                                    .show(ui, |ui| {
                                        show_sidebar(
                                            ui,
                                            &mut self.active_tab,
                                            self.lang,
                                            self.logo_texture.as_ref(),
                                        );
                                    });
                            },
                        );

                        // Area principale a destra con margine interno sicuro
                        let content_w = (full_rect.width() - sidebar_w).max(400.0);
                        ui.allocate_ui_with_layout(
                            Vec2::new(content_w, full_rect.height()),
                            egui::Layout::top_down(egui::Align::Min),
                            |ui| {
                                ui.spacing_mut().item_spacing = Vec2::new(8.0, 6.0);
                                egui::Frame::none()
                                    .inner_margin(egui::Margin::symmetric(14.0, 10.0))
                                    .show(ui, |ui| {
                                        ui.set_width((content_w - 28.0).max(360.0));
                                        ui.set_height((full_rect.height() - 20.0).max(360.0));
                                        match self.active_tab {
                                            SidebarTab::Home => self.show_home_view(ui, ctx),
                                            SidebarTab::MoneyScan => {
                                                self.show_money_scan_view(ui, ctx)
                                            }
                                            SidebarTab::Settings => {
                                                self.show_settings_view(ui, ctx)
                                            }
                                        }
                                    });
                            },
                        );
                    },
                );

                // Bordo arrotondato esterno sopra tutto (non clippato, 1.5px simmetrici su tutti i 4 lati)
                if !self.is_maximized {
                    ui.painter().rect_stroke(
                        border_rect,
                        outer_rounding,
                        Stroke::new(1.5_f32, theme::BORDER_WINDOW),
                    );
                }
            });

        // Modale Selettore Processi in stile Cheat Engine (centrata, con icone reali, ricerca live e auto-refresh ogni 1.5s)
        if self.show_process_picker {
            if self.last_picker_refresh.elapsed() >= Duration::from_millis(1500) {
                self.refresh_process_list();
            }

            let modal_action = show_process_picker_modal(
                ctx,
                self.lang,
                &self.process_entries,
                &mut self.icon_cache,
                &mut self.process_filter,
                &mut self.picker_tab,
                &mut self.picker_highlighted_pid,
                &mut self.picker_just_opened,
            );

            if modal_action.refresh_requested {
                self.refresh_process_list();
            }
            if let Some(pid) = modal_action.selected_pid {
                self.select_process(pid);
                self.show_process_picker = false;
            } else if modal_action.close_requested {
                self.show_process_picker = false;
            }
        }

        // Finestra modale Mappa Memoria (/proc/[pid]/maps)
        if self.show_maps_window {
            let mut open = self.show_maps_window;
            egui::Window::new(self.lang.maps_window_title(self.selected_pid.unwrap_or(0)))
                .default_size([720.0, 420.0])
                .open(&mut open)
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.checkbox(
                            &mut self.maps_only_scannable,
                            self.lang.maps_only_scannable_label(),
                        );
                        if theme::refresh_icon_button(
                            ui,
                            Vec2::new(24.0, 24.0),
                            self.lang.refresh_processes_tooltip(),
                        )
                        .clicked()
                        {
                            if let Some(io) = self.current_io() {
                                if let Ok(regs) = io.regions() {
                                    self.regions = regs;
                                }
                            }
                        }
                    });
                    ui.separator();

                    let filtered: Vec<&MemoryRegion> = self
                        .regions
                        .iter()
                        .filter(|r| !self.maps_only_scannable || r.is_scannable_rw())
                        .collect();

                    TableBuilder::new(ui)
                        .striped(true)
                        .column(Column::exact(130.0))
                        .column(Column::exact(130.0))
                        .column(Column::exact(55.0))
                        .column(Column::exact(85.0))
                        .column(Column::exact(110.0))
                        .column(Column::remainder())
                        .max_scroll_height(320.0)
                        .header(22.0, |mut h| {
                            for col in self.lang.maps_col_headers() {
                                h.col(|ui| {
                                    ui.label(RichText::new(col).strong().color(theme::TEXT_MUTED));
                                });
                            }
                        })
                        .body(|body| {
                            body.rows(22.0, filtered.len(), |mut row| {
                                let r = filtered[row.index()];
                                row.col(|ui| {
                                    ui.label(RichText::new(format!("0x{:X}", r.start)).monospace());
                                });
                                row.col(|ui| {
                                    ui.label(RichText::new(format!("0x{:X}", r.end)).monospace());
                                });
                                row.col(|ui| {
                                    ui.label(RichText::new(r.perms.as_str_code()).monospace());
                                });
                                row.col(|ui| {
                                    ui.label(format_bytes_volume(r.size()));
                                });
                                row.col(|ui| {
                                    ui.label(r.category.label());
                                });
                                row.col(|ui| {
                                    ui.label(r.pathname.as_deref().unwrap_or("[anonymous]"));
                                });
                            });
                        });
                });
            self.show_maps_window = open;
        }

        // Finestra modale per aggiunta indirizzo manuale (+) con validazione inline
        if self.show_add_dialog {
            let mut open = self.show_add_dialog;
            let mut submit_now = false;
            egui::Window::new(self.lang.add_manual_title())
                .collapsible(false)
                .resizable(false)
                .open(&mut open)
                .show(ctx, |ui| {
                    egui::Grid::new("manual_add_grid")
                        .num_columns(2)
                        .spacing([12.0, 8.0])
                        .show(ui, |ui| {
                            ui.label(self.lang.col_description());
                            let r = ui.text_edit_singleline(&mut self.manual_desc);
                            if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                                submit_now = true;
                            }
                            ui.end_row();

                            ui.label(self.lang.manual_addr_label());
                            let r = ui.text_edit_singleline(&mut self.manual_addr_hex);
                            if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                                submit_now = true;
                            }
                            ui.end_row();

                            ui.label(self.lang.col_type());
                            egui::ComboBox::from_id_salt("manual_type_combo")
                                .selected_text(self.manual_type.label())
                                .show_ui(ui, |ui| {
                                    for &vt in ValueType::CONCRETE_TYPES {
                                        ui.selectable_value(&mut self.manual_type, vt, vt.label());
                                    }
                                });
                            ui.end_row();

                            ui.label(self.lang.col_value());
                            let r = ui.text_edit_singleline(&mut self.manual_value);
                            if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                                submit_now = true;
                            }
                            ui.end_row();

                            ui.label("Hotkey:");
                            let r = ui.text_edit_singleline(&mut self.manual_hotkey);
                            if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                                submit_now = true;
                            }
                            ui.end_row();
                        });

                    if let Some(err) = &self.manual_error {
                        ui.add_space(6.0);
                        ui.label(RichText::new(err).size(12.0).color(theme::ACCENT_RED));
                    }

                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if ui.button("OK").clicked() {
                            submit_now = true;
                        }
                        if ui.button(self.lang.cancel_scan()).clicked() {
                            self.show_add_dialog = false;
                            self.manual_error = None;
                        }
                    });
                });

            if submit_now {
                self.try_commit_manual_entry();
            }
            if !open {
                self.show_add_dialog = false;
                self.manual_error = None;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_various_hotkey_combinations() {
        assert_eq!(
            parse_hotkey("Ctrl+F1"),
            Some(ParsedHotkey {
                ctrl: true,
                alt: false,
                shift: false,
                key: Key::F1,
            })
        );
        assert_eq!(
            parse_hotkey("alt + shift + h"),
            Some(ParsedHotkey {
                ctrl: false,
                alt: true,
                shift: true,
                key: Key::H,
            })
        );
        assert_eq!(
            parse_hotkey("F12"),
            Some(ParsedHotkey {
                ctrl: false,
                alt: false,
                shift: false,
                key: Key::F12,
            })
        );
        assert_eq!(parse_hotkey("Ctrl+"), None);
        assert_eq!(parse_hotkey(""), None);
    }
}
