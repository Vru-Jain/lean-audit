//! Wall time and peak memory per stage.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StageResource {
    pub stage: String,
    pub wall_ms: u64,
    pub peak_rss_bytes: Option<u64>,
}

/// Peak resident memory of this process so far.
#[cfg(windows)]
pub fn peak_rss_bytes() -> Option<u64> {
    use windows_sys::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    let mut c: PROCESS_MEMORY_COUNTERS = unsafe { std::mem::zeroed() };
    c.cb = std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
    // SAFETY: `c` is a correctly sized, writable PROCESS_MEMORY_COUNTERS for the current process.
    let ok = unsafe { GetProcessMemoryInfo(GetCurrentProcess(), &mut c, c.cb) };
    (ok != 0).then_some(c.PeakWorkingSetSize as u64)
}

/// Peak resident memory of this process so far.
#[cfg(unix)]
pub fn peak_rss_bytes() -> Option<u64> {
    let mut r: libc::rusage = unsafe { std::mem::zeroed() };
    // SAFETY: `r` is a writable rusage struct.
    if unsafe { libc::getrusage(libc::RUSAGE_SELF, &mut r) } != 0 {
        return None;
    }
    let v = r.ru_maxrss as u64;
    // macOS reports bytes, Linux kilobytes.
    Some(if cfg!(target_os = "macos") { v } else { v * 1024 })
}

/// Runs `f`, appending its wall time and the process's peak memory so far under `stage`.
pub fn timed<T>(stage: &str, out: &mut Vec<StageResource>, f: impl FnOnce() -> T) -> T {
    let start = std::time::Instant::now();
    let v = f();
    out.push(StageResource {
        stage: stage.to_string(),
        wall_ms: start.elapsed().as_millis() as u64,
        peak_rss_bytes: peak_rss_bytes(),
    });
    v
}
