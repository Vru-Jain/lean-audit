//! Wall time and peak memory per stage.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StageResource {
    pub stage: String,
    pub wall_ms: u64,
    pub peak_rss_bytes: Option<u64>,
    /// Peak memory of the largest process lean-audit has started so far (Lake, Lean, lean4export): a running maximum
    /// over the whole run, not this stage's own. On Windows it also covers lean-audit itself.
    #[serde(default)]
    pub children_peak_bytes: Option<u64>,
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

#[cfg(windows)]
static JOB: std::sync::OnceLock<usize> = std::sync::OnceLock::new();

/// Puts this process in a Windows job object, so every process it starts from now on, and theirs, is counted by
/// `children_peak_bytes`. Call before starting the first child. Nothing to do elsewhere.
pub fn track_children() {
    #[cfg(windows)]
    JOB.get_or_init(|| {
        use windows_sys::Win32::System::JobObjects::{AssignProcessToJobObject, CreateJobObjectW};
        use windows_sys::Win32::System::Threading::GetCurrentProcess;
        // SAFETY: null attributes and name create an anonymous job; the handle is kept for the process's life.
        let job = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
        // SAFETY: `job` is a valid job handle and GetCurrentProcess returns this process's pseudo-handle.
        let ok = !job.is_null() && unsafe { AssignProcessToJobObject(job, GetCurrentProcess()) } != 0;
        if ok {
            job as usize
        } else {
            0
        }
    });
}

/// Peak memory of the largest process started since `track_children`. On Windows it is the job's peak commit per
/// process, which also covers lean-audit itself; during `prepare` that is far below Lean's.
#[cfg(windows)]
pub fn children_peak_bytes() -> Option<u64> {
    use windows_sys::Win32::System::JobObjects::{
        JobObjectExtendedLimitInformation, QueryInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
    };
    let job = *JOB.get().filter(|j| **j != 0)?;
    let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = unsafe { std::mem::zeroed() };
    let len = std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32;
    // SAFETY: `info` is a correctly sized, writable JOBOBJECT_EXTENDED_LIMIT_INFORMATION and `job` a live handle.
    let ok = unsafe {
        QueryInformationJobObject(
            job as _,
            JobObjectExtendedLimitInformation,
            &mut info as *mut _ as *mut _,
            len,
            std::ptr::null_mut(),
        )
    };
    (ok != 0 && info.PeakProcessMemoryUsed > 0).then_some(info.PeakProcessMemoryUsed as u64)
}

/// Peak resident memory of the largest child process waited for so far, grandchildren included.
#[cfg(unix)]
pub fn children_peak_bytes() -> Option<u64> {
    let mut r: libc::rusage = unsafe { std::mem::zeroed() };
    // SAFETY: `r` is a writable rusage struct.
    if unsafe { libc::getrusage(libc::RUSAGE_CHILDREN, &mut r) } != 0 || r.ru_maxrss <= 0 {
        return None;
    }
    let v = r.ru_maxrss as u64;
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
        children_peak_bytes: children_peak_bytes(),
    });
    v
}
