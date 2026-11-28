//! Risoluzione icone reali dei processi e dei giochi su Linux:
//! - File `.desktop` XDG (applicazioni native, Flatpak, Snap) + temi icone (`hicolor`, `pixmaps`, ecc.)
//! - Cache icone Steam (`librarycache` e `steam_icon_<appid>`)
//! - Estrazione diretta delle icone incorporate dai file Windows `.exe` (PE32/PE32+ `.rsrc` `RT_GROUP_ICON`/`RT_ICON`)
//!   per giochi eseguiti tramite Wine/Proton/Lutris/Heroic, come Cheat Engine su Windows.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use crate::process::ProcessInfo;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum IconSource {
    /// File immagine su disco (`.png`, `.jpg`, `.jpeg`, `.svg`, `.ico`, `.bmp`).
    ImageFile(PathBuf),
    /// Eseguibile Windows `.exe` da cui estrarre l'icona PE incorporata (`RT_GROUP_ICON` / `RT_ICON`).
    WindowsPeExe(PathBuf),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ResolvedProcessMeta {
    pub display_name: Option<String>,
    pub icon: Option<IconSource>,
    pub is_game: bool,
    pub is_desktop_app: bool,
}

#[derive(Debug, Clone)]
struct DesktopAppEntry {
    name: String,
    icon_field: Option<String>,
    is_game: bool,
}

/// Indice in memoria delle applicazioni desktop XDG e dei percorsi icone del sistema.
#[derive(Debug, Default)]
pub struct DesktopIconIndex {
    by_exec: HashMap<String, DesktopAppEntry>,
    by_wm_class: HashMap<String, DesktopAppEntry>,
    by_steam_id: HashMap<String, DesktopAppEntry>,
    by_name: HashMap<String, DesktopAppEntry>,
    icon_search_roots: Vec<PathBuf>,
    steam_roots: Vec<PathBuf>,
    resolved_icon_cache: HashMap<String, Option<PathBuf>>,
}

impl DesktopIconIndex {
    /// Costruisce l'indice scansionando le directory standard XDG (`.desktop`, Flatpak, Snap, Steam).
    pub fn build() -> Self {
        let mut idx = Self::default();
        let home = std::env::var_os("HOME").map(PathBuf::from);

        // Directory standard dei file .desktop (in ordine di priorità: sistema prima, utente sovrascrive)
        let mut desktop_dirs: Vec<PathBuf> = vec![
            PathBuf::from("/usr/share/applications"),
            PathBuf::from("/usr/local/share/applications"),
            PathBuf::from("/var/lib/flatpak/exports/share/applications"),
            PathBuf::from("/var/lib/snapd/desktop/applications"),
        ];
        if let Some(ref h) = home {
            desktop_dirs.push(h.join(".local/share/flatpak/exports/share/applications"));
            desktop_dirs.push(h.join(".local/share/applications"));
        }

        for dir in &desktop_dirs {
            idx.scan_desktop_dir(dir);
        }

        // Directory di ricerca icone (utente e Flatpak prima, poi sistema)
        if let Some(ref h) = home {
            idx.icon_search_roots.push(h.join(".local/share/icons"));
            idx.icon_search_roots.push(h.join(".local/share/pixmaps"));
            idx.icon_search_roots
                .push(h.join(".local/share/flatpak/exports/share/icons"));
        }
        idx.icon_search_roots
            .push(PathBuf::from("/var/lib/flatpak/exports/share/icons"));
        idx.icon_search_roots
            .push(PathBuf::from("/usr/local/share/icons"));
        idx.icon_search_roots
            .push(PathBuf::from("/usr/share/icons"));
        idx.icon_search_roots
            .push(PathBuf::from("/usr/share/pixmaps"));

        // Percorsi Steam nativi e Flatpak per le icone in appcache/librarycache
        if let Some(ref h) = home {
            for candidate in [
                h.join(".local/share/Steam"),
                h.join(".steam/steam"),
                h.join(".var/app/com.valvesoftware.Steam/.local/share/Steam"),
            ] {
                if candidate.is_dir() && !idx.steam_roots.contains(&candidate) {
                    idx.steam_roots.push(candidate);
                }
            }
        }

        idx
    }

