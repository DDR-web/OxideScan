//! Modulo di enumerazione processi, rilevamento giochi Wine/Proton/Steam
//! e diagnostica permessi YAMA (`ptrace_scope`).

use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

use crate::error::Result;

const CAP_SYS_PTRACE_BIT: u64 = 1u64 << 19;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcessInfo {
    pub pid: u32,
    pub name: String,
    pub cmdline: String,
    pub uid: u32,
    /// Percorso reale di `/proc/[pid]/exe` (quando leggibile).
    pub exe_path: Option<String>,
    /// Eventuale `SteamAppId` / `SteamGameId` rilevato da `/proc/[pid]/environ`.
    pub steam_app_id: Option<String>,
    /// Percorso reale su disco dell'eseguibile `.exe` (per giochi/app Wine/Proton/Heroic/Lutris).
    pub wine_exe_path: Option<String>,
    /// Indica se il processo è un gioco rilevato (Steam/Proton/Wine `.exe`).
    pub is_game: bool,
    /// Indica se il processo appartiene all'utente corrente ed è verosimilmente un'app interattiva/utente.
    pub is_user_app: bool,
    /// Memoria fisica residente (`VmRSS` in byte letta da `/proc/[pid]/statm`) per distinguere il gioco reale dai launcher stub.
    pub rss_bytes: u64,
}

impl ProcessInfo {
    /// Etichetta formattata: `app [PID: 14083]`
    pub fn display_label(&self) -> String {
        format!("{} [PID: {}]", self.name, self.pid)
    }

