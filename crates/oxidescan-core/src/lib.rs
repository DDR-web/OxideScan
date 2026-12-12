//! OxideScan Core Engine
//!
//! Low-latency memory inspection, parallel multi-threaded scanning (`rayon`),
//! desktop/Steam/Windows PE process icon resolution, and background value freezing
//! with OS-agnostic traits and a high-throughput Linux `process_vm_readv`/`process_vm_writev` backend.

pub mod error;
pub mod freezer;
pub mod icons;
pub mod memory;
pub mod money_scan;
pub mod process;
pub mod scanner;
pub mod types;

pub use error::{CoreError, Result};
pub use freezer::{FreezerCommand, FreezerHandle, FrozenTarget, DEFAULT_FREEZE_INTERVAL_MS};
pub use icons::{extract_pe_icon_bytes, DesktopIconIndex, IconSource, ResolvedProcessMeta};
pub use memory::{
    MemoryReader, MemoryRegion, MemoryWriter, ProcessVmIo, RegionCategory, RegionPerms,
    DEFAULT_CHUNK_SIZE,
};
pub use money_scan::{
    encode_scaled_money_bytes, format_money_rate, format_money_value, parse_currency_input,
    parse_currency_number, parse_narrow_range, MoneyBehavior, MoneyCandidate, MoneyDiscoveryConfig,
    MoneyScanMode, MoneyTrackerSession, ParsedCurrencyQuery, MAX_MONEY_CANDIDATES,
};
pub use process::{
    check_ptrace_scope, filter_processes, list_processes, pause_process, resume_process,
    ProcessInfo, PtraceScopeStatus,
};
pub use scanner::{
    format_bytes_volume, ScanMatch, ScanProgressTracker, ScanTelemetry, ScannerSession,
    MAX_SCAN_MATCHES,
};
pub use types::{ScanType, ScanValue, ValueTrend, ValueType};
