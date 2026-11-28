//! Astrazione `MemoryReader` / `MemoryWriter`, parser `/proc/[pid]/maps`
//! e backend Linux `process_vm_readv` / `process_vm_writev`.

use std::fs;
use std::io::{ErrorKind, IoSlice, IoSliceMut};

#[cfg(target_os = "linux")]
use nix::errno::Errno;
#[cfg(target_os = "linux")]
use nix::sys::uio::{process_vm_readv, process_vm_writev, RemoteIoVec};
#[cfg(target_os = "linux")]
use nix::unistd::Pid;

use crate::error::{CoreError, Result};
use crate::process::check_ptrace_scope;

pub const DEFAULT_CHUNK_SIZE: usize = 256 * 1024; // 256 KB

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RegionPerms {
    pub read: bool,
    pub write: bool,
    pub execute: bool,
    pub private: bool,
}

impl RegionPerms {
    pub fn from_maps_token(token: &str) -> Option<Self> {
        let bytes = token.as_bytes();
        if bytes.len() < 4 {
            return None;
        }
        Some(Self {
            read: bytes[0] == b'r',
            write: bytes[1] == b'w',
            execute: bytes[2] == b'x',
            private: bytes[3] == b'p',
        })
    }

    #[inline]
    pub fn is_rw_private(&self) -> bool {
        self.read && self.write && self.private
    }

