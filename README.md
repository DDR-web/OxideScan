<p align="center">
  <img src="assets/logo.png" alt="OxideScan Logo" width="128" height="128" />
</p>

<h1 align="center">OxideScan</h1>

<p align="center">
  <strong>High-performance native Linux Memory Scanner &amp; Editor written in Rust</strong>
</p>

<p align="center">
  <a href="https://github.com/DDR-web/OxideScan/releases/latest"><img src="https://img.shields.io/github/v/release/DDR-web/OxideScan?color=00FFD0&style=flat-square" alt="Latest Release" /></a>
  <a href="https://github.com/DDR-web/OxideScan/actions/workflows/ci.yml"><img src="https://img.shields.io/github/actions/workflow/status/DDR-web/OxideScan/ci.yml?branch=main&style=flat-square&label=CI" alt="CI Status" /></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-00FFD0?style=flat-square" alt="License: MIT" /></a>
  <img src="https://img.shields.io/badge/language-Rust-FFAA33?style=flat-square" alt="Rust" />
  <img src="https://img.shields.io/badge/platform-Linux%20(X11%20%2F%20Wayland)-14E89E?style=flat-square" alt="Platform: Linux" />
</p>

---

**OxideScan** is a modern, lightweight, ultra-fast alternative to Game Conqueror (`scanmem`) and Cheat Engine on Linux. Built from the ground up in Rust, it combines zero-`ptrace` bulk memory reads (`process_vm_readv`/`process_vm_writev`), Rayon multi-threaded parallel scanning, a dedicated low-latency freeze worker, and a sleek GPU-accelerated `egui` interface.

<p align="center">
  <img src="assets/screenshot.jpg" alt="OxideScan Interface" width="900" />
</p>

## Key Features

- **Blazing-Fast Linux Memory I/O**:
  - Parses `/proc/[pid]/maps` to target writable private regions (`rw-p` Heap, Stack, Anonymous, Module `.data`/`.bss`) while safely skipping device/kernel mappings.
  - Uses `process_vm_readv` and `process_vm_writev` with configurable block sizes (`64 KB – 512 KB`) to eliminate `ptrace` context-switch overhead.
  - Coalesces adjacent match reads during `Next Scan` into contiguous spans, cutting syscall counts by orders of magnitude.
- **Full Cheat Engine-Style Scan Engine**:
  - **Value Types**: `All` (multi-type simultaneous scan), `1 Byte`, `2 Bytes`, `4 Bytes`, `8 Bytes`, `Float`, `Double`, `Boolean`, `String (UTF-8)`, `Byte Array (AOB)`, plus `Hex` input toggle.
  - **Scan Modes**: `Exact Value`, `Bigger than`, `Smaller than`, `Value between`, `Unknown initial value`, `Increased`, `Increased by`, `Decreased`, `Decreased by`, `Changed`, `Unchanged`, plus `Undo Scan`.
  - **Non-Blocking Background Scans**: Runs on a dedicated worker with live progress bar, live bandwidth plotting (GB/s), instant scan cancellation, configurable CPU thread count (auto-detected per machine), and a global safety match cap (`1.5M`) to prevent OOM.
- **Cheat List, Multi-Selection & Async Value Freezer**:
  - Full Cheat Engine-style multi-selection in both **Scan Results** and **Cheat List**: click, `Ctrl+Click`, `Shift+Click`, `Ctrl+A`, and live rounded rubber-band drag marquee selection.
  - Double-click, right-click, or bulk-add (`+ Cheat List (N)`) scan results; edit values, toggle freeze, or delete multiple Cheat List entries at once.
  - Toggle real-time value freezing (`5 ms – 250 ms` configurable loop) with custom editable hotkeys (`Ctrl+F1..F12`, `Ctrl+H`, `Alt+Shift+...`).
  - Live refresh of unfrozen values and safe commit-on-Enter/blur editing (never writes partial keystrokes to RAM).
  - Automatically disables active freezes when switching target processes.
- **Kinetic Money Scanner (`Money Scan`)**:
  - Dedicated sidebar tab built specifically for fast-moving or abbreviated (`14.3K`, `2.5M`, `1.2B`) game currencies where traditional exact scanning fails.
  - **2-Pass Kinetic Discovery**: scans 100% of writable RAM in parallel (including 64-bit Unreal Engine 5 `Double` heaps at `0x7FF8...`) and isolates actively changing addresses in ~1.2s — plus an **Auto-Detect (No Number)** mode for counters moving too fast to read, and optional `×100` cents scaling.
  - **Smart Anti-Noise Scoring & Spend Detection**: automatically penalizes engine timers (`1.0/s`, `1000/s`), FPS counters, oscillating render floats, and replicated engine swarms; **Watch for Spend** highlights clean spend drops (`95–99% SPEND!`).
  - **Stable Live Table**: row order auto-pauses on hover/edit (with manual `Lock Order` / `Sort Now`), inline Quick Edit, 1-click `+ Cheat List`, and optional safe **Pause Game (`SIGSTOP`/`SIGCONT`)** with guaranteed auto-resume on exit.
- **Cheat Engine-Style Process Picker with Real Icons & RAM Badges**:
  - Dedicated centered **Process List** modal with **Applications & Games** and **All Processes** tabs, instant search by app/game name or PID (decimal & hex), **RAM (`VmRSS`) badges**, and RAM-descending game sorting so real engines (e.g. Unreal `-Win64-Shipping.exe`, resolved cleanly even when renamed to `GameThread`) always appear above tiny launcher stubs.
  - Resolves real application & game icons automatically on Linux: XDG `.desktop` + icon themes (PNG & SVG via `resvg`, Flatpak, Snap), **Steam / Proton** `librarycache` icons (`SteamAppId`), and **direct Windows PE `.exe` embedded icon extraction** (`RT_GROUP_ICON` / `RT_ICON`) for Wine/Proton/Lutris/Heroic games.
