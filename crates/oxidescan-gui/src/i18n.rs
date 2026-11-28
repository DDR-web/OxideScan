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
}