    fn scan_desktop_dir(&mut self, dir: &Path) {
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("desktop") {
                continue;
            }
            if let Ok(content) = fs::read_to_string(&path) {
                self.index_desktop_content(&path, &content);
            }
        }
    }

    pub fn index_desktop_content(&mut self, path: &Path, content: &str) {
        let mut in_main_section = false;
        let mut name: Option<String> = None;
        let mut exec: Option<String> = None;
        let mut icon: Option<String> = None;
        let mut wm_class: Option<String> = None;
        let mut categories = String::new();
        let mut no_display = false;
        let mut entry_type: Option<String> = None;

        for raw_line in content.lines() {
            let line = raw_line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if line.starts_with('[') && line.ends_with(']') {
                in_main_section = line == "[Desktop Entry]";
                continue;
            }
            if !in_main_section {
                continue;
            }
            let Some((k, v)) = line.split_once('=') else {
                continue;
            };
            let v = v.trim();
            match k.trim() {
                "Type" => entry_type = Some(v.to_string()),
                "Name" if name.is_none() => name = Some(v.to_string()),
                "Exec" => exec = Some(v.to_string()),
                "Icon" => {
                    if !v.is_empty() {
                        icon = Some(v.to_string());
                    }
                }
                "StartupWMClass" => {
                    if !v.is_empty() {
                        wm_class = Some(v.to_string());
                    }
                }
                "Categories" => categories = v.to_ascii_lowercase(),
                "NoDisplay" => no_display = v.eq_ignore_ascii_case("true"),
                _ => {}
            }
        }

        if entry_type.as_deref() != Some("Application") || no_display {
            return;
        }
        let Some(app_name) = name else {
            return;
        };

        let is_game = categories.split(';').any(|c| c == "game")
            || exec
                .as_deref()
                .is_some_and(|e| e.contains("steam://rungameid/"));

        let app_entry = DesktopAppEntry {
            name: app_name.clone(),
            icon_field: icon.clone(),
            is_game,
        };

        // Indicizza per Steam AppID se presente (es. steam://rungameid/1091500 o steam_icon_1091500)
        if let Some(ref e) = exec {
            if let Some(app_id) = extract_steam_id_from_exec(e) {
                self.by_steam_id.insert(app_id, app_entry.clone());
            }
            for token in extract_exec_keys(e) {
                self.by_exec.insert(token, app_entry.clone());
            }
        }
        if let Some(ref ic) = icon {
            if let Some(rest) = ic.strip_prefix("steam_icon_") {
                if rest.chars().all(|c| c.is_ascii_digit()) && !rest.is_empty() {
                    self.by_steam_id.insert(rest.to_string(), app_entry.clone());
                }
            }
        }
        if let Some(ref wmc) = wm_class {
            self.by_wm_class
                .insert(wmc.to_ascii_lowercase(), app_entry.clone());
        }
        if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
            let stem_lower = stem.to_ascii_lowercase();
            self.by_wm_class
                .entry(stem_lower.clone())
                .or_insert_with(|| app_entry.clone());
            if let Some(last_seg) = stem_lower.rsplit('.').next() {
                if last_seg.len() >= 3 {
                    self.by_wm_class
                        .entry(last_seg.to_string())
                        .or_insert_with(|| app_entry.clone());
                }
            }
        }
        self.by_name
            .insert(app_name.to_ascii_lowercase(), app_entry);
    }

    /// Risolve nome leggibile, categoria gioco/app e icona reale per un processo Linux.
    pub fn resolve_process(&mut self, proc: &ProcessInfo) -> ResolvedProcessMeta {
        // 1. Priorità massima: gioco Steam/Proton tramite SteamAppId
        if let Some(ref app_id) = proc.steam_app_id {
            let desktop_hit = self.by_steam_id.get(app_id).cloned();
            let steam_icon = self
                .find_steam_game_icon(app_id)
                .map(IconSource::ImageFile)
                .or_else(|| {
                    desktop_hit
                        .as_ref()
                        .and_then(|d| d.icon_field.as_deref())
                        .and_then(|ic| self.resolve_icon_name(ic))
                        .map(IconSource::ImageFile)
                })
                .or_else(|| {
                    proc.wine_exe_path
                        .as_ref()
                        .map(|p| IconSource::WindowsPeExe(PathBuf::from(p)))
                });

            return ResolvedProcessMeta {
                display_name: desktop_hit.map(|d| d.name),
                icon: steam_icon,
                is_game: true,
                is_desktop_app: true,
            };
        }

        // 2. Giochi/App Windows `.exe` tramite Wine / Proton / Heroic / Lutris
        if let Some(ref exe_str) = proc.wine_exe_path {
            let stem = Path::new(exe_str)
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or(&proc.name)
                .to_ascii_lowercase();

            let desktop_hit = self
                .by_exec
                .get(&stem)
                .or_else(|| self.by_wm_class.get(&stem))
                .or_else(|| self.by_name.get(&stem))
                .cloned();

            let icon = desktop_hit
                .as_ref()
                .and_then(|d| d.icon_field.as_deref())
                .and_then(|ic| self.resolve_icon_name(ic))
                .map(IconSource::ImageFile)
                .or_else(|| Some(IconSource::WindowsPeExe(PathBuf::from(exe_str))));

            return ResolvedProcessMeta {
                display_name: desktop_hit.map(|d| d.name),
                icon,
                is_game: true,
                is_desktop_app: true,
            };
        }

        // 3. Applicazioni Linux native, Flatpak, Snap
        let mut candidate_keys: Vec<String> = Vec::with_capacity(6);
        let name_lower = proc.name.to_ascii_lowercase();
        candidate_keys.push(name_lower.clone());
        if let Some(stripped) = name_lower
            .strip_suffix("-bin")
            .or_else(|| name_lower.strip_suffix(".bin"))
            .or_else(|| name_lower.strip_suffix(".exe"))
        {
            candidate_keys.push(stripped.to_string());
        }
        if let Some(ref exe) = proc.exe_path {
            if let Some(base) = Path::new(exe).file_name().and_then(|s| s.to_str()) {
                let base_l = base.to_ascii_lowercase();
                if !candidate_keys.contains(&base_l) {
                    candidate_keys.push(base_l);
                }
            }
            // Estrae il nome app da percorsi tipo /opt/<app>/..., /snap/<app>/..., /usr/lib/<app>/...
            for parent_prefix in ["/opt/", "/snap/", "/usr/lib/", "/usr/share/"] {
                if let Some(rest) = exe.strip_prefix(parent_prefix) {
                    if let Some(seg) = rest.split('/').next() {
                        let seg_l = seg.to_ascii_lowercase();
                        if seg_l.len() >= 3 && !candidate_keys.contains(&seg_l) {
                            candidate_keys.push(seg_l);
                        }
                    }
                }
            }
        }
        // Estrae eventuali ID Flatpak da cmdline
        for tok in proc.cmdline.split_whitespace() {
            if let Some(id) = tok.strip_prefix("--app-id=") {
                candidate_keys.push(id.to_ascii_lowercase());
            }
        }

        let mut matched_entry: Option<DesktopAppEntry> = None;
        for key in &candidate_keys {
            if let Some(e) = self
                .by_exec
                .get(key)
                .or_else(|| self.by_wm_class.get(key))
                .or_else(|| self.by_name.get(key))
            {
                matched_entry = Some(e.clone());
                break;
            }
        }

        if let Some(entry) = matched_entry {
            let icon = entry
                .icon_field
                .as_deref()
                .and_then(|ic| self.resolve_icon_name(ic))
                .map(IconSource::ImageFile);
            return ResolvedProcessMeta {
                display_name: Some(entry.name),
                icon,
                is_game: proc.is_game || entry.is_game,
                is_desktop_app: true,
            };
        }

        // Fallback diretto per nome icona (es. "firefox", "discord", "steam")
        for key in &candidate_keys {
            if key.len() >= 3 {
                if let Some(icon_path) = self.resolve_icon_name(key) {
                    return ResolvedProcessMeta {
                        display_name: None,
                        icon: Some(IconSource::ImageFile(icon_path)),
                        is_game: proc.is_game,
                        is_desktop_app: true,
                    };
                }
            }
        }

        ResolvedProcessMeta {
            display_name: None,
            icon: None,
            is_game: proc.is_game,
            is_desktop_app: false,
        }
    }

    fn find_steam_game_icon(&mut self, app_id: &str) -> Option<PathBuf> {
        let icon_key = format!("steam_icon_{}", app_id);
        if let Some(p) = self.resolve_icon_name(&icon_key) {
            return Some(p);
        }

        for root in &self.steam_roots {
            let cache_dir = root.join("appcache/librarycache");
            for file_name in [
                format!("{}_icon.jpg", app_id),
                format!("{}_icon.png", app_id),
                format!("{}_logo.png", app_id),
                format!("{}_header.jpg", app_id),
            ] {
                let candidate = cache_dir.join(file_name);
                if candidate.is_file() {
                    return Some(candidate);
                }
            }

            // Steam 2024+ salva le immagini anche in sottocartelle `librarycache/<appid>/`
            let app_subdir = cache_dir.join(app_id);
            if let Ok(entries) = fs::read_dir(&app_subdir) {
                let mut best_small: Option<(u64, PathBuf)> = None;
                for entry in entries.flatten() {
                    let p = entry.path();
                    let Some(ext) = p.extension().and_then(|e| e.to_str()) else {
                        continue;
                    };
                    if !matches!(ext.to_ascii_lowercase().as_str(), "png" | "jpg" | "jpeg") {
                        continue;
                    }
                    let fname = p
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or_default()
                        .to_ascii_lowercase();
                    if fname.contains("icon") {
                        return Some(p);
                    }
                    // Le icone quadrate Steam sono in genere file piccoli (< 80 KB) rispetto a hero/capsule
                    if let Ok(meta) = entry.metadata() {
                        let sz = meta.len();
                        if (1024..=80_000).contains(&sz)
                            && best_small.as_ref().is_none_or(|(best_sz, _)| sz < *best_sz)
                        {
                            best_small = Some((sz, p));
                        }
                    }
                }
                if let Some((_, p)) = best_small {
                    return Some(p);
                }
            }
        }
        None
    }

    fn resolve_icon_name(&mut self, icon_name: &str) -> Option<PathBuf> {
        let trimmed = icon_name.trim();
        if trimmed.is_empty() {
            return None;
        }
        if let Some(cached) = self.resolved_icon_cache.get(trimmed) {
            return cached.clone();
        }

        let found = self.lookup_icon_uncached(trimmed);
        self.resolved_icon_cache
            .insert(trimmed.to_string(), found.clone());
        found
    }

    fn lookup_icon_uncached(&self, icon_name: &str) -> Option<PathBuf> {
        let direct = Path::new(icon_name);
        if direct.is_absolute() && direct.is_file() {
            return Some(direct.to_path_buf());
        }

        let exts = ["png", "svg", "jpg", "jpeg", "ico"];
        let sizes = [
            "256x256", "128x128", "96x96", "64x64", "48x48", "32x32", "scalable",
        ];
        let themes = [
            "hicolor",
            "Zorin",
            "Papirus",
            "Adwaita",
            "Yaru",
            "breeze",
            "elementary",
        ];

        for root in &self.icon_search_roots {
            if !root.is_dir() {
                continue;
            }

            // 1. File diretto dentro root (es. ~/.local/share/icons/foo.png o /usr/share/pixmaps/foo.png)
            for ext in exts {
                let p = root.join(format!("{}.{}", icon_name, ext));
                if p.is_file() {
                    return Some(p);
                }
            }

            // 2. Temi standard XDG (hicolor, Zorin, Papirus, Adwaita...)
            for theme in themes {
                let theme_dir = root.join(theme);
                if !theme_dir.is_dir() {
                    continue;
                }
                for size in sizes {
                    for category in ["apps", "games", "categories", "mimetypes"] {
                        let cat_dir = theme_dir.join(size).join(category);
                        if !cat_dir.is_dir() {
                            continue;
                        }
                        for ext in exts {
                            let candidate = cat_dir.join(format!("{}.{}", icon_name, ext));
                            if candidate.is_file() {
                                return Some(candidate);
                            }
                        }
                    }
                }
            }
        }

        None
    }
}