- **Modern Frameless UI (`egui` / `eframe`)**:
  - Dark teal & slate palette (`#0c1a1a`, cyan `#00FFD0`, amber `#FFAA33`), rounded frameless window with crisp borders, tear-free Linux X11/Wayland resizing, and macOS-style window controls.
  - Fluid 60 FPS animations: smooth progress bar glide with completion shimmer wave, animated panel expansion, modal entrance transitions, and responsive hover states.
  - Real-time **Scan Bandwidth** and **Value Monitor** plots (`egui_plot`).
  - Expandable and drag-resizable panels across the entire Home workspace with **automatic session persistence** (`~/.config/oxidescan/config.ini`) for exact window size/position/maximized state, panel ratios, language, and engine settings.
  - Built-in **Memory Regions (`/proc/[pid]/maps`)** inspector modal.
  - Multi-language UI (**English** default & **Italian**) with inline tooltips and settings explanations.

## Workspace Architecture

```text
OxideScan/
├── assets/
│   └── logo.png                  # Official application icon & embedded UI logo
├── crates/
│   ├── oxidescan-core/           # Pure Rust memory engine (zero GUI dependencies)
│   │   └── src/
│   │       ├── error.rs          # Structured CoreError types
│   │       ├── freezer.rs        # Dedicated background freeze loop worker
│   │       ├── icons.rs          # XDG/Steam/Windows PE .exe process icon resolver
│   │       ├── memory.rs         # OS-agnostic traits + Linux process_vm_readv/writev
│   │       ├── money_scan.rs     # 2-pass kinetic currency scanner, anti-noise scorer & spend detector
│   │       ├── process.rs        # /proc enumerator, VmRSS, UE5/Steam/Wine detection, SIGSTOP/CONT & YAMA
│   │       ├── scanner.rs        # Parallel Rayon scanner, coalesced Next Scan & Undo
│   │       └── types.rs          # ValueType, ScanType, ScanValue parsers & comparators
│   └── oxidescan-gui/            # Native eframe/egui frontend
│       └── src/
│           ├── main.rs           # Viewport & app entrypoint
│           ├── app.rs            # Application state, animations, async scan jobs & hotkeys
│           ├── config.rs         # Persistent session layout & settings (~/.config/oxidescan/config.ini)
│           ├── icon_cache.rs     # GPU texture cache (PNG/JPG/ICO/BMP/SVG/PE .exe)
│           ├── theme.rs          # Custom palette, vector icons & frameless resize grips
│           ├── i18n.rs           # English (default) & Italian localization
│           └── components/       # sidebar, process_picker, scan_controls,
│                                 # results_table, telemetry_plots, cheat_list
└── scripts/
    ├── install.sh                # Build & install to ~/.local/bin + desktop launcher
    └── uninstall.sh              # Clean removal script
```

## Installation

### Option 1 — Prebuilt Binary (Recommended, no Rust required)

Download the latest Linux `x86_64` archive from the **[Releases page](https://github.com/DDR-web/OxideScan/releases/latest)**:

```bash
# Download and extract the latest release
curl -fsSL https://github.com/DDR-web/OxideScan/releases/latest/download/oxidescan-linux-x86_64.tar.gz | tar -xz
cd oxidescan-linux-x86_64

# Run directly (portable):
./oxidescan

# Or install to ~/.local/bin + desktop app launcher:
./install.sh
```

> Built on Ubuntu 22.04 (`glibc 2.35`) for broad compatibility across Ubuntu 22.04/24.04, Debian 12+, Zorin OS, Linux Mint, Fedora, Arch, and SteamOS.

### Option 2 — Build from Source

#### Prerequisites (Linux)

- **Rust toolchain** (1.87+ / stable via [rustup.rs](https://rustup.rs))
- **System GUI libraries** (Debian / Ubuntu):

```bash
sudo apt-get update
sudo apt-get install -y \
  libx11-dev libxcb-render0-dev libxcb-shape0-dev libxcb-xfixes0-dev \
  libxkbcommon-dev libwayland-dev libgl1-mesa-dev libgtk-3-dev pkg-config
```

#### Quick Run

```bash
git clone https://github.com/DDR-web/OxideScan.git
cd OxideScan
cargo run --release
```

#### Desktop Installation (App Launcher + `~/.local/bin/oxidescan`)

```bash
./scripts/install.sh
```

To uninstall (works for both prebuilt and source installs):

```bash
./scripts/uninstall.sh
```

## Linux Memory Permissions (`YAMA ptrace_scope`)

By default, most Linux distributions enable YAMA `ptrace_scope = 1`, which restricts unprivileged applications from reading another process's memory.

To let OxideScan inspect processes **without running the GUI as root**, grant `CAP_SYS_PTRACE` to the binary once (re-run after rebuilding or updating the binary, since Linux clears file capabilities on overwrite):

```bash
sudo setcap cap_sys_ptrace+ep "$(which oxidescan)"
```

Alternatively, you can temporarily relax YAMA until the next reboot:

```bash
echo 0 | sudo tee /proc/sys/kernel/yama/ptrace_scope
```

You can check the live permission status directly from **Settings** inside OxideScan.

## Development & Testing

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

## Development Note

This project was designed and developed with the assistance of AI coding agents (used for code generation, refactoring, testing, and documentation), with architecture choices, verification on real Linux workloads, and final review directed by the repository author.

## License

Released under the [MIT License](LICENSE).