    pub fn as_str_code(&self) -> String {
        format!(
            "{}{}{}{}",
            if self.read { 'r' } else { '-' },
            if self.write { 'w' } else { '-' },
            if self.execute { 'x' } else { '-' },
            if self.private { 'p' } else { 's' },
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RegionCategory {
    Heap,
    Stack,
    Anonymous,
    ExecutableOrLib,
    SystemSpecial,
    DeviceOrNonScannable,
}

impl RegionCategory {
    pub fn label(&self) -> &'static str {
        match self {
            RegionCategory::Heap => "Heap",
            RegionCategory::Stack => "Stack",
            RegionCategory::Anonymous => "Anonymous",
            RegionCategory::ExecutableOrLib => "Module / Binary",
            RegionCategory::SystemSpecial => "Kernel Special",
            RegionCategory::DeviceOrNonScannable => "Device / Shared",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemoryRegion {
    pub start: usize,
    pub end: usize,
    pub perms: RegionPerms,
    pub offset: u64,
    pub dev: String,
    pub inode: u64,
    pub pathname: Option<String>,
    pub category: RegionCategory,
}

impl MemoryRegion {
    #[inline]
    pub fn size(&self) -> usize {
        self.end.saturating_sub(self.start)
    }

    /// Indica se la regione è idonea per la scansione dei dati (`rw-p` su Heap, Stack, Anonymous o BSS/Data modulo).
    #[inline]
    pub fn is_scannable_rw(&self) -> bool {
        self.perms.is_rw_private()
            && self.size() > 0
            && matches!(
                self.category,
                RegionCategory::Heap
                    | RegionCategory::Stack
                    | RegionCategory::Anonymous
                    | RegionCategory::ExecutableOrLib
            )
    }
}

fn classify_region(pathname: Option<&str>) -> RegionCategory {
    match pathname {
        None => RegionCategory::Anonymous,
        Some(path) => {
            if path == "[heap]" || path.starts_with("[heap:") {
                RegionCategory::Heap
            } else if path == "[stack]" || path.starts_with("[stack:") {
                RegionCategory::Stack
            } else if path.starts_with('[') {
                // [vdso], [vvar], [vsyscall], [anon:...], ecc.
                if path.starts_with("[anon") {
                    RegionCategory::Anonymous
                } else {
                    RegionCategory::SystemSpecial
                }
            } else if path.starts_with("/dev/")
                || path.starts_with("/sys/")
                || path.starts_with("/proc/")
            {
                RegionCategory::DeviceOrNonScannable
            } else {
                RegionCategory::ExecutableOrLib
            }
        }
    }
}

/// Effettua il parsing del contenuto di `/proc/[pid]/maps`.
pub fn parse_proc_maps(pid: u32, content: &str) -> Result<Vec<MemoryRegion>> {
    let mut regions = Vec::new();

    for raw_line in content.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }

        let mut parts = line.split_whitespace();
        let range_str = parts.next().ok_or_else(|| CoreError::MapsParseError {
            pid,
            line: raw_line.to_string(),
        })?;
        let perms_str = parts.next().ok_or_else(|| CoreError::MapsParseError {
            pid,
            line: raw_line.to_string(),
        })?;
        let offset_str = parts.next().ok_or_else(|| CoreError::MapsParseError {
            pid,
            line: raw_line.to_string(),
        })?;
        let dev_str = parts.next().ok_or_else(|| CoreError::MapsParseError {
            pid,
            line: raw_line.to_string(),
        })?;
        let inode_str = parts.next().ok_or_else(|| CoreError::MapsParseError {
            pid,
            line: raw_line.to_string(),
        })?;

        let (start_hex, end_hex) =
            range_str
                .split_once('-')
                .ok_or_else(|| CoreError::MapsParseError {
                    pid,
                    line: raw_line.to_string(),
                })?;

        let start =
            usize::from_str_radix(start_hex, 16).map_err(|_| CoreError::MapsParseError {
                pid,
                line: raw_line.to_string(),
            })?;
        let end = usize::from_str_radix(end_hex, 16).map_err(|_| CoreError::MapsParseError {
            pid,
            line: raw_line.to_string(),
        })?;

        let perms =
            RegionPerms::from_maps_token(perms_str).ok_or_else(|| CoreError::MapsParseError {
                pid,
                line: raw_line.to_string(),
            })?;

        let offset =
            u64::from_str_radix(offset_str, 16).map_err(|_| CoreError::MapsParseError {
                pid,
                line: raw_line.to_string(),
            })?;

        let inode = inode_str
            .parse::<u64>()
            .map_err(|_| CoreError::MapsParseError {
                pid,
                line: raw_line.to_string(),
            })?;

        let remaining: Vec<&str> = parts.collect();
        let pathname = if remaining.is_empty() {
            None
        } else {
            Some(remaining.join(" "))
        };

        let category = classify_region(pathname.as_deref());

        regions.push(MemoryRegion {
            start,
            end,
            perms,
            offset,
            dev: dev_str.to_string(),
            inode,
            pathname,
            category,
        });
    }

    Ok(regions)
}

/// Legge e interpreta `/proc/[pid]/maps` per un processo Linux.
pub fn read_process_maps(pid: u32) -> Result<Vec<MemoryRegion>> {
    let path = format!("/proc/{}/maps", pid);
    let content = fs::read_to_string(&path).map_err(|err| match err.kind() {
        ErrorKind::NotFound => CoreError::ProcessNotFound(pid),
        ErrorKind::PermissionDenied => CoreError::PermissionDenied {
            pid,
            ptrace_scope: check_ptrace_scope().scope,
        },
        _ => CoreError::Io(err),
    })?;

    parse_proc_maps(pid, &content)
}

/// Trait OS-agnostico per la lettura della memoria di un processo (predisposto per Linux & Windows).
pub trait MemoryReader: Send + Sync {
    fn pid(&self) -> u32;
    fn chunk_size(&self) -> usize;
    fn regions(&self) -> Result<Vec<MemoryRegion>>;
    fn scannable_regions(&self) -> Result<Vec<MemoryRegion>> {
        Ok(self
            .regions()?
            .into_iter()
            .filter(|r| r.is_scannable_rw())
            .collect())
    }
    fn read_bytes(&self, address: usize, buf: &mut [u8]) -> Result<usize>;
    fn read_exact(&self, address: usize, buf: &mut [u8]) -> Result<()>;
}

/// Trait OS-agnostico per la scrittura nella memoria di un processo.
pub trait MemoryWriter: Send + Sync {
    fn write_bytes(&self, address: usize, data: &[u8]) -> Result<usize>;
    fn write_all(&self, address: usize, data: &[u8]) -> Result<()>;
}

/// Implementazione Linux ad alte prestazioni basata sulle syscall `process_vm_readv` e `process_vm_writev`.
#[derive(Debug, Clone)]
pub struct ProcessVmIo {
    pid: u32,
    chunk_size: usize,
}

impl ProcessVmIo {
    pub fn new(pid: u32) -> Self {
        Self::with_chunk_size(pid, DEFAULT_CHUNK_SIZE)
    }

    pub fn with_chunk_size(pid: u32, chunk_size: usize) -> Self {
        Self {
            pid,
            chunk_size: chunk_size.max(4096),
        }
    }

    #[cfg(target_os = "linux")]
    fn map_nix_read_err(
        &self,
        address: usize,
        requested: usize,
        transferred: usize,
        err: Errno,
    ) -> CoreError {
        match err {
            Errno::ESRCH => CoreError::ProcessNotFound(self.pid),
            Errno::EPERM | Errno::EACCES => CoreError::PermissionDenied {
                pid: self.pid,
                ptrace_scope: check_ptrace_scope().scope,
            },
            _ => CoreError::MemoryReadFailed {
                address,
                requested,
                transferred,
                reason: err.to_string(),
            },
        }
    }

    #[cfg(target_os = "linux")]
    fn map_nix_write_err(
        &self,
        address: usize,
        requested: usize,
        transferred: usize,
        err: Errno,
    ) -> CoreError {
        match err {
            Errno::ESRCH => CoreError::ProcessNotFound(self.pid),
            Errno::EPERM | Errno::EACCES => CoreError::PermissionDenied {
                pid: self.pid,
                ptrace_scope: check_ptrace_scope().scope,
            },
            _ => CoreError::MemoryWriteFailed {
                address,
                requested,
                transferred,
                reason: err.to_string(),
            },
        }
    }
}

impl MemoryReader for ProcessVmIo {
    fn pid(&self) -> u32 {
        self.pid
    }

    fn chunk_size(&self) -> usize {
        self.chunk_size
    }

    fn regions(&self) -> Result<Vec<MemoryRegion>> {
        read_process_maps(self.pid)
    }

    fn read_bytes(&self, address: usize, buf: &mut [u8]) -> Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }

        #[cfg(target_os = "linux")]
        {
            let target_pid = Pid::from_raw(self.pid as i32);
            let mut total_read = 0usize;

            for chunk in buf.chunks_mut(self.chunk_size) {
                let current_addr = address + total_read;
                let chunk_len = chunk.len();
                let mut local_iov = [IoSliceMut::new(chunk)];
                let remote_iov = [RemoteIoVec {
                    base: current_addr,
                    len: chunk_len,
                }];

                match process_vm_readv(target_pid, &mut local_iov, &remote_iov) {
                    Ok(n) => {
                        total_read += n;
                        if n < chunk_len {
                            break;
                        }
                    }
                    Err(err) => {
                        if total_read > 0 {
                            return Ok(total_read);
                        }
                        return Err(self.map_nix_read_err(address, buf.len(), total_read, err));
                    }
                }
            }

            Ok(total_read)
        }

        #[cfg(not(target_os = "linux"))]
        {
            let _ = address;
            Err(CoreError::InvalidScanOperation(
                "ProcessVmIo è supportato solo su Linux".into(),
            ))
        }
    }

    fn read_exact(&self, address: usize, buf: &mut [u8]) -> Result<()> {
        let n = self.read_bytes(address, buf)?;
        if n != buf.len() {
            return Err(CoreError::MemoryReadFailed {
                address,
                requested: buf.len(),
                transferred: n,
                reason: "Lettura incompleta dal processo target".into(),
            });
        }
        Ok(())
    }
}

impl MemoryWriter for ProcessVmIo {
    fn write_bytes(&self, address: usize, data: &[u8]) -> Result<usize> {
        if data.is_empty() {
            return Ok(0);
        }

        #[cfg(target_os = "linux")]
        {
            let target_pid = Pid::from_raw(self.pid as i32);
            let mut total_written = 0usize;

            for chunk in data.chunks(self.chunk_size) {
                let current_addr = address + total_written;
                let chunk_len = chunk.len();
                let local_iov = [IoSlice::new(chunk)];
                let remote_iov = [RemoteIoVec {
                    base: current_addr,
                    len: chunk_len,
                }];

                match process_vm_writev(target_pid, &local_iov, &remote_iov) {
                    Ok(n) => {
                        total_written += n;
                        if n < chunk_len {
                            break;
                        }
                    }
                    Err(err) => {
                        if total_written > 0 {
                            return Ok(total_written);
                        }
                        return Err(self.map_nix_write_err(
                            address,
                            data.len(),
                            total_written,
                            err,
                        ));
                    }
                }
            }

            Ok(total_written)
        }

        #[cfg(not(target_os = "linux"))]
        {
            let _ = address;
            Err(CoreError::InvalidScanOperation(
                "ProcessVmIo è supportato solo su Linux".into(),
            ))
        }
    }