fn extract_steam_id_from_exec(exec: &str) -> Option<String> {
    let marker = "steam://rungameid/";
    let idx = exec.find(marker)?;
    let rest = &exec[idx + marker.len()..];
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    if digits.is_empty() {
        None
    } else {
        Some(digits)
    }
}

fn extract_exec_keys(exec: &str) -> Vec<String> {
    let mut keys = Vec::new();
    let tokens: Vec<&str> = exec.split_whitespace().collect();
    let mut i = 0usize;

    while i < tokens.len() {
        let tok = tokens[i].trim_matches('"').trim_matches('\'');
        // Salta wrapper comuni e variabili d'ambiente (es. `env FOO=1 flatpak run com.foo.Bar`)
        if tok == "env" || tok.contains('=') || tok.starts_with('%') {
            i += 1;
            continue;
        }
        if tok.ends_with("flatpak") || tok == "flatpak" {
            // Cerca l'argomento AppID dopo `flatpak run`
            for &sub in &tokens[i + 1..] {
                let s = sub.trim_matches('"');
                if !s.starts_with('-') && s != "run" && s.contains('.') {
                    let sl = s.to_ascii_lowercase();
                    keys.push(sl.clone());
                    if let Some(last) = sl.rsplit('.').next() {
                        if last.len() >= 3 {
                            keys.push(last.to_string());
                        }
                    }
                    break;
                }
            }
            break;
        }

        let base = tok
            .rsplit(['/', '\\'])
            .next()
            .unwrap_or(tok)
            .to_ascii_lowercase();
        if !base.is_empty() && !matches!(base.as_str(), "sh" | "bash" | "python3" | "wine") {
            keys.push(base.clone());
            if let Some(stripped) = base
                .strip_suffix(".sh")
                .or_else(|| base.strip_suffix("-bin"))
                .or_else(|| base.strip_suffix(".exe"))
            {
                if stripped.len() >= 2 {
                    keys.push(stripped.to_string());
                }
            }
        }
        break;
    }

    keys
}

