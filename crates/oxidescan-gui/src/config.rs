//! Persistenza leggera e zero-dipendenze delle preferenze utente e del layout della finestra
//! in `$XDG_CONFIG_HOME/oxidescan/config.ini` (o `~/.config/oxidescan/config.ini`).

use std::fs;
use std::path::PathBuf;

use oxidescan_core::{DEFAULT_CHUNK_SIZE, DEFAULT_FREEZE_INTERVAL_MS};

use crate::i18n::Language;

/// Layout predefinito bilanciato (Tabella Risultati ampia, Grafici compatti a destra, Cheat List comoda in basso).
pub const DEFAULT_LEFT_COL_RATIO: f32 = 0.56;
pub const DEFAULT_FOOTER_RATIO: f32 = 0.42;
pub const DEFAULT_PLOT_SPLIT_RATIO: f32 = 0.50;

#[derive(Debug, Clone, PartialEq)]
pub struct AppConfig {
    pub language: Language,
    pub left_col_ratio: f32,
    pub footer_ratio: f32,
    pub plot_split_ratio: f32,
    pub chunk_size_kb: usize,
    pub freeze_interval_ms: u64,
    pub rayon_threads: Option<usize>,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            language: Language::English,
            left_col_ratio: DEFAULT_LEFT_COL_RATIO,
            footer_ratio: DEFAULT_FOOTER_RATIO,
            plot_split_ratio: DEFAULT_PLOT_SPLIT_RATIO,
            chunk_size_kb: DEFAULT_CHUNK_SIZE / 1024,
            freeze_interval_ms: DEFAULT_FREEZE_INTERVAL_MS,
            rayon_threads: None,
        }
    }
}

impl AppConfig {
    pub fn config_path() -> Option<PathBuf> {
        if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME") {
            let p = PathBuf::from(xdg);
            if !p.as_os_str().is_empty() {
                return Some(p.join("oxidescan").join("config.ini"));
            }
        }
        std::env::var_os("HOME").map(|h| {
            PathBuf::from(h)
                .join(".config")
                .join("oxidescan")
                .join("config.ini")
        })
    }

    pub fn load() -> Self {
        let Some(path) = Self::config_path() else {
            return Self::default();
        };
        let Ok(content) = fs::read_to_string(&path) else {
            return Self::default();
        };
        Self::parse_ini(&content)
    }

    pub fn save(&self) {
        let Some(path) = Self::config_path() else {
            return;
        };
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let _ = fs::write(&path, self.to_ini());
    }

    pub fn parse_ini(content: &str) -> Self {
        let mut cfg = Self::default();
        for raw_line in content.lines() {
            let line = raw_line.trim();
            if line.is_empty() || line.starts_with('#') || line.starts_with('[') {
                continue;
            }
            let Some((k, v)) = line.split_once('=') else {
                continue;
            };
            let key = k.trim();
            let val = v.trim();
            match key {
                "language" => {
                    cfg.language = match val.to_ascii_lowercase().as_str() {
                        "it" | "italian" => Language::Italian,
                        _ => Language::English,
                    };
                }
                "left_col_ratio" => {
                    if let Ok(n) = val.parse::<f32>() {
                        if n.is_finite() {
                            cfg.left_col_ratio = n.clamp(0.24, 0.76);
                        }
                    }
                }
                "footer_ratio" => {
                    if let Ok(n) = val.parse::<f32>() {
                        if n.is_finite() {
                            cfg.footer_ratio = n.clamp(0.18, 0.65);
                        }
                    }
                }
                "plot_split_ratio" => {
                    if let Ok(n) = val.parse::<f32>() {
                        if n.is_finite() {
                            cfg.plot_split_ratio = n.clamp(0.22, 0.78);
                        }
                    }
                }
                "chunk_size_kb" => {
                    if let Ok(n) = val.parse::<usize>() {
                        cfg.chunk_size_kb = n.clamp(64, 512);
                    }
                }
                "freeze_interval_ms" => {
                    if let Ok(n) = val.parse::<u64>() {
                        cfg.freeze_interval_ms = n.clamp(5, 250);
                    }
                }
                "rayon_threads" => {
                    if val.eq_ignore_ascii_case("auto") {
                        cfg.rayon_threads = None;
                    } else if let Ok(n) = val.parse::<usize>() {
                        if n > 0 {
                            cfg.rayon_threads = Some(n);
                        }
                    }
                }
                _ => {}
            }
        }
        cfg
    }

    pub fn to_ini(&self) -> String {
        let lang_code = match self.language {
            Language::English => "en",
            Language::Italian => "it",
        };
        let threads_str = match self.rayon_threads {
            Some(n) => n.to_string(),
            None => "auto".to_string(),
        };
        format!(
            "# OxideScan user configuration\n\
             language={}\n\
             left_col_ratio={:.4}\n\
             footer_ratio={:.4}\n\
             plot_split_ratio={:.4}\n\
             chunk_size_kb={}\n\
             freeze_interval_ms={}\n\
             rayon_threads={}\n",
            lang_code,
            self.left_col_ratio,
            self.footer_ratio,
            self.plot_split_ratio,
            self.chunk_size_kb,
            self.freeze_interval_ms,
            threads_str,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrips_and_clamps_config_ini() {
        let cfg = AppConfig {
            language: Language::Italian,
            left_col_ratio: 0.62,
            footer_ratio: 0.44,
            plot_split_ratio: 0.38,
            chunk_size_kb: 512,
            freeze_interval_ms: 15,
            rayon_threads: Some(6),
        };
        let serialized = cfg.to_ini();
        let parsed = AppConfig::parse_ini(&serialized);
        assert_eq!(parsed.language, Language::Italian);
        assert!((parsed.left_col_ratio - 0.62).abs() < 1e-3);
        assert!((parsed.footer_ratio - 0.44).abs() < 1e-3);
        assert!((parsed.plot_split_ratio - 0.38).abs() < 1e-3);
        assert_eq!(parsed.chunk_size_kb, 512);
        assert_eq!(parsed.freeze_interval_ms, 15);
        assert_eq!(parsed.rayon_threads, Some(6));

        // Valori fuori scala vengono limitati in sicurezza
        let clamped = AppConfig::parse_ini(
            "left_col_ratio=99.0\nfooter_ratio=-5.0\nchunk_size_kb=1\nfreeze_interval_ms=9999\n",
        );
        assert_eq!(clamped.language, Language::English);
        assert_eq!(clamped.left_col_ratio, 0.76);
        assert_eq!(clamped.footer_ratio, 0.18);
        assert_eq!(clamped.chunk_size_kb, 64);
        assert_eq!(clamped.freeze_interval_ms, 250);
    }
}
