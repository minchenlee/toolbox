//! What the machine has left: cores, 1-minute load, free memory and free disk.

use std::ffi::CString;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

use crate::config::Config;

pub struct Machine {
    pub cores: usize,
    pub load1: f64,
    pub mem_free_pct: u32,
    pub disk_free_gib: f64,
}

impl Machine {
    pub fn measure(cfg: &Config) -> Machine {
        Machine {
            cores: cores(),
            load1: load1(),
            mem_free_pct: mem_free_pct(),
            disk_free_gib: disk_free_gib(&cfg.disk_path),
        }
    }
}

pub fn cores() -> usize {
    std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1)
}

fn load1() -> f64 {
    let mut l = [0f64; 3];
    // SAFETY: getloadavg writes at most 3 doubles into the array.
    let n = unsafe { libc::getloadavg(l.as_mut_ptr(), 3) };
    if n < 1 {
        0.0
    } else {
        l[0]
    }
}

/// The share of memory the system can still hand out, in percent.
#[cfg(target_os = "macos")]
fn mem_free_pct() -> u32 {
    // kern.memorystatus_level is the percentage behind Activity Monitor's memory pressure.
    let mut v: libc::c_int = 0;
    let mut len = std::mem::size_of::<libc::c_int>();
    let name = c"kern.memorystatus_level";
    // SAFETY: v and len describe a valid c_int buffer.
    let r = unsafe {
        libc::sysctlbyname(
            name.as_ptr(),
            &mut v as *mut libc::c_int as *mut libc::c_void,
            &mut len,
            std::ptr::null_mut(),
            0,
        )
    };
    if r == 0 {
        v.clamp(0, 100) as u32
    } else {
        100
    }
}

#[cfg(not(target_os = "macos"))]
fn mem_free_pct() -> u32 {
    let s = std::fs::read_to_string("/proc/meminfo").unwrap_or_default();
    let get = |key: &str| {
        s.lines()
            .find_map(|l| l.strip_prefix(key))
            .and_then(|r| r.trim().trim_end_matches("kB").trim().parse::<u64>().ok())
    };
    match (get("MemAvailable:"), get("MemTotal:")) {
        (Some(a), Some(t)) if t > 0 => (a * 100 / t) as u32,
        _ => 100,
    }
}

/// Free space for an unprivileged user on the file system that holds `path`, in GiB.
/// Unknown (the path is gone, say) counts as plenty, so a broken setting never stops every job.
pub fn disk_free_gib(path: &Path) -> f64 {
    let Ok(c) = CString::new(path.as_os_str().as_bytes()) else {
        return f64::INFINITY;
    };
    #[cfg(target_os = "macos")]
    {
        // statvfs on macOS has 32-bit block counts; statfs does not.
        // SAFETY: statfs fills the zeroed struct; c is a valid C string.
        let mut st: libc::statfs = unsafe { std::mem::zeroed() };
        if unsafe { libc::statfs(c.as_ptr(), &mut st) } != 0 {
            return f64::INFINITY;
        }
        st.f_bavail as f64 * st.f_bsize as f64 / (1u64 << 30) as f64
    }
    #[cfg(not(target_os = "macos"))]
    {
        // SAFETY: statvfs fills the zeroed struct; c is a valid C string.
        let mut st: libc::statvfs = unsafe { std::mem::zeroed() };
        if unsafe { libc::statvfs(c.as_ptr(), &mut st) } != 0 {
            return f64::INFINITY;
        }
        st.f_bavail as f64 * st.f_frsize as f64 / (1u64 << 30) as f64
    }
}
