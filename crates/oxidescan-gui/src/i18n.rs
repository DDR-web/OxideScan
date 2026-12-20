use oxidescan_core::ScanType;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Language {
    Italian,
    English,
}

impl Language {
    pub fn home(&self) -> &'static str {
        "Home"
    }

    pub fn settings(&self) -> &'static str {
        match self {
            Language::Italian => "Impostazioni",
            Language::English => "Settings",
        }
    }

    pub fn window_close_tooltip(&self) -> &'static str {
        match self {
            Language::Italian => "Chiudi",
            Language::English => "Close",
        }
    }

    pub fn window_maximize_tooltip(&self, is_maximized: bool) -> &'static str {
        match (self, is_maximized) {
            (Language::Italian, true) => "Ripristina finestra",
            (Language::Italian, false) => "Massimizza",
            (Language::English, true) => "Restore window",
            (Language::English, false) => "Maximize",
        }
    }

    pub fn window_minimize_tooltip(&self) -> &'static str {
        match self {
            Language::Italian => "Minimizza",
            Language::English => "Minimize",
        }
    }

    pub fn select_process_prompt(&self) -> &'static str {
        match self {
            Language::Italian => "Seleziona programma da scansionare...",
            Language::English => "Select program to scan...",
        }
    }

    pub fn filter_processes_hint(&self) -> &'static str {
        match self {
            Language::Italian => "Cerca gioco, app o PID...",
            Language::English => "Search game, app, or PID...",
        }
    }

    pub fn process_picker_title(&self) -> &'static str {
        match self {
            Language::Italian => "Seleziona Processo",
            Language::English => "Process List",
        }
    }

    pub fn tab_apps_and_games(&self) -> &'static str {
        match self {
            Language::Italian => "Applicazioni & Giochi",
            Language::English => "Applications & Games",
        }
    }

    pub fn tab_all_processes(&self) -> &'static str {
        match self {
            Language::Italian => "Tutti i Processi",
            Language::English => "All Processes",
        }
    }

    pub fn open_process_btn(&self) -> &'static str {
        match self {
            Language::Italian => "Apri Processo",
            Language::English => "Open Process",
        }
    }

    pub fn close_btn(&self) -> &'static str {
        match self {
            Language::Italian => "Chiudi",
            Language::English => "Close",
        }
    }

    pub fn game_badge(&self) -> &'static str {
        match self {
            Language::Italian => "GIOCO",
            Language::English => "GAME",
        }
    }

    pub fn no_matching_processes(&self) -> &'static str {
        match self {
            Language::Italian => {
                "Nessun processo trovato — prova a cercare nella scheda 'Tutti i Processi'"
            }
            Language::English => "No matching processes — try searching in the 'All Processes' tab",
        }
    }

    pub fn refresh_processes_tooltip(&self) -> &'static str {
        match self {
            Language::Italian => "Aggiorna lista processi",
            Language::English => "Refresh process list",
        }
    }

    pub fn limited_permissions_badge(&self) -> &'static str {
        match self {
            Language::Italian => "Permessi limitati",
            Language::English => "Limited permissions",
        }
    }

    pub fn limited_permissions_tooltip(&self, scope: u8) -> String {
        match self {
            Language::Italian => format!(
                "Protezione kernel Linux attiva (YAMA ptrace_scope={}). Clicca per aprire le Impostazioni e copiare il comando `setcap`.",
                scope
            ),
            Language::English => format!(
                "Linux kernel protection active (YAMA ptrace_scope={}). Click to open Settings and copy the `setcap` command.",
                scope
            ),
        }
    }

    pub fn maps_btn_label(&self) -> &'static str {
        match self {
            Language::Italian => "Mappa",
            Language::English => "Maps",
        }
    }

    pub fn clear_tooltip(&self) -> &'static str {
        match self {
            Language::Italian => "Pulisci",
            Language::English => "Clear",
        }
    }

    pub fn value_input_hint(&self) -> &'static str {
        match self {
            Language::Italian => "Valore...",
            Language::English => "Value...",
        }
    }

    pub fn text_input_hint(&self) -> &'static str {
        match self {
            Language::Italian => "Testo...",
            Language::English => "Text...",
        }
    }

    pub fn maps_window_title(&self, pid: u32) -> String {
        match self {
            Language::Italian => format!("Mappa Memoria (/proc/{}/maps)", pid),
            Language::English => format!("Memory Regions (/proc/{}/maps)", pid),
        }
    }

    pub fn maps_col_headers(&self) -> [&'static str; 6] {
        match self {
            Language::Italian => [
                "Inizio",
                "Fine",
                "Permessi",
                "Dimensione",
                "Categoria",
                "Percorso",
            ],
            Language::English => ["Start", "End", "Perms", "Size", "Category", "Pathname"],
        }
    }

    pub fn first_scan(&self) -> &'static str {
        "First Scan"
    }

    pub fn new_scan(&self) -> &'static str {
        "New Scan"
    }

    pub fn next_scan(&self) -> &'static str {
        "Next Scan"
    }

    pub fn undo_scan(&self) -> &'static str {
        match self {
            Language::Italian => "Annulla",
            Language::English => "Undo",
        }
    }

    pub fn cancel_scan(&self) -> &'static str {
        match self {
            Language::Italian => "Ferma",
            Language::English => "Cancel",
        }
    }

    pub fn value_type(&self) -> &'static str {
        "Value Type"
    }

    pub fn scan_type(&self) -> &'static str {
        "Scan Type"
    }

    pub fn hex_tooltip(&self) -> &'static str {
        match self {
            Language::Italian => "Interpreta il valore come esadecimale (Hex)",
            Language::English => "Parse value as hexadecimal (Hex)",
        }
    }

    pub fn search(&self) -> &'static str {
        match self {
            Language::Italian => "Cerca",
            Language::English => "Search",
        }
    }

    pub fn scan_type_label(&self, st: ScanType) -> &'static str {
        match self {
            Language::Italian => st.label_it(),
            Language::English => st.label_en(),
        }
    }

    pub fn idle_telemetry(&self) -> &'static str {
        match self {
            Language::Italian => "In attesa — Seleziona un processo e avvia una scansione",
            Language::English => "Idle — Select a process and start a scan",
        }
    }

    pub fn scanning_status(&self) -> &'static str {
        match self {
            Language::Italian => "Scansione in corso...",
            Language::English => "Scanning memory...",
        }
    }

    pub fn found_label(&self) -> &'static str {
        match self {
            Language::Italian => "Trovati",
            Language::English => "Found",
        }
    }

    pub fn col_address(&self) -> &'static str {
        match self {
            Language::Italian => "Indirizzo",
            Language::English => "Address",
        }
    }

    pub fn col_type(&self) -> &'static str {
        match self {
            Language::Italian => "Tipo",
            Language::English => "Type",
        }
    }

    pub fn col_value(&self) -> &'static str {
        match self {
            Language::Italian => "Valore",
            Language::English => "Value",
        }
    }

    pub fn col_previous(&self) -> &'static str {
        match self {
            Language::Italian => "Precedente",
            Language::English => "Previous",
        }
    }

    pub fn empty_results_hint(&self) -> &'static str {
        match self {
            Language::Italian => {
                "Nessun indirizzo trovato — seleziona un processo e premi First Scan"
            }
            Language::English => "No addresses found — select a process and click First Scan",
        }
    }

    pub fn empty_cheat_list_hint(&self) -> &'static str {
        match self {
            Language::Italian => {
                "Nessun indirizzo salvato — fai doppio clic su un risultato o premi '+'"
            }
            Language::English => "No saved addresses — double-click a scan result or click '+'",
        }
    }

    pub fn ctx_add_to_cheat_list(&self) -> &'static str {
        match self {
            Language::Italian => "Aggiungi alla Cheat List",
            Language::English => "Add to Cheat List",
        }
    }

    pub fn add_selected_to_cheat_list(&self, count: usize) -> String {
        match self {
            Language::Italian => format!("+ Cheat List ({})", count),
            Language::English => format!("+ Cheat List ({})", count),
        }
    }

    pub fn add_selected_tooltip(&self) -> &'static str {
        match self {
            Language::Italian => {
                "Aggiungi tutti gli indirizzi selezionati alla Cheat List (supporta Ctrl+Clic, Shift+Clic, Ctrl+A e selezione trascinata)"
            }
            Language::English => {
                "Add all selected addresses to Cheat List (supports Ctrl+Click, Shift+Click, Ctrl+A, and drag-box selection)"
            }
        }
    }

    pub fn ctx_select_all(&self) -> &'static str {
        match self {
            Language::Italian => "Seleziona tutti (Ctrl+A)",
            Language::English => "Select all (Ctrl+A)",
        }
    }

    pub fn select_all_short(&self) -> &'static str {
        match self {
            Language::Italian => "Seleziona tutti",
            Language::English => "Select all",
        }
    }

    pub fn deselect_all_short(&self) -> &'static str {
        match self {
            Language::Italian => "Deseleziona",
            Language::English => "Deselect",
        }
    }

    pub fn bulk_value_hint(&self) -> &'static str {
        match self {
            Language::Italian => "Nuovo valore...",
            Language::English => "New value...",
        }
    }

    pub fn apply_bulk_btn(&self) -> &'static str {
        match self {
            Language::Italian => "Applica",
            Language::English => "Apply",
        }
    }

    pub fn ctx_track_in_plot(&self) -> &'static str {
        match self {
            Language::Italian => "Monitora nel grafico",
            Language::English => "Track in Value Monitor",
        }
    }

    pub fn ctx_copy_address(&self) -> &'static str {
        match self {
            Language::Italian => "Copia indirizzo (Hex)",
            Language::English => "Copy address (Hex)",
        }
    }

    pub fn plot_bandwidth_title(&self, active: bool) -> &'static str {
        match (self, active) {
            (Language::Italian, true) => "Banda Scansione (GB/s)",
            (Language::Italian, false) => "Banda Scansione (Spento)",
            (Language::English, true) => "Scan Bandwidth (GB/s)",
            (Language::English, false) => "Scan Bandwidth (Off)",
        }
    }

    pub fn plot_value_title(&self) -> &'static str {
        match self {
            Language::Italian => "Monitor Valore",
            Language::English => "Value Monitor",
        }
    }

    pub fn plot_off_hint(&self) -> &'static str {
        match self {
            Language::Italian => "Grafico spento — si attiva automaticamente durante la scansione",
            Language::English => "Graph off — activates automatically during scan",
        }
    }

    pub fn plot_value_off_hint(&self) -> &'static str {
        match self {
            Language::Italian => "Seleziona un risultato dalla tabella per tracciarlo nel tempo",
            Language::English => "Select a result from the table to track it over time",
        }
    }

    pub fn saved_addresses_title(&self) -> &'static str {
        match self {
            Language::Italian => "Indirizzi Salvati (Cheat List)",
            Language::English => "Saved Addresses (Cheat List)",
        }
    }

    pub fn clear_cheat_list_tooltip(&self) -> &'static str {
        match self {
            Language::Italian => "Svuota tutta la Cheat List",
            Language::English => "Clear entire Cheat List",
        }
    }

    pub fn add_manual_tooltip(&self) -> &'static str {
        match self {
            Language::Italian => "Aggiungi indirizzo manualmente",
            Language::English => "Add address manually",
        }
    }

    pub fn delete_row_tooltip(&self) -> &'static str {
        match self {
            Language::Italian => "Rimuovi indirizzo",
            Language::English => "Remove address",
        }
    }

    pub fn col_active(&self) -> &'static str {
        match self {
            Language::Italian => "Freeze",
            Language::English => "Active",
        }
    }

    pub fn col_description(&self) -> &'static str {
        match self {
            Language::Italian => "Descrizione",
            Language::English => "Description",
        }
    }

    pub fn col_hotkey(&self) -> &'static str {
        "Hotkey"
    }

    pub fn expand_tooltip(&self) -> &'static str {
        match self {
            Language::Italian => "Espandi / Ripristina pannello",
            Language::English => "Expand / Restore panel",
        }
    }

    pub fn settings_title(&self) -> &'static str {
        match self {
            Language::Italian => "Impostazioni OxideScan",
            Language::English => "OxideScan Settings",
        }
    }

    pub fn language_label(&self) -> &'static str {
        match self {
            Language::Italian => "Lingua Interfaccia",
            Language::English => "Interface Language",
        }
    }

    pub fn chunk_size_label(&self) -> &'static str {
        match self {
            Language::Italian => "Dimensione Blocco Lettura RAM (KB)",
            Language::English => "RAM Read Block Size (KB)",
        }
    }

    pub fn chunk_size_info(&self) -> &'static str {
        match self {
            Language::Italian => {
                "Quanta memoria RAM viene letta in un solo colpo dal programma bersaglio.\n\
                 • Valori alti (256–512 KB, consigliato per giochi): massima velocità di scansione (GB/s).\n\
                 • Valori bassi (64–128 KB): usa meno memoria temporanea, utile per programmi leggeri o PC con poca RAM."
            }
            Language::English => {
                "How much RAM is read in a single batch from the target application.\n\
                 • Higher (256–512 KB, recommended for games): maximum scan throughput (GB/s).\n\
                 • Lower (64–128 KB): lower temporary memory footprint, ideal for small apps or low-RAM PCs."
            }
        }
    }

    pub fn freeze_interval_label(&self) -> &'static str {
        match self {
            Language::Italian => "Frequenza Blocco Valori / Freeze (ms)",
            Language::English => "Value Freeze Interval (ms)",
        }
    }

    pub fn freeze_interval_info(&self) -> &'static str {
        match self {
            Language::Italian => {
                "Ogni quanti millisecondi OxideScan riscrive in memoria i valori bloccati ('Freeze' nella Cheat List).\n\
                 • Valori bassi (5–25 ms): blocco istantaneo (fino a 200 volte/sec), ideale per vita/munizioni in giochi veloci.\n\
                 • Valori alti (50–250 ms): leggerissimo sulla CPU, ottimo per valori lenti come monete, punti o risorse."
            }
            Language::English => {
                "How often (in milliseconds) OxideScan rewrites frozen values in the Cheat List.\n\
                 • Lower (5–25 ms): ultra-fast lock (up to 200 times/sec), ideal for health/ammo in fast-paced games.\n\
                 • Higher (50–250 ms): near-zero CPU usage, great for slower values like gold, XP, or inventory."
            }
        }
    }

    pub fn threads_label(&self) -> &'static str {
        match self {
            Language::Italian => "Thread Paralleli CPU (Scansione)",
            Language::English => "Parallel CPU Threads (Scan)",
        }
    }

    pub fn threads_info(&self) -> &'static str {
        match self {
            Language::Italian => {
                "Numero di core/thread logici usati contemporaneamente durante la scansione.\n\
                 • Rilevato automaticamente in base alla CPU del computer su cui viene avviata l'app.\n\
                 • Usa il massimo (Auto) per scansioni istantanee, oppure riducilo per lasciare più CPU libera al gioco."
            }
            Language::English => {
                "Number of logical CPU cores/threads used simultaneously during memory scans.\n\
                 • Automatically detected based on the host computer's CPU.\n\
                 • Keep at maximum (Auto) for fastest scans, or lower it to leave more CPU headroom for your game."
            }
        }
    }

    pub fn permissions_card_title(&self) -> &'static str {
        match self {
            Language::Italian => "Permessi di Lettura Memoria (Sicurezza Sistema Linux)",
            Language::English => "Memory Access Permissions (Linux System Security)",
        }
    }

    pub fn permissions_card_explanation(&self) -> &'static str {
        match self {
            Language::Italian => {
                "Per motivi di sicurezza, il kernel Linux (tramite il modulo standard YAMA ptrace_scope) impedisce alle normali applicazioni di leggere o modificare la RAM di altri processi aperti. Se un gioco o programma non è accessibile, abilita i permessi standard con uno dei comandi universali qui sotto:"
            }
            Language::English => {
                "For security reasons, the Linux kernel (via standard YAMA ptrace_scope) prevents regular apps from reading or modifying the RAM of other running processes. If a target game or app cannot be read, grant standard access using either universal command below:"
            }
        }
    }

    pub fn recheck_permissions_btn(&self) -> &'static str {
        match self {
            Language::Italian => "Ricontrolla",
            Language::English => "Recheck",
        }
    }

    pub fn add_manual_title(&self) -> &'static str {
        match self {
            Language::Italian => "Aggiungi Indirizzo Manualmente",
            Language::English => "Add Address Manually",
        }
    }

    pub fn manual_addr_label(&self) -> &'static str {
        match self {
            Language::Italian => "Indirizzo (Hex):",
            Language::English => "Address (Hex):",
        }
    }

    pub fn manual_invalid_addr_err(&self) -> &'static str {
        match self {
            Language::Italian => "Indirizzo esadecimale non valido (es. 0x7FFF0012A340).",
            Language::English => "Invalid hexadecimal address (e.g. 0x7FFF0012A340).",
        }
    }

    pub fn manual_invalid_value_err(&self) -> &'static str {
        match self {
            Language::Italian => "Valore non valido per il tipo selezionato.",
            Language::English => "Invalid value for the selected type.",
        }
    }

    pub fn maps_only_scannable_label(&self) -> &'static str {
        match self {
            Language::Italian => "Solo regioni scrivibili (rw-p)",
            Language::English => "Writable scannable regions only (rw-p)",
        }
    }

    pub fn no_process_selected_err(&self) -> &'static str {
        match self {
            Language::Italian => "Seleziona prima un programma da scansionare dal menu in alto.",
            Language::English => "Please select a program to scan from the top menu first.",
        }
    }

    pub fn scan_truncated_warning(&self) -> &'static str {
        match self {
            Language::Italian => {
                "Risultati limitati a 1.500.000 per proteggere la RAM: esegui Next Scan per restringere."
            }
            Language::English => {
                "Results capped at 1,500,000 to protect RAM: run Next Scan to narrow down."
            }
        }
    }

    pub fn scan_cancelled_info(&self) -> &'static str {
        match self {
            Language::Italian => "Scansione annullata dall'utente.",
            Language::English => "Scan cancelled by user.",
        }
    }

    pub fn already_in_cheat_list_info(&self) -> &'static str {
        match self {
            Language::Italian => "Indirizzo già presente nella Cheat List.",
            Language::English => "Address is already in the Cheat List.",
        }
    }

    // --- Money Scan / Scan Soldi ---

    pub fn money_scan_nav(&self) -> &'static str {
        match self {
            Language::Italian => "Scan Soldi",
            Language::English => "Money Scan",
        }
    }

    pub fn money_scan_nav_tooltip(&self) -> &'static str {
        match self {
            Language::Italian => {
                "Trova valute e soldi che cambiano troppo velocemente o mostrati in K/M/B"
            }
            Language::English => {
                "Find fast-moving game currency and abbreviated K/M/B counters automatically"
            }
        }
    }

    pub fn money_scan_title(&self) -> &'static str {
        match self {
            Language::Italian => "Scan Soldi Cinetico",
            Language::English => "Kinetic Money Scanner",
        }
    }

    pub fn money_scan_subtitle(&self) -> &'static str {
        match self {
            Language::Italian => {
                "Individua valute che scorrono velocissime filtrando automaticamente timer, FPS e indirizzi statici."
            }
            Language::English => {
                "Tracks rapidly changing currency in real time while filtering out engine timers, FPS counters, and static memory."
            }
        }
    }

    pub fn money_mode_approx(&self) -> &'static str {
        match self {
            Language::Italian => "Valore Approssimativo",
            Language::English => "Approx Value",
        }
    }

    pub fn money_mode_auto(&self) -> &'static str {
        match self {
            Language::Italian => "Automatico (Senza Numero)",
            Language::English => "Auto-Detect (No Number)",
        }
    }

    pub fn money_behavior_label(&self) -> &'static str {
        match self {
            Language::Italian => "Andamento:",
            Language::English => "Behavior:",
        }
    }

    pub fn money_behavior_growing(&self) -> &'static str {
        match self {
            Language::Italian => "Cresce veloce",
            Language::English => "Growing fast",
        }
    }

    pub fn money_behavior_decreasing(&self) -> &'static str {
        match self {
            Language::Italian => "Scende",
            Language::English => "Decreasing",
        }
    }

    pub fn money_behavior_fluctuating(&self) -> &'static str {
        match self {
            Language::Italian => "Oscilla",
            Language::English => "Fluctuating",
        }
    }

    pub fn money_behavior_steady(&self) -> &'static str {
        match self {
            Language::Italian => "Stabile / Lento",
            Language::English => "Steady / Slow",
        }
    }

    pub fn money_input_hint(&self) -> &'static str {
        match self {
            Language::Italian => "Es. 15K, 1.4M, 12000-15000...",
            Language::English => "e.g. 15K, 1.4M, 12000-15000...",
        }
    }

    pub fn money_include_cents(&self) -> &'static str {
        match self {
            Language::Italian => "Includi centesimi (x100)",
            Language::English => "Include cents (x100)",
        }
    }

    pub fn money_include_cents_tooltip(&self) -> &'static str {
        match self {
            Language::Italian => {
                "Trova anche giochi che salvano i soldi moltiplicati per 100 (es. 12.50€ -> 1250)."
            }
            Language::English => {
                "Also detect games that store currency scaled by 100 (e.g. $12.50 stored as 1250)."
            }
        }
    }

    pub fn money_start_btn(&self) -> &'static str {
        match self {
            Language::Italian => "Avvia Scan Soldi",
            Language::English => "Start Money Scan",
        }
    }

    pub fn money_stop_btn(&self) -> &'static str {
        match self {
            Language::Italian => "Ferma",
            Language::English => "Stop",
        }
    }

    pub fn money_pause_game_btn(&self, paused: bool) -> &'static str {
        match (self, paused) {
            (Language::Italian, false) => "Pausa Gioco",
            (Language::Italian, true) => "Riprendi Gioco",
            (Language::English, false) => "Pause Game",
            (Language::English, true) => "Resume Game",
        }
    }

    pub fn money_pause_game_tooltip(&self, paused: bool) -> &'static str {
        match (self, paused) {
            (Language::Italian, false) => {
                "Congela temporaneamente il processo (SIGSTOP) per leggere con calma. Riprende automaticamente alla chiusura."
            }
            (Language::Italian, true) => "Sblocca subito il processo (SIGCONT).",
            (Language::English, false) => {
                "Temporarily suspend target process (SIGSTOP) to inspect fast counters. Auto-resumes safely on exit."
            }
            (Language::English, true) => "Resume target process immediately (SIGCONT).",
        }
    }

    pub fn money_paused_banner(&self) -> &'static str {
        match self {
            Language::Italian => {
                "PROCESSO IN PAUSA (SIGSTOP) — premi 'Riprendi Gioco' quando hai finito."
            }
            Language::English => "PROCESS PAUSED (SIGSTOP) — click 'Resume Game' when ready.",
        }
    }

    pub fn money_auto_hint(&self) -> &'static str {
        match self {
            Language::Italian => {
                "Nessun numero necessario: OxideScan legge la RAM a blocchi e isola da solo i contatori in movimento."
            }
            Language::English => {
                "No number needed: OxideScan scans RAM in rolling batches and isolates moving currency automatically."
            }
        }
    }

    pub fn money_tracking_status(&self, count: usize) -> String {
        match self {
            Language::Italian => format!("Monitoraggio live: {} candidati", count),
            Language::English => format!("Live tracking: {} candidates", count),
        }
    }

    pub fn money_watch_spend_btn(&self) -> &'static str {
        match self {
            Language::Italian => "Rileva Spesa",
            Language::English => "Watch for Spend",
        }
    }

    pub fn money_watch_spend_tooltip(&self) -> &'static str {
        match self {
            Language::Italian => {
                "Attiva e poi compra qualcosa nel gioco: il candidato che cala di colpo salirà al 1° posto (99%)."
            }
            Language::English => {
                "Enable this, then spend any amount in-game: the matching address that drops jumps straight to #1 (99%)."
            }
        }
    }

    pub fn money_refine_dropped(&self) -> &'static str {
        match self {
            Language::Italian => "Appena sceso",
            Language::English => "Just Dropped",
        }
    }

    pub fn money_refine_growing(&self) -> &'static str {
        match self {
            Language::Italian => "In crescita",
            Language::English => "Still Growing",
        }
    }

    pub fn money_refine_unchanged(&self) -> &'static str {
        match self {
            Language::Italian => "Fermo",
            Language::English => "Unchanged",
        }
    }

    pub fn money_refine_narrow(&self) -> &'static str {
        match self {
            Language::Italian => "Filtra per valore",
            Language::English => "Narrow by Value",
        }
    }

    pub fn money_reset_btn(&self) -> &'static str {
        "Reset"
    }

    pub fn money_col_match(&self) -> &'static str {
        match self {
            Language::Italian => "Affidabilità",
            Language::English => "Confidence",
        }
    }

    pub fn money_col_rate(&self) -> &'static str {
        match self {
            Language::Italian => "Velocità",
            Language::English => "Rate",
        }
    }

    pub fn money_col_actions(&self) -> &'static str {
        match self {
            Language::Italian => "Modifica Rapida",
            Language::English => "Quick Edit",
        }
    }

    pub fn money_set_btn(&self) -> &'static str {
        match self {
            Language::Italian => "Imposta",
            Language::English => "Set",
        }
    }

    pub fn money_spend_badge(&self) -> &'static str {
        match self {
            Language::Italian => "SPESA!",
            Language::English => "SPEND!",
        }
    }

    pub fn money_timer_hint(&self) -> &'static str {
        match self {
            Language::Italian => "timer/FPS?",
            Language::English => "timer/FPS?",
        }
    }

    pub fn money_empty_hint(&self) -> &'static str {
        match self {
            Language::Italian => {
                "Seleziona un gioco in alto, inserisci un valore approssimativo (es. 15K) o scegli 'Automatico' e premi Avvia Scan Soldi."
            }
            Language::English => {
                "Select a game above, enter an approximate value (e.g. 15K) or pick 'Auto-Detect', then click Start Money Scan."
            }
        }
    }

    pub fn money_added_to_cheat_list(&self, addr: usize) -> String {
        match self {
            Language::Italian => format!("Indirizzo 0x{:X} aggiunto alla Cheat List!", addr),
            Language::English => format!("Address 0x{:X} added to Cheat List!", addr),
        }
    }

    pub fn money_wrote_value(&self, addr: usize, val: &str) -> String {
        match self {
            Language::Italian => format!("Valore {} scritto all'indirizzo 0x{:X}.", val, addr),
            Language::English => format!("Wrote value {} to address 0x{:X}.", val, addr),
        }
    }

    pub fn money_invalid_input_err(&self) -> &'static str {
        match self {
            Language::Italian => {
                "Valore non valido — usa esempi come 1500, 14.3K, 2.5M o un range 10K-15K."
            }
            Language::English => {
                "Invalid amount — use formats like 1500, 14.3K, 2.5M, or a range 10K-15K."
            }
        }
    }

    pub fn money_no_moving_warning(&self) -> &'static str {
        match self {
            Language::Italian => {
                "Nessun valore in movimento rilevato in questo processo: assicurati che il gioco non sia in pausa e di aver scelto il processo con più RAM (es. -Win64-Shipping.exe)."
            }
            Language::English => {
                "No changing values detected in this process: make sure the game is not paused and that you selected the largest-RAM game process (e.g. -Win64-Shipping.exe)."
            }
        }
    }

    pub fn money_lock_order_btn(&self, locked: bool) -> &'static str {
        match (self, locked) {
            (Language::Italian, false) => "Blocca Ordine",
            (Language::Italian, true) => "Ordine Bloccato",
            (Language::English, false) => "Lock Order",
            (Language::English, true) => "Order Locked",
        }
    }

    pub fn money_lock_order_tooltip(&self) -> &'static str {
        match self {
            Language::Italian => {
                "Ferma il riordino automatico delle righe (si congela già da solo quando passi il mouse sulla tabella)."
            }
            Language::English => {
                "Freeze automatic row re-sorting (order also auto-pauses while hovering the table)."
            }
        }
    }

    pub fn money_sort_now_btn(&self) -> &'static str {
        match self {
            Language::Italian => "Riordina",
            Language::English => "Sort Now",
        }
    }

    pub fn money_order_paused_hint(&self) -> &'static str {
        match self {
            Language::Italian => "(ordine fermo)",
            Language::English => "(order paused)",
        }
    }

    pub fn money_table_filter_hint(&self) -> &'static str {
        match self {
            Language::Italian => "Filtra cifra/indirizzo...",
            Language::English => "Filter value/addr...",
        }
    }
}
