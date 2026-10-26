// SPDX-License-Identifier: MPL-2.0

pub struct Memory {
    pub total_bytes: u64,
    pub available_bytes: u64,
}

pub struct Snapshot {
    pub os: &'static str,
    pub architecture: &'static str,
    pub logical_processors: Option<u64>,
    pub memory: Option<Memory>,
    pub gpu_inventory: crate::gpu_inventory::Inventory,
}

pub fn capture() -> Snapshot {
    Snapshot {
        os: std::env::consts::OS,
        architecture: std::env::consts::ARCH,
        logical_processors: std::thread::available_parallelism()
            .ok()
            .and_then(|cores| u64::try_from(cores.get()).ok()),
        memory: platform_memory(),
        gpu_inventory: crate::gpu_inventory::capture(),
    }
}

#[cfg(target_os = "linux")]
fn platform_memory() -> Option<Memory> {
    use std::io::Read;

    const MAX_MEMINFO_BYTES: u64 = 16 * 1024;
    let file = std::fs::File::open("/proc/meminfo").ok()?;
    let mut text = String::new();
    file.take(MAX_MEMINFO_BYTES + 1)
        .read_to_string(&mut text)
        .ok()?;
    if text.len() as u64 > MAX_MEMINFO_BYTES {
        return None;
    }
    parse_meminfo(&text)
}

#[cfg(any(test, target_os = "linux"))]
fn parse_meminfo(text: &str) -> Option<Memory> {
    let mut total = None;
    let mut available = None;

    for line in text.lines() {
        if let Some(value) = line.strip_prefix("MemTotal:") {
            if total.is_some() {
                return None;
            }
            total = Some(parse_kib(value)?);
        } else if let Some(value) = line.strip_prefix("MemAvailable:") {
            if available.is_some() {
                return None;
            }
            available = Some(parse_kib(value)?);
        }
    }

    let total_bytes = total?;
    let available_bytes = available?;
    if total_bytes == 0 || available_bytes > total_bytes {
        return None;
    }
    Some(Memory {
        total_bytes,
        available_bytes,
    })
}

#[cfg(any(test, target_os = "linux"))]
fn parse_kib(raw: &str) -> Option<u64> {
    let mut words = raw.split_whitespace();
    let amount = words.next()?.parse::<u64>().ok()?;
    if words.next()? != "kB" || words.next().is_some() {
        return None;
    }
    amount.checked_mul(1024)
}

#[cfg(windows)]
#[repr(C)]
struct MemoryStatus {
    length: u32,
    memory_load: u32,
    total_phys: u64,
    avail_phys: u64,
    total_page_file: u64,
    avail_page_file: u64,
    total_virtual: u64,
    avail_virtual: u64,
    avail_extended_virtual: u64,
}

#[cfg(windows)]
#[link(name = "kernel32")]
extern "system" {
    fn GlobalMemoryStatusEx(status: *mut MemoryStatus) -> i32;
}

#[cfg(windows)]
fn platform_memory() -> Option<Memory> {
    // SAFETY: MemoryStatus has only integer fields; a zeroed value is valid.
    let mut status: MemoryStatus = unsafe { std::mem::zeroed() };
    status.length = std::mem::size_of::<MemoryStatus>() as u32;

    // SAFETY: status points to writable, correctly sized storage for this API call.
    if unsafe { GlobalMemoryStatusEx(&mut status) } == 0 {
        return None;
    }
    if status.total_phys == 0 || status.avail_phys > status.total_phys {
        return None;
    }
    Some(Memory {
        total_bytes: status.total_phys,
        available_bytes: status.avail_phys,
    })
}

#[cfg(not(any(target_os = "linux", windows)))]
fn platform_memory() -> Option<Memory> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_memory_bytes_without_rounding() {
        let memory = parse_meminfo("MemTotal: 8192 kB\nMemAvailable: 3072 kB\n").unwrap();
        assert_eq!(memory.total_bytes, 8_388_608);
        assert_eq!(memory.available_bytes, 3_145_728);
    }

    #[cfg(windows)]
    #[test]
    fn windows_memory_status_ffi_matches_documented_layout() {
        assert_eq!(std::mem::size_of::<MemoryStatus>(), 64);
        assert_eq!(std::mem::align_of::<MemoryStatus>(), 8);
    }

    #[test]
    fn rejects_ambiguous_or_invalid_kernel_values() {
        for sample in [
            "MemTotal: 100 kB\n",
            "MemTotal: -2 kB\nMemAvailable: 10 kB\n",
            "MemTotal: 10 kB\nMemAvailable: 11 kB\n",
            "MemTotal: 10 MB\nMemAvailable: 5 kB\n",
            "MemTotal: 10 kB\nMemTotal: 9 kB\nMemAvailable: 5 kB\n",
            "MemTotal: 18446744073709551615 kB\nMemAvailable: 1 kB\n",
        ] {
            assert!(parse_meminfo(sample).is_none(), "{sample}");
        }
    }
}