    /// Indica se il processo è una shell o un tool da terminale noto (usato per l'icona di fallback).
    pub fn is_terminal_or_shell(&self) -> bool {
        let lower = self.name.to_ascii_lowercase();
        matches!(
            lower.as_str(),
            "bash"
                | "zsh"
                | "fish"
                | "sh"
                | "dash"
                | "tmux"
                | "screen"
                | "ssh"
                | "sshd"
                | "python"
                | "python3"
                | "node"
                | "cargo"
                | "rustc"
                | "git"
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PtraceScopeStatus {
    pub scope: u8,
    pub is_root: bool,
    pub has_cap_sys_ptrace: bool,
}

impl PtraceScopeStatus {
    pub fn can_inspect_other_processes(&self) -> bool {
        match self.scope {
            0 => true,
            1 | 2 => self.is_root || self.has_cap_sys_ptrace,
            _ => false,
        }
    }

    pub fn remediation_hint(&self) -> Option<String> {
        if self.can_inspect_other_processes() {
            return None;
        }

        match self.scope {
            1 | 2 => Some(format!(
                "Protezione kernel Linux attiva (YAMA ptrace_scope={}). \
                 Abilita l'accesso con: `sudo setcap cap_sys_ptrace+ep $(which oxidescan)` \
                 oppure: `echo 0 | sudo tee /proc/sys/kernel/yama/ptrace_scope`",
                self.scope
            )),
            _ => Some(
                "YAMA ptrace_scope=3 disabilita completamente l'ispezione memoria a livello kernel."
                    .to_string(),
            ),
        }
    }
}

/// Estrae il bit `CAP_SYS_PTRACE` (bit 19) dalla maschera esadecimale `CapEff` di `/proc/[pid]/status`.
pub fn parse_cap_eff_has_ptrace(proc_status: &str) -> bool {
    for line in proc_status.lines() {
        if let Some(rest) = line.strip_prefix("CapEff:") {
            if let Ok(mask) = u64::from_str_radix(rest.trim(), 16) {
                return (mask & CAP_SYS_PTRACE_BIT) != 0;
            }
        }
    }
    false
}

/// Verifica lo stato corrente di `/proc/sys/kernel/yama/ptrace_scope` e i privilegi del processo.
pub fn check_ptrace_scope() -> PtraceScopeStatus {
    let scope = fs::read_to_string("/proc/sys/kernel/yama/ptrace_scope")
        .ok()
        .and_then(|s| s.trim().parse::<u8>().ok())
        .unwrap_or(0);

    #[cfg(target_os = "linux")]
    let is_root = unsafe { libc::geteuid() == 0 };
    #[cfg(not(target_os = "linux"))]
    let is_root = false;

    let has_cap_sys_ptrace = fs::read_to_string("/proc/self/status")
        .map(|s| parse_cap_eff_has_ptrace(&s))
        .unwrap_or(false);

    PtraceScopeStatus {
        scope,
        is_root,
        has_cap_sys_ptrace,
    }
}

#[derive(Debug, Default)]
struct ProcEnvMetadata {
    steam_app_id: Option<String>,
    wine_prefix: Option<String>,
    has_display: bool,
}

fn parse_environ_bytes(raw: &[u8]) -> ProcEnvMetadata {
    let mut meta = ProcEnvMetadata::default();
    for entry in raw.split(|&b| b == 0) {
        let Ok(s) = std::str::from_utf8(entry) else {
            continue;
        };
        if let Some((k, v)) = s.split_once('=') {
            match k {
                "SteamAppId" | "SteamGameId" => {
                    let trimmed = v.trim();
                    if !trimmed.is_empty()
                        && trimmed != "0"
                        && trimmed.chars().all(|c| c.is_ascii_digit())
                        && meta.steam_app_id.is_none()
                    {
                        meta.steam_app_id = Some(trimmed.to_string());
                    }
                }
                "WINEPREFIX" if !v.trim().is_empty() => {
                    meta.wine_prefix = Some(v.trim().to_string());
                }
                "DISPLAY" | "WAYLAND_DISPLAY" if !v.trim().is_empty() => {
                    meta.has_display = true;
                }
                _ => {}
            }
        }
    }
    meta
}

fn is_wine_system_exe(name_lower: &str) -> bool {
    matches!(
        name_lower,
        "wineserver"
            | "services.exe"
            | "winedevice.exe"
            | "plugplay.exe"
            | "svchost.exe"
            | "rpcss.exe"
            | "explorer.exe"
            | "conhost.exe"
            | "tabtip.exe"
            | "start.exe"
            | "wineboot.exe"
            | "winemenubuilder.exe"
            | "steamwebhelper.exe"
            | "gameoverlayui.exe"
            | "crashhandler.exe"
            | "crashhandler64.exe"
            | "steamerrorreporter.exe"
            | "steamerrorreporter64.exe"
            | "proton"
    )
}

fn is_game_launcher_wrapper(name_lower: &str) -> bool {
    name_lower.starts_with("pressure-vessel")
        || name_lower.starts_with("srt-")
        || name_lower.starts_with("python")
        || matches!(
            name_lower,
            "gamemoderun"
                | "bwrap"
                | "reaper"
                | "steam-launch-wrapper"
                | "proton"
                | "umu-run"
                | "mangohud"
                | "gamescope"
                | "sh"
                | "bash"
                | "dash"
                | "env"
        )
}

fn is_background_system_daemon(name_lower: &str) -> bool {
    name_lower.starts_with("systemd")
        || name_lower.starts_with("gvfs")
        || name_lower.starts_with("xdg-")
        || name_lower.starts_with("gsd-")
        || name_lower.starts_with("at-spi")
        || name_lower.starts_with("ibus")
        || name_lower.starts_with("evolution-")
        || name_lower.starts_with("goa-")
        || name_lower.starts_with("tracker-")
        || name_lower.starts_with("gnome-session")
        || name_lower.starts_with("pipewire")
        || name_lower.starts_with("wireplumber")
        || name_lower.starts_with("dbus")
        || name_lower.starts_with("kworker")
        || matches!(
            name_lower,
            "gnome-shell"
                | "mutter-x11-frames"
                | "xwayland"
                | "pulseaudio"
                | "dconf-service"
                | "ssh-agent"
                | "gpg-agent"
                | "keyboxd"
                | "gcr-ssh-agent"
                | "gnome-keyring-daemon"
                | "obexd"
                | "rtkit-daemon"
                | "upowerd"
                | "udisksd"
                | "polkitd"
                | "avahi-daemon"
                | "wpa_supplicant"
                | "networkmanager"
                | "snapd"
                | "cupsd"
                | "cron"
                | "rsyslogd"
                | "agetty"
                | "login"
        )
}

/// Risolve un eventuale percorso `.exe` Windows (es. `Z:\home\...\game.exe` o `C:\Games\game.exe`)
/// in un percorso POSIX esistente su Linux usando `WINEPREFIX`.
pub fn resolve_wine_exe_path(parts: &[&str], wine_prefix: Option<&str>) -> Option<String> {
    for &part in parts {
        let trimmed = part.trim().trim_matches('"');
        if !trimmed.to_ascii_lowercase().ends_with(".exe") {
            continue;
        }

        let base_lower = trimmed
            .rsplit(['/', '\\'])
            .next()
            .unwrap_or(trimmed)
            .to_ascii_lowercase();
        if is_wine_system_exe(&base_lower) {
            continue;
        }

        // Caso 1: percorso POSIX diretto (es. /home/.../Game.exe)
        if trimmed.starts_with('/') {
            let p = Path::new(trimmed);
            if p.is_file() {
                return Some(trimmed.to_string());
            }
        }

        // Caso 2: percorso Wine Z:\... -> /...
        let bytes = trimmed.as_bytes();
        if bytes.len() > 3 && bytes[1] == b':' && (bytes[2] == b'\\' || bytes[2] == b'/') {
            let drive = (bytes[0] as char).to_ascii_lowercase();
            let rest = trimmed[3..].replace('\\', "/");
            if drive == 'z' {
                let candidate = PathBuf::from("/").join(&rest);
                if candidate.is_file() {
                    return Some(candidate.to_string_lossy().into_owned());
                }
            } else if let Some(prefix) = wine_prefix {
                let candidate = if drive == 'c' {
                    Path::new(prefix).join("drive_c").join(&rest)
                } else {
                    Path::new(prefix)
                        .join("dosdevices")
                        .join(format!("{}:", drive))
                        .join(&rest)
                };
                if candidate.is_file() {
                    return Some(candidate.to_string_lossy().into_owned());
                }
            }
        }
    }
    None
}

/// Enumera tutti i processi user-space attivi su Linux leggendo `/proc`.
pub fn list_processes() -> Result<Vec<ProcessInfo>> {
    let mut processes = Vec::with_capacity(256);

    #[cfg(target_os = "linux")]
    let my_uid = unsafe { libc::geteuid() };
    #[cfg(not(target_os = "linux"))]
    let my_uid = 0u32;

    for entry in fs::read_dir("/proc")? {
        let entry = match entry {
            Ok(e) => e,
            Err(_) => continue,
        };

        let file_name = entry.file_name();
        let pid_str = match file_name.to_str() {
            Some(s) => s,
            None => continue,
        };

        let pid: u32 = match pid_str.parse() {
            Ok(p) => p,
            Err(_) => continue,
        };

        let proc_dir = entry.path();
        let cmdline_raw = match fs::read(proc_dir.join("cmdline")) {
            Ok(bytes) => bytes,
            Err(_) => continue,
        };

        // Scarta i kernel thread (che hanno /proc/[pid]/cmdline vuoto)
        if cmdline_raw.is_empty() {
            continue;
        }

        let parts: Vec<&str> = cmdline_raw
            .split(|&b| b == 0)
            .filter_map(|slice| {
                if slice.is_empty() {
                    None
                } else {
                    std::str::from_utf8(slice).ok()
                }
            })
            .collect();

        let cmdline = parts.join(" ");
        let comm = fs::read_to_string(proc_dir.join("comm"))
            .map(|s| s.trim().to_string())
            .unwrap_or_default();

        // /proc/[pid]/comm è limitato a 15 caratteri su Linux (TASK_COMM_LEN - 1).
        // Se argv[0] fornisce il nome completo dell'eseguibile (es. "game_engine.exe"), usiamolo.
        let name = resolve_process_name(&comm, parts.first().copied());
        let name_lower = name.to_ascii_lowercase();

        let uid = fs::metadata(&proc_dir).map(|m| m.uid()).unwrap_or(0);
        let exe_path = fs::read_link(proc_dir.join("exe"))
            .ok()
            .map(|p| p.to_string_lossy().into_owned());

        let env_meta = if uid == my_uid {
            fs::read(proc_dir.join("environ"))
                .map(|raw| parse_environ_bytes(&raw))
                .unwrap_or_default()
        } else {
            ProcEnvMetadata::default()
        };

        let is_wrapper = is_game_launcher_wrapper(&name_lower);
        let wine_exe_path = if is_wrapper {
            None
        } else {
            resolve_wine_exe_path(&parts, env_meta.wine_prefix.as_deref())
        };
        let steam_app_id = if is_wrapper {
            None
        } else {
            env_meta.steam_app_id
        };
        let is_wine_game = !is_wrapper
            && ((name_lower.ends_with(".exe") && !is_wine_system_exe(&name_lower))
                || wine_exe_path.is_some());
        let is_game = steam_app_id.is_some() || is_wine_game;

        let is_user_app = uid == my_uid
            && !is_wrapper
            && !is_background_system_daemon(&name_lower)
            && !is_wine_system_exe(&name_lower)
            && (is_game || env_meta.has_display);

        let rss_bytes = read_process_rss_bytes(&proc_dir);

        processes.push(ProcessInfo {
            pid,
            name,
            cmdline,
            uid,
            exe_path,
            steam_app_id,
            wine_exe_path,
            is_game,
            is_user_app,
            rss_bytes,
        });
    }

    processes.sort_by_key(|p| p.pid);
    Ok(processes)
}

fn read_process_rss_bytes(proc_dir: &Path) -> u64 {
    let Ok(statm) = fs::read_to_string(proc_dir.join("statm")) else {
        return 0;
    };
    let resident_pages = statm
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or(0);
    #[cfg(target_os = "linux")]
    let page_size = unsafe { libc::sysconf(libc::_SC_PAGESIZE).max(4096) as u64 };
    #[cfg(not(target_os = "linux"))]
    let page_size = 4096u64;
    resident_pages.saturating_mul(page_size)
}

fn resolve_process_name(comm: &str, argv0: Option<&str>) -> String {
    if let Some(arg0) = argv0 {
        // Supporta sia percorsi POSIX (/) che Wine/Proton (\)
        let base = arg0.rsplit(['/', '\\']).next().unwrap_or(arg0).trim();
        let is_win_exe = base.to_ascii_lowercase().ends_with(".exe");
        // Nei giochi Unreal Engine / Unity sotto Proton/Wine il thread principale viene spesso
        // rinominato in `GameThread` o `MainThread`: in quel caso preferiamo SEMPRE il vero nome `.exe`!
        if !base.is_empty() && (is_win_exe || comm.is_empty() || base.starts_with(comm)) {
            return base.to_string();
        }
    }
    if !comm.is_empty() {
        return comm.to_string();
    }
    argv0
        .and_then(|a| Path::new(a).file_name()?.to_str())
        .unwrap_or("unknown")
        .to_string()
}

/// Filtra i processi in tempo reale per nome eseguibile, linea di comando o PID.
pub fn filter_processes(processes: &[ProcessInfo], query: &str) -> Vec<ProcessInfo> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return processes.to_vec();
    }

    processes
        .iter()
        .filter(|p| {
            p.name.to_lowercase().contains(&q)
                || p.pid.to_string().contains(&q)
                || p.cmdline.to_lowercase().contains(&q)
                || p.steam_app_id
                    .as_deref()
                    .is_some_and(|id| id.to_lowercase().contains(&q))
        })
        .cloned()
        .collect()
}

/// Sospende temporaneamente un processo Linux (`SIGSTOP`) per congelare valori troppo veloci.
pub fn pause_process(pid: u32) -> Result<()> {
    #[cfg(target_os = "linux")]
    {
        use nix::errno::Errno;
        use nix::sys::signal::{kill, Signal};
        use nix::unistd::Pid;

        kill(Pid::from_raw(pid as i32), Signal::SIGSTOP).map_err(|errno| match errno {
            Errno::ESRCH => crate::error::CoreError::ProcessNotFound(pid),
            Errno::EPERM => crate::error::CoreError::PermissionDenied {
                pid,
                ptrace_scope: check_ptrace_scope().scope,
            },
            other => crate::error::CoreError::Io(std::io::Error::from_raw_os_error(other as i32)),
        })
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = pid;
        Err(crate::error::CoreError::InvalidScanOperation(
            "Process pause is only supported on Linux".to_string(),
        ))
    }
}

/// Riprende un processo Linux precedentemente sospeso (`SIGCONT`).
pub fn resume_process(pid: u32) -> Result<()> {
    #[cfg(target_os = "linux")]
    {
        use nix::errno::Errno;
        use nix::sys::signal::{kill, Signal};
        use nix::unistd::Pid;

        kill(Pid::from_raw(pid as i32), Signal::SIGCONT).map_err(|errno| match errno {
            Errno::ESRCH => crate::error::CoreError::ProcessNotFound(pid),
            Errno::EPERM => crate::error::CoreError::PermissionDenied {
                pid,
                ptrace_scope: check_ptrace_scope().scope,
            },
            other => crate::error::CoreError::Io(std::io::Error::from_raw_os_error(other as i32)),
        })
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = pid;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_cap_sys_ptrace_bit_from_proc_status() {
        // CAP_SYS_PTRACE è il bit 19 (1 << 19 = 0x00080000)
        let status_with_cap = "Name:\toxidescan\nCapInh:\t0000000000000000\nCapPrm:\t0000000000080000\nCapEff:\t0000000000080000\n";
        let status_without_cap = "Name:\toxidescan\nCapEff:\t0000000000000000\n";

        assert!(parse_cap_eff_has_ptrace(status_with_cap));
        assert!(!parse_cap_eff_has_ptrace(status_without_cap));
    }

    #[test]
    fn ptrace_scope_remediation_suggests_setcap_when_restricted() {
        let restricted = PtraceScopeStatus {
            scope: 1,
            is_root: false,
            has_cap_sys_ptrace: false,
        };
        assert!(!restricted.can_inspect_other_processes());
        let hint = restricted.remediation_hint().expect("should provide hint");
        assert!(hint.contains("setcap cap_sys_ptrace+ep"));

        let with_cap = PtraceScopeStatus {
            scope: 1,
            is_root: false,
            has_cap_sys_ptrace: true,
        };
        assert!(with_cap.can_inspect_other_processes());
        assert!(with_cap.remediation_hint().is_none());
    }

    #[test]
    fn lists_current_process_in_proc_enumeration() {
        let current_pid = std::process::id();
        let procs = list_processes().expect("list_processes should succeed on Linux");
        assert!(
            procs.iter().any(|p| p.pid == current_pid),
            "current process PID {} should be present in process list",
            current_pid
        );
    }

    #[test]
    fn parses_steam_app_id_and_wineprefix_from_environ() {
        let raw = b"DISPLAY=:0\0SteamAppId=1091500\0WINEPREFIX=/home/user/.wine\0";
        let meta = parse_environ_bytes(raw);
        assert_eq!(meta.steam_app_id.as_deref(), Some("1091500"));
        assert_eq!(meta.wine_prefix.as_deref(), Some("/home/user/.wine"));
        assert!(meta.has_display);
    }

    #[test]
    fn launcher_wrappers_are_not_misclassified_as_games() {
        assert!(is_game_launcher_wrapper("gamemoderun"));
        assert!(is_game_launcher_wrapper("pressure-vessel-wrap"));
        assert!(is_game_launcher_wrapper("python3"));
        assert!(!is_game_launcher_wrapper("pcbs2.exe"));
    }

    #[test]
    fn resolves_unreal_gamethread_to_real_exe_name() {
        assert_eq!(
            resolve_process_name(
                "GameThread",
                Some(
                    r"S:\steamapps\common\DataCenter Tycoon\AITycoon\Binaries\Win64\AITycoon-Win64-Shipping.exe"
                )
            ),
            "AITycoon-Win64-Shipping.exe"
        );
    }

    #[test]
    fn filters_processes_by_name_or_pid_case_insensitively() {
        let sample = vec![
            ProcessInfo {
                pid: 14083,
                name: "game_engine.exe".into(),
                cmdline: "/games/game_engine.exe".into(),
                uid: 1000,
                exe_path: None,
                steam_app_id: Some("12345".into()),
                wine_exe_path: None,
                is_game: true,
                is_user_app: true,
                rss_bytes: 900 * 1024 * 1024,
            },
            ProcessInfo {
                pid: 4210,
                name: "firefox".into(),
                cmdline: "/usr/lib/firefox/firefox".into(),
                uid: 1000,
                exe_path: Some("/usr/lib/firefox/firefox".into()),
                steam_app_id: None,
                wine_exe_path: None,
                is_game: false,
                is_user_app: true,
                rss_bytes: 400 * 1024 * 1024,
            },
        ];

        let by_name = filter_processes(&sample, "GAME_ENG");
        assert_eq!(by_name.len(), 1);
        assert_eq!(by_name[0].pid, 14083);

        let by_pid = filter_processes(&sample, "4210");
        assert_eq!(by_pid.len(), 1);
        assert_eq!(by_pid[0].name, "firefox");
    }
}
