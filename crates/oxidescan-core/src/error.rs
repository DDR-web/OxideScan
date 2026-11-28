use thiserror::Error;

pub type Result<T> = std::result::Result<T, CoreError>;

#[derive(Debug, Error)]
pub enum CoreError {
    #[error("Processo non trovato (PID: {0})")]
    ProcessNotFound(u32),

    #[error(
        "Permesso negato durante l'accesso al PID {pid} (ptrace_scope={ptrace_scope}). \
         Suggerimento: esegui `sudo setcap cap_sys_ptrace+ep <eseguibile>` oppure imposta \
         temporaneamente `echo 0 | sudo tee /proc/sys/kernel/yama/ptrace_scope`."
    )]
    PermissionDenied { pid: u32, ptrace_scope: u8 },

    #[error("Errore nel parsing di /proc/{pid}/maps alla riga: {line}")]
    MapsParseError { pid: u32, line: String },

    #[error("Lettura memoria parziale o fallita all'indirizzo 0x{address:X} ({requested} byte richiesti, {transferred} letti): {reason}")]
    MemoryReadFailed {
        address: usize,
        requested: usize,
        transferred: usize,
        reason: String,
    },

    #[error("Scrittura memoria fallita all'indirizzo 0x{address:X} ({requested} byte richiesti, {transferred} scritti): {reason}")]
    MemoryWriteFailed {
        address: usize,
        requested: usize,
        transferred: usize,
        reason: String,
    },

    #[error("Valore di input non valido per il tipo {value_type}: {input}")]
    InvalidValueInput { value_type: String, input: String },

    #[error("Operazione di scansione non valida: {0}")]
    InvalidScanOperation(String),

    #[error("Errore di I/O del sistema operativo: {0}")]
    Io(#[from] std::io::Error),
}