// ============================================================================
// Estrattore puro Rust per icone Windows PE32/PE32+ (.exe RT_GROUP_ICON/RT_ICON)
// ============================================================================

const RT_ICON: u32 = 3;
const RT_GROUP_ICON: u32 = 14;
const PNG_MAGIC: &[u8; 8] = b"\x89PNG\r\n\x1a\n";

#[derive(Debug, Clone, Copy)]
struct PeSection {
    virtual_address: u32,
    virtual_size: u32,
    raw_offset: u32,
    raw_size: u32,
}

fn read_u16_le(data: &[u8], off: usize) -> Option<u16> {
    let arr: [u8; 2] = data.get(off..off + 2)?.try_into().ok()?;
    Some(u16::from_le_bytes(arr))
}

fn read_u32_le(data: &[u8], off: usize) -> Option<u32> {
    let arr: [u8; 4] = data.get(off..off + 4)?.try_into().ok()?;
    Some(u32::from_le_bytes(arr))
}

fn rva_to_offset(rva: u32, sections: &[PeSection]) -> Option<usize> {
    for sec in sections {
        let span = sec.virtual_size.max(sec.raw_size);
        if rva >= sec.virtual_address && rva < sec.virtual_address.saturating_add(span) {
            let delta = rva - sec.virtual_address;
            if delta < sec.raw_size {
                return Some((sec.raw_offset + delta) as usize);
            }
        }
    }
    None
}