    fn write_all(&self, address: usize, data: &[u8]) -> Result<()> {
        let n = self.write_bytes(address, data)?;
        if n != data.len() {
            return Err(CoreError::MemoryWriteFailed {
                address,
                requested: data.len(),
                transferred: n,
                reason: "Scrittura incompleta nel processo target".into(),
            });
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    const SAMPLE_MAPS: &str = "\
55d8f0100000-55d8f0125000 r--p 00000000 08:02 131074 /usr/bin/game_bin
55d8f0125000-55d8f0190000 r-xp 00025000 08:02 131074 /usr/bin/game_bin
55d8f0191000-55d8f0195000 rw-p 00090000 08:02 131074 /usr/bin/game_bin
55d8f1200000-55d8f1450000 rw-p 00000000 00:00 0      [heap]
7f9a10000000-7f9a10200000 rw-p 00000000 00:00 0 
7f9a10200000-7f9a10210000 rw-s 00000000 00:0e 12345  /dev/dri/renderD128
7ffd8a100000-7ffd8a121000 rw-p 00000000 00:00 0      [stack]
7ffd8a1d0000-7ffd8a1d4000 r--p 00000000 00:00 0      [vvar]
7ffd8a1d4000-7ffd8a1d6000 r-xp 00000000 00:00 0      [vdso]
";

    #[test]
    fn parses_proc_maps_lines_and_identifies_scannable_rw_regions() {
        let regions = parse_proc_maps(14083, SAMPLE_MAPS).expect("should parse sample maps");
        assert_eq!(regions.len(), 9);

        let scannable: Vec<_> = regions.iter().filter(|r| r.is_scannable_rw()).collect();
        // Le regioni rw-p scansionabili sono:
        // 1) /usr/bin/game_bin data/bss (rw-p)
        // 2) [heap] (rw-p)
        // 3) anonymous mapping (rw-p)
        // 4) [stack] (rw-p)
        assert_eq!(scannable.len(), 4);
        assert_eq!(scannable[1].category, RegionCategory::Heap);
        assert_eq!(scannable[1].size(), 0x250000);
        assert_eq!(scannable[2].category, RegionCategory::Anonymous);
        assert_eq!(scannable[3].category, RegionCategory::Stack);
    }

    #[test]
    fn reads_and_writes_own_process_memory_via_process_vm_io() {
        let pid = std::process::id();
        let io = ProcessVmIo::new(pid);

        let target = AtomicU64::new(0xDEAD_BEEF_CAFE_BABEu64);
        let addr = &target as *const AtomicU64 as usize;

        let mut read_buf = [0u8; 8];
        io.read_exact(addr, &mut read_buf)
            .expect("process_vm_readv on self should succeed");
        assert_eq!(u64::from_ne_bytes(read_buf), 0xDEAD_BEEF_CAFE_BABEu64);

        let new_val: u64 = 1337_9999;
        io.write_all(addr, &new_val.to_ne_bytes())
            .expect("process_vm_writev on self should succeed");
        assert_eq!(target.load(Ordering::SeqCst), 1337_9999);
    }

    #[test]
    fn reads_large_buffer_across_multiple_chunks_via_process_vm_io() {
        let pid = std::process::id();
        // Configura chunk_size a 64 KB e leggi 256 KB
        let io = ProcessVmIo::with_chunk_size(pid, 64 * 1024);

        let source: Vec<u8> = (0..(256 * 1024)).map(|i| (i % 251) as u8).collect();
        let addr = source.as_ptr() as usize;

        let mut dest = vec![0u8; source.len()];
        io.read_exact(addr, &mut dest)
            .expect("chunked process_vm_readv should read entire 256KB buffer");
        assert_eq!(source, dest);
    }
}
