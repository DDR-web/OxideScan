//! Worker asincrono in background per il freeze continuo dei valori nella Cheat List.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

use crossbeam_channel::{unbounded, Receiver, RecvTimeoutError, Sender};

use crate::memory::{MemoryWriter, ProcessVmIo};
use crate::types::ScanValue;

pub const DEFAULT_FREEZE_INTERVAL_MS: u64 = 50;

#[derive(Debug, Clone, PartialEq)]
pub struct FrozenTarget {
    pub id: u64,
    pub address: usize,
    pub value: ScanValue,
    pub active: bool,
}

#[derive(Debug, Clone)]
pub enum FreezerCommand {
    SetPid(Option<u32>),
    SetIntervalMs(u64),
    SyncTargets(Vec<FrozenTarget>),
    Shutdown,
}

pub struct FreezerHandle {
    tx: Sender<FreezerCommand>,
    cycles: Arc<AtomicU64>,
}

impl FreezerHandle {
    /// Avvia il worker thread dedicato per il freeze loop a bassa latenza.
    /// Quando `initial_pid` è `None`, il worker rimane inattivo finché non viene selezionato un processo target.
    pub fn spawn(initial_pid: Option<u32>, interval_ms: u64) -> Self {
        let (tx, rx) = unbounded();
        let cycles = Arc::new(AtomicU64::new(0));
        let cycles_clone = Arc::clone(&cycles);

        std::thread::Builder::new()
            .name("oxidescan-freezer".into())
            .spawn(move || {
                run_freezer_worker(rx, initial_pid, interval_ms.max(5), cycles_clone);
            })
            .expect("failed to spawn oxidescan-freezer background worker");

        Self { tx, cycles }
    }

    pub fn set_pid(&self, pid: Option<u32>) {
        let _ = self.tx.send(FreezerCommand::SetPid(pid));
    }

    pub fn set_interval_ms(&self, interval_ms: u64) {
        let _ = self
            .tx
            .send(FreezerCommand::SetIntervalMs(interval_ms.max(5)));
    }

    pub fn sync_targets(&self, targets: Vec<FrozenTarget>) {
        let _ = self.tx.send(FreezerCommand::SyncTargets(targets));
    }

    pub fn completed_cycles(&self) -> u64 {
        self.cycles.load(Ordering::Relaxed)
    }
}

impl Drop for FreezerHandle {
    fn drop(&mut self) {
        let _ = self.tx.send(FreezerCommand::Shutdown);
    }
}

fn run_freezer_worker(
    rx: Receiver<FreezerCommand>,
    initial_pid: Option<u32>,
    initial_interval_ms: u64,
    cycles: Arc<AtomicU64>,
) {
    let mut io = initial_pid.map(ProcessVmIo::new);
    let mut interval = Duration::from_millis(initial_interval_ms);
    let mut targets: Vec<(usize, Vec<u8>)> = Vec::new();

    loop {
        match rx.recv_timeout(interval) {
            Ok(cmd) => {
                if handle_command(cmd, &mut io, &mut interval, &mut targets) {
                    break;
                }
                // Drena eventuali altri comandi accodati prima di scrivere in memoria
                while let Ok(next_cmd) = rx.try_recv() {
                    if handle_command(next_cmd, &mut io, &mut interval, &mut targets) {
                        return;
                    }
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }

        if let Some(writer) = io.as_ref() {
            if !targets.is_empty() {
                for (addr, bytes) in &targets {
                    let _ = writer.write_all(*addr, bytes);
                }
                cycles.fetch_add(1, Ordering::Relaxed);
            }
        }
    }
}

fn handle_command(
    cmd: FreezerCommand,
    io: &mut Option<ProcessVmIo>,
    interval: &mut Duration,
    targets: &mut Vec<(usize, Vec<u8>)>,
) -> bool {
    match cmd {
        FreezerCommand::SetPid(pid) => {
            *io = pid.map(ProcessVmIo::new);
            false
        }
        FreezerCommand::SetIntervalMs(ms) => {
            *interval = Duration::from_millis(ms.max(5));
            false
        }
        FreezerCommand::SyncTargets(list) => {
            *targets = list
                .into_iter()
                .filter(|t| t.active)
                .map(|t| (t.address, t.value.to_bytes()))
                .collect();
            false
        }
        FreezerCommand::Shutdown => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicU32;

    #[test]
    fn freezer_worker_continuously_restores_modified_memory_value() {
        let pid = std::process::id();
        let health = AtomicU32::new(100);
        let addr = &health as *const AtomicU32 as usize;

        let freezer = FreezerHandle::spawn(Some(pid), 10);
        freezer.sync_targets(vec![FrozenTarget {
            id: 1,
            address: addr,
            value: ScanValue::U32(999),
            active: true,
        }]);

        // Simula il gioco che abbassa la vita a 25: il freezer deve riportarla a 999
        health.store(25, Ordering::SeqCst);
        std::thread::sleep(Duration::from_millis(60));

        assert_eq!(health.load(Ordering::SeqCst), 999);
        assert!(freezer.completed_cycles() >= 1);
    }

    #[test]
    fn freezer_worker_does_not_write_when_no_pid_is_selected() {
        let health = AtomicU32::new(100);
        let addr = &health as *const AtomicU32 as usize;

        let freezer = FreezerHandle::spawn(None, 10);
        freezer.sync_targets(vec![FrozenTarget {
            id: 1,
            address: addr,
            value: ScanValue::U32(999),
            active: true,
        }]);

        std::thread::sleep(Duration::from_millis(45));
        assert_eq!(health.load(Ordering::SeqCst), 100);
        assert_eq!(freezer.completed_cycles(), 0);
    }
}