/// Estrae l'icona migliore (PNG o ICO ricostruito da DIB) dalle risorse `.rsrc` di un eseguibile Windows `.exe`.
pub fn extract_pe_icon_bytes(path: &Path) -> Option<Vec<u8>> {
    // Limita la lettura massima di sicurezza a 128 MB per evitare di caricare binari enormi in RAM;
    // se il file è più grande, leggiamo solo header + sezione `.rsrc`!
    let meta = fs::metadata(path).ok()?;
    if meta.len() < 128 {
        return None;
    }

    if meta.len() <= 32 * 1024 * 1024 {
        let bytes = fs::read(path).ok()?;
        return extract_pe_icon_from_slice(&bytes);
    }

    // Per eseguibili di giochi molto grandi (>32 MB, es. Unreal/Unity): leggi solo header PE + sezione .rsrc via seek
    use std::io::{Read, Seek, SeekFrom};
    let mut file = fs::File::open(path).ok()?;
    let mut header_buf = vec![0u8; 64 * 1024];
    let n = file.read(&mut header_buf).ok()?;
    header_buf.truncate(n);

    let (rsrc_rva, sections) = parse_pe_rsrc_header(&header_buf)?;
    let rsrc_sec = sections.iter().find(|sec| {
        let span = sec.virtual_size.max(sec.raw_size);
        rsrc_rva >= sec.virtual_address && rsrc_rva < sec.virtual_address.saturating_add(span)
    })?;

    // Carica solo la sezione .rsrc (fino a 16 MB)
    if rsrc_sec.raw_size == 0 || rsrc_sec.raw_size > 16 * 1024 * 1024 {
        return None;
    }
    file.seek(SeekFrom::Start(rsrc_sec.raw_offset as u64))
        .ok()?;
    let mut rsrc_buf = vec![0u8; rsrc_sec.raw_size as usize];
    file.read_exact(&mut rsrc_buf).ok()?;

    let local_sec = [PeSection {
        virtual_address: rsrc_sec.virtual_address,
        virtual_size: rsrc_sec.virtual_size,
        raw_offset: 0,
        raw_size: rsrc_sec.raw_size,
    }];
    let rsrc_base_off = (rsrc_rva - rsrc_sec.virtual_address) as usize;
    extract_icon_from_rsrc(&rsrc_buf, rsrc_base_off, &local_sec)
}

fn parse_pe_rsrc_header(data: &[u8]) -> Option<(u32, Vec<PeSection>)> {
    if data.get(0..2)? != b"MZ" {
        return None;
    }
    let pe_off = read_u32_le(data, 0x3C)? as usize;
    if data.get(pe_off..pe_off + 4)? != b"PE\0\0" {
        return None;
    }
    let coff_off = pe_off + 4;
    let num_sections = read_u16_le(data, coff_off + 2)? as usize;
    let opt_size = read_u16_le(data, coff_off + 16)? as usize;
    let opt_off = coff_off + 20;
    let magic = read_u16_le(data, opt_off)?;

    // DataDirectory[2] = Resource Table: offset 96 in PE32 (0x10B), offset 112 in PE32+ (0x20B)
    let data_dir_base = match magic {
        0x10B => opt_off + 96,
        0x20B => opt_off + 112,
        _ => return None,
    };
    let rsrc_dir_off = data_dir_base + 2 * 8;
    let rsrc_rva = read_u32_le(data, rsrc_dir_off)?;
    let rsrc_size = read_u32_le(data, rsrc_dir_off + 4)?;
    if rsrc_rva == 0 || rsrc_size == 0 {
        return None;
    }

    let sec_table_off = opt_off + opt_size;
    let mut sections = Vec::with_capacity(num_sections.min(96));
    for i in 0..num_sections.min(96) {
        let s_off = sec_table_off + i * 40;
        let virtual_size = read_u32_le(data, s_off + 8)?;
        let virtual_address = read_u32_le(data, s_off + 12)?;
        let raw_size = read_u32_le(data, s_off + 16)?;
        let raw_offset = read_u32_le(data, s_off + 20)?;
        sections.push(PeSection {
            virtual_address,
            virtual_size,
            raw_offset,
            raw_size,
        });
    }

    Some((rsrc_rva, sections))
}

/// Versione in-memory di `extract_pe_icon_bytes` (utile anche per gli unit test).
pub fn extract_pe_icon_from_slice(data: &[u8]) -> Option<Vec<u8>> {
    let (rsrc_rva, sections) = parse_pe_rsrc_header(data)?;
    let rsrc_base = rva_to_offset(rsrc_rva, &sections)?;
    extract_icon_from_rsrc(data, rsrc_base, &sections)
}

fn iter_rsrc_dir_entries(data: &[u8], dir_off: usize) -> Option<Vec<(u32, u32)>> {
    let num_named = read_u16_le(data, dir_off + 12)? as usize;
    let num_id = read_u16_le(data, dir_off + 14)? as usize;
    let total = num_named.saturating_add(num_id).min(512);
    let mut out = Vec::with_capacity(total);
    for i in 0..total {
        let e_off = dir_off + 16 + i * 8;
        let name_or_id = read_u32_le(data, e_off)?;
        let offset_to_data = read_u32_le(data, e_off + 4)?;
        out.push((name_or_id, offset_to_data));
    }
    Some(out)
}

fn find_first_leaf_data<'a>(
    data: &'a [u8],
    rsrc_base: usize,
    dir_entry_offset: u32,
    sections: &[PeSection],
) -> Option<&'a [u8]> {
    let mut cur = dir_entry_offset;
    for _ in 0..4 {
        if (cur & 0x8000_0000) != 0 {
            let sub_off = rsrc_base.checked_add((cur & 0x7FFF_FFFF) as usize)?;
            let entries = iter_rsrc_dir_entries(data, sub_off)?;
            let &(_, next_off) = entries.first()?;
            cur = next_off;
        } else {
            let data_entry_off = rsrc_base.checked_add(cur as usize)?;
            let data_rva = read_u32_le(data, data_entry_off)?;
            let size = read_u32_le(data, data_entry_off + 4)? as usize;
            let file_off = rva_to_offset(data_rva, sections)?;
            return data.get(file_off..file_off.checked_add(size)?);
        }
    }
    None
}

fn extract_icon_from_rsrc(
    data: &[u8],
    rsrc_base: usize,
    sections: &[PeSection],
) -> Option<Vec<u8>> {
    let root_entries = iter_rsrc_dir_entries(data, rsrc_base)?;

    // Trova le sottodirectory RT_GROUP_ICON (14) e RT_ICON (3)
    let group_dir_off = root_entries
        .iter()
        .find(|&&(id, off)| id == RT_GROUP_ICON && (off & 0x8000_0000) != 0)
        .map(|&(_, off)| rsrc_base + (off & 0x7FFF_FFFF) as usize)?;

    let icon_dir_off = root_entries
        .iter()
        .find(|&&(id, off)| id == RT_ICON && (off & 0x8000_0000) != 0)
        .map(|&(_, off)| rsrc_base + (off & 0x7FFF_FFFF) as usize)?;

    let group_entries = iter_rsrc_dir_entries(data, group_dir_off)?;
    let &(_, first_group_off) = group_entries.first()?;
    let grp_bytes = find_first_leaf_data(data, rsrc_base, first_group_off, sections)?;

    // GRPICONDIR: reserved(2), type(2), count(2), seguito da count * GRPICONDIRENTRY(14 byte)
    if grp_bytes.len() < 6 {
        return None;
    }
    let count = read_u16_le(grp_bytes, 4)? as usize;

    let mut best: Option<(u32, u8, u8, u8, u16, u16, u16)> = None;
    for i in 0..count.min(64) {
        let e_off = 6 + i * 14;
        if e_off + 14 > grp_bytes.len() {
            break;
        }
        let width_byte = grp_bytes[e_off];
        let height_byte = grp_bytes[e_off + 1];
        let color_count = grp_bytes[e_off + 2];
        let planes = read_u16_le(grp_bytes, e_off + 4)?;
        let bit_count = read_u16_le(grp_bytes, e_off + 6)?;
        let icon_id = read_u16_le(grp_bytes, e_off + 12)?;

        let w = if width_byte == 0 {
            256
        } else {
            width_byte as u32
        };
        let h = if height_byte == 0 {
            256
        } else {
            height_byte as u32
        };
        // Preferiamo dimensioni vicine a 48–256px e massima profondità di colore (32 bit)
        let size_score = if (32..=256).contains(&w) {
            w * h
        } else {
            w * h / 2
        };
        let score = size_score.saturating_mul((bit_count as u32).max(1));

        if best.is_none_or(|b| score > b.0) {
            best = Some((
                score,
                width_byte,
                height_byte,
                color_count,
                planes,
                bit_count,
                icon_id,
            ));
        }
    }

    let (_, width_b, height_b, color_count, planes, bit_count, target_id) = best?;

    let icon_entries = iter_rsrc_dir_entries(data, icon_dir_off)?;
    let &(_, icon_node_off) = icon_entries
        .iter()
        .find(|&&(id, _)| id == target_id as u32)?;

    let raw_icon = find_first_leaf_data(data, rsrc_base, icon_node_off, sections)?;
    if raw_icon.len() < 16 {
        return None;
    }

    // Se è già un PNG incorporato (standard Windows Vista+ per icone 256x256), restituiscilo direttamente!
    if raw_icon.starts_with(PNG_MAGIC) {
        return Some(raw_icon.to_vec());
    }

    // Altrimenti incapsula il DIB BITMAPINFOHEADER in un file `.ico` standard (22 byte di header + payload)
    let mut ico = Vec::with_capacity(22 + raw_icon.len());
    ico.extend_from_slice(&0u16.to_le_bytes()); // reserved
    ico.extend_from_slice(&1u16.to_le_bytes()); // type = 1 (ICO)
    ico.extend_from_slice(&1u16.to_le_bytes()); // count = 1
    ico.push(width_b);
    ico.push(height_b);
    ico.push(color_count);
    ico.push(0); // reserved
    ico.extend_from_slice(&planes.to_le_bytes());
    ico.extend_from_slice(&bit_count.to_le_bytes());
    ico.extend_from_slice(&(raw_icon.len() as u32).to_le_bytes());
    ico.extend_from_slice(&22u32.to_le_bytes()); // offset dei dati immagine
    ico.extend_from_slice(raw_icon);
    Some(ico)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_desktop_entry_exec_and_steam_app_id() {
        let mut idx = DesktopIconIndex::default();
        let desktop = "\
[Desktop Entry]
Type=Application
Name=Super Game
Exec=steam steam://rungameid/1091500
Icon=steam_icon_1091500
Categories=Game;ActionGame;
";
        idx.index_desktop_content(
            Path::new("/usr/share/applications/supergame.desktop"),
            desktop,
        );

        let entry = idx
            .by_steam_id
            .get("1091500")
            .expect("should index SteamAppId");
        assert_eq!(entry.name, "Super Game");
        assert!(entry.is_game);
    }

    #[test]
    fn parses_flatpak_exec_keys() {
        let keys = extract_exec_keys("/usr/bin/flatpak run --branch=stable com.discordapp.Discord");
        assert!(keys.contains(&"com.discordapp.discord".to_string()));
        assert!(keys.contains(&"discord".to_string()));
    }

    #[test]
    fn extracts_embedded_png_icon_from_synthetic_pe64_executable() {
        // Costruisce un eseguibile PE32+ minimale valido con una sezione `.rsrc` contenente
        // un'icona PNG incorporata in RT_GROUP_ICON(14) -> RT_ICON(3, id=1)
        let mut pe = vec![0u8; 0x1000];
        pe[0..2].copy_from_slice(b"MZ");
        pe[0x3C..0x40].copy_from_slice(&0x80u32.to_le_bytes()); // e_lfanew = 0x80

        let pe_off = 0x80usize;
        pe[pe_off..pe_off + 4].copy_from_slice(b"PE\0\0");
        let coff_off = pe_off + 4;
        pe[coff_off + 2..coff_off + 4].copy_from_slice(&1u16.to_le_bytes()); // 1 section
        let opt_size: u16 = 0xF0;
        pe[coff_off + 16..coff_off + 18].copy_from_slice(&opt_size.to_le_bytes());

        let opt_off = coff_off + 20;
        pe[opt_off..opt_off + 2].copy_from_slice(&0x020Bu16.to_le_bytes()); // PE32+
                                                                            // Resource DataDirectory[2] a opt_off + 112 + 16
        let rsrc_dir_dd = opt_off + 112 + 16;
        let rsrc_rva = 0x2000u32;
        pe[rsrc_dir_dd..rsrc_dir_dd + 4].copy_from_slice(&rsrc_rva.to_le_bytes());
        pe[rsrc_dir_dd + 4..rsrc_dir_dd + 8].copy_from_slice(&0x400u32.to_le_bytes());

        // Section table entry (.rsrc) -> raw_offset = 0x400, virtual_address = 0x2000
        let sec_off = opt_off + opt_size as usize;
        pe[sec_off..sec_off + 5].copy_from_slice(b".rsrc");
        pe[sec_off + 8..sec_off + 12].copy_from_slice(&0x400u32.to_le_bytes()); // virtual_size
        pe[sec_off + 12..sec_off + 16].copy_from_slice(&rsrc_rva.to_le_bytes()); // virtual_addr
        pe[sec_off + 16..sec_off + 20].copy_from_slice(&0x400u32.to_le_bytes()); // raw_size
        pe[sec_off + 20..sec_off + 24].copy_from_slice(&0x400u32.to_le_bytes()); // raw_offset

        let base = 0x400usize;
        // Root dir (offset 0): 2 id entries (RT_ICON=3 -> subdir 0x40, RT_GROUP_ICON=14 -> subdir 0x80)
        pe[base + 14..base + 16].copy_from_slice(&2u16.to_le_bytes());
        pe[base + 16..base + 20].copy_from_slice(&RT_ICON.to_le_bytes());
        pe[base + 20..base + 24].copy_from_slice(&(0x8000_0040u32).to_le_bytes());
        pe[base + 24..base + 28].copy_from_slice(&RT_GROUP_ICON.to_le_bytes());
        pe[base + 28..base + 32].copy_from_slice(&(0x8000_0080u32).to_le_bytes());

        // RT_ICON dir (offset 0x40): 1 id entry (id=1 -> data entry 0xC0)
        pe[base + 0x40 + 14..base + 0x40 + 16].copy_from_slice(&1u16.to_le_bytes());
        pe[base + 0x40 + 16..base + 0x40 + 20].copy_from_slice(&1u32.to_le_bytes());
        pe[base + 0x40 + 20..base + 0x40 + 24].copy_from_slice(&0xC0u32.to_le_bytes());

        // RT_GROUP_ICON dir (offset 0x80): 1 id entry (id=1 -> data entry 0xD0)
        pe[base + 0x80 + 14..base + 0x80 + 16].copy_from_slice(&1u16.to_le_bytes());
        pe[base + 0x80 + 16..base + 0x80 + 20].copy_from_slice(&1u32.to_le_bytes());
        pe[base + 0x80 + 20..base + 0x80 + 24].copy_from_slice(&0xD0u32.to_le_bytes());

        // Fake PNG payload a rsrc + 0x100 (RVA = 0x2100)
        let fake_png = [
            0x89u8, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0, 0, 0, 13, b'I', b'H', b'D', b'R',
            1, 2, 3, 4,
        ];
        pe[base + 0x100..base + 0x100 + fake_png.len()].copy_from_slice(&fake_png);

        // GRPICONDIR a rsrc + 0x140 (RVA = 0x2140): 1 entry 64x64 32bpp -> icon_id = 1
        let grp_off = base + 0x140;
        pe[grp_off + 2..grp_off + 4].copy_from_slice(&1u16.to_le_bytes()); // type = 1
        pe[grp_off + 4..grp_off + 6].copy_from_slice(&1u16.to_le_bytes()); // count = 1
        pe[grp_off + 6] = 64; // width
        pe[grp_off + 7] = 64; // height
        pe[grp_off + 12..grp_off + 14].copy_from_slice(&32u16.to_le_bytes()); // bpp
        pe[grp_off + 18..grp_off + 20].copy_from_slice(&1u16.to_le_bytes()); // icon_id = 1

        // Data entry per RT_ICON (offset 0xC0) -> RVA 0x2100, size fake_png.len()
        pe[base + 0xC0..base + 0xC4].copy_from_slice(&(rsrc_rva + 0x100).to_le_bytes());
        pe[base + 0xC4..base + 0xC8].copy_from_slice(&(fake_png.len() as u32).to_le_bytes());

        // Data entry per RT_GROUP_ICON (offset 0xD0) -> RVA 0x2140, size 20
        pe[base + 0xD0..base + 0xD4].copy_from_slice(&(rsrc_rva + 0x140).to_le_bytes());
        pe[base + 0xD4..base + 0xD8].copy_from_slice(&20u32.to_le_bytes());

        let extracted = extract_pe_icon_from_slice(&pe).expect("should extract embedded PNG icon");
        assert_eq!(extracted, fake_png);
    }
}
