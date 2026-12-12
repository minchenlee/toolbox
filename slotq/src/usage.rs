//! What the machine and each running job use right now: CPU and memory.
//!
//! slotq is not a daemon, so it cannot average CPU over time by itself. It reports cumulative counters
//! (CPU ticks for the machine, CPU seconds for a job) and the caller takes the difference between two
//! readings. `status --watch` does that for people; a program reading `status --json` does it itself.

use std::collections::HashMap;

/// Cumulative CPU ticks over all cores since boot. busy / total between two readings is the CPU share.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CpuTicks {
    pub busy: u64,
    pub total: u64,
}

impl CpuTicks {
    /// Percent of the whole machine busy between `before` and `self`; None if the counters went back.
    pub fn pct_since(&self, before: &CpuTicks) -> Option<f64> {
        let total = self.total.checked_sub(before.total)?;
        let busy = self.busy.checked_sub(before.busy)?;
        if total == 0 || busy > total {
            return None;
        }
        Some(busy as f64 * 100.0 / total as f64)
    }
}

/// Memory in bytes. "Used" is what the system cannot hand out without taking it from someone:
/// on macOS app memory + wired + compressed (as Activity Monitor shows it), on Linux MemTotal - MemAvailable.
#[derive(Clone, Copy, Debug)]
pub struct Memory {
    pub total: u64,
    pub used: u64,
}

/// One process, as far as the job tree needs it.
#[derive(Clone, Debug)]
pub struct Proc {
    pub pid: u32,
    pub ppid: u32,
    /// Bytes: phys_footprint on macOS, RSS on Linux.
    pub mem: u64,
    pub cpu_ns: u64,
}

/// What one job's processes use together.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Usage {
    pub procs: usize,
    pub mem: u64,
    pub cpu_ns: u64,
}

/// All processes we can see, indexed by parent, to sum a job's process tree.
pub struct Tree {
    procs: HashMap<u32, Proc>,
    children: HashMap<u32, Vec<u32>>,
}

impl Tree {
    pub fn take() -> Tree {
        Tree::from_procs(sys::procs())
    }

    pub fn from_procs(list: Vec<Proc>) -> Tree {
        let mut children: HashMap<u32, Vec<u32>> = HashMap::new();
        for p in &list {
            if p.ppid != p.pid {
                children.entry(p.ppid).or_default().push(p.pid);
            }
        }
        Tree { procs: list.into_iter().map(|p| (p.pid, p)).collect(), children }
    }

    /// The sum over `root` and every process below it, or None when `root` is gone.
    /// cpu_ns includes children already reaped, so it only grows while the tree holds together; a process that
    /// left the tree (a daemon that re-parented itself) is not counted.
    pub fn usage(&self, root: u32) -> Option<Usage> {
        self.procs.get(&root)?;
        let mut u = Usage { procs: 0, mem: 0, cpu_ns: 0 };
        let mut seen = std::collections::HashSet::new();
        let mut todo = vec![root];
        while let Some(pid) = todo.pop() {
            if !seen.insert(pid) {
                continue;
            }
            if let Some(p) = self.procs.get(&pid) {
                u.procs += 1;
                u.mem += p.mem;
                u.cpu_ns += p.cpu_ns;
            }
            if let Some(kids) = self.children.get(&pid) {
                todo.extend(kids.iter().copied());
            }
        }
        Some(u)
    }
}

pub fn cpu_ticks() -> Option<CpuTicks> {
    sys::cpu_ticks()
}

pub fn memory() -> Option<Memory> {
    sys::memory()
}

#[cfg(target_os = "macos")]
mod sys {
    use super::{CpuTicks, Memory, Proc};
    use std::sync::OnceLock;

    /// mach_host_self adds a reference each call; ask once so `status --watch` does not pile them up.
    fn host() -> libc::mach_port_t {
        static HOST: OnceLock<libc::mach_port_t> = OnceLock::new();
        // SAFETY: mach_host_self takes no arguments.
        *HOST.get_or_init(|| unsafe { mach_host_self() })
    }

    pub fn cpu_ticks() -> Option<CpuTicks> {
        // SAFETY: host_cpu_load_info is plain integers; zeroed is valid.
        let mut info: libc::host_cpu_load_info = unsafe { std::mem::zeroed() };
        let mut count = libc::HOST_CPU_LOAD_INFO_COUNT;
        // SAFETY: info and count describe a buffer of HOST_CPU_LOAD_INFO_COUNT integers.
        let r = unsafe {
            libc::host_statistics(
                host(),
                libc::HOST_CPU_LOAD_INFO,
                &mut info as *mut _ as libc::host_info_t,
                &mut count,
            )
        };
        if r != libc::KERN_SUCCESS {
            return None;
        }
        let t = info.cpu_ticks.map(u64::from);
        let busy =
            t[libc::CPU_STATE_USER as usize] + t[libc::CPU_STATE_SYSTEM as usize] + t[libc::CPU_STATE_NICE as usize];
        Some(CpuTicks { busy, total: busy + t[libc::CPU_STATE_IDLE as usize] })
    }

    pub fn memory() -> Option<Memory> {
        let mut total: u64 = 0;
        let mut len = std::mem::size_of::<u64>();
        // SAFETY: total and len describe a valid u64 buffer.
        let r = unsafe {
            libc::sysctlbyname(
                c"hw.memsize".as_ptr(),
                &mut total as *mut u64 as *mut libc::c_void,
                &mut len,
                std::ptr::null_mut(),
                0,
            )
        };
        if r != 0 || total == 0 {
            return None;
        }
        // SAFETY: vm_statistics64 is plain integers; zeroed is valid.
        let mut vm: libc::vm_statistics64 = unsafe { std::mem::zeroed() };
        let mut count = libc::HOST_VM_INFO64_COUNT;
        // SAFETY: vm and count describe a buffer of HOST_VM_INFO64_COUNT integers.
        let r = unsafe {
            libc::host_statistics64(host(), libc::HOST_VM_INFO64, &mut vm as *mut _ as libc::host_info64_t, &mut count)
        };
        if r != libc::KERN_SUCCESS {
            return None;
        }
        // SAFETY: vm_page_size is set by the system before main.
        let page = unsafe { libc::vm_page_size } as u64;
        let pages = (vm.internal_page_count as u64).saturating_sub(vm.purgeable_count as u64)
            + vm.wire_count as u64
            + vm.compressor_page_count as u64;
        Some(Memory { total, used: (pages * page).min(total) })
    }

    /// The layout of mach_timebase_info_data_t; libc's copy of it is deprecated.
    #[repr(C)]
    struct Timebase {
        numer: u32,
        denom: u32,
    }

    extern "C" {
        fn mach_timebase_info(info: *mut Timebase) -> libc::c_int;
        fn mach_host_self() -> libc::mach_port_t;
    }

    /// rusage times are in mach time units (nanoseconds on Intel, not on Apple silicon).
    fn ns_per_unit() -> (u64, u64) {
        static TB: OnceLock<(u64, u64)> = OnceLock::new();
        *TB.get_or_init(|| {
            let mut tb = Timebase { numer: 0, denom: 0 };
            // SAFETY: tb has the layout mach_timebase_info writes.
            if unsafe { mach_timebase_info(&mut tb) } != 0 || tb.denom == 0 {
                (1, 1)
            } else {
                (tb.numer as u64, tb.denom as u64)
            }
        })
    }

    fn info<T>(pid: i32, flavor: libc::c_int) -> Option<T> {
        // SAFETY: T is one of the plain proc_* structs; zeroed is valid.
        let mut v: T = unsafe { std::mem::zeroed() };
        let size = std::mem::size_of::<T>() as libc::c_int;
        // SAFETY: v is a buffer of `size` bytes for this flavor.
        let n = unsafe { libc::proc_pidinfo(pid, flavor, 0, &mut v as *mut T as *mut libc::c_void, size) };
        (n == size).then_some(v)
    }

    pub fn procs() -> Vec<Proc> {
        // SAFETY: a null buffer asks for the number of pids.
        let n = unsafe { libc::proc_listallpids(std::ptr::null_mut(), 0) };
        if n <= 0 {
            return Vec::new();
        }
        let mut pids = vec![0 as libc::pid_t; n as usize + 64];
        let bytes = (pids.len() * std::mem::size_of::<libc::pid_t>()) as libc::c_int;
        // SAFETY: pids is a buffer of `bytes` bytes.
        let n = unsafe { libc::proc_listallpids(pids.as_mut_ptr() as *mut libc::c_void, bytes) };
        if n <= 0 {
            return Vec::new();
        }
        pids.truncate((n as usize).min(pids.len()));
        let (numer, denom) = ns_per_unit();
        pids.into_iter()
            .filter(|&pid| pid > 0)
            .filter_map(|pid| {
                let bsd: libc::proc_bsdinfo = info(pid, libc::PROC_PIDTBSDINFO)?;
                // Another user's process gives no usage; it cannot be in our job tree anyway.
                // phys_footprint is Activity Monitor's "Memory" column: it counts compressed memory, RSS does not.
                // SAFETY: rusage_info_v2 is plain integers; zeroed is valid.
                let mut ru: libc::rusage_info_v2 = unsafe { std::mem::zeroed() };
                // SAFETY: ru is a buffer for flavor RUSAGE_INFO_V2.
                let ok = unsafe {
                    libc::proc_pid_rusage(pid, libc::RUSAGE_INFO_V2, &mut ru as *mut _ as *mut libc::rusage_info_t)
                } == 0;
                let (mem, cpu_ns) = if ok {
                    // Reaped children's time too, so a job's sum does not drop when a child exits.
                    let units = [ru.ri_user_time, ru.ri_system_time, ru.ri_child_user_time, ru.ri_child_system_time]
                        .iter()
                        .map(|&t| t as u128)
                        .sum::<u128>();
                    (ru.ri_phys_footprint, (units * numer as u128 / denom as u128) as u64)
                } else {
                    (0, 0)
                };
                Some(Proc { pid: pid as u32, ppid: bsd.pbi_ppid, mem, cpu_ns })
            })
            .collect()
    }
}

#[cfg(not(target_os = "macos"))]
mod sys {
    use super::{CpuTicks, Memory, Proc};

    pub fn cpu_ticks() -> Option<CpuTicks> {
        let s = std::fs::read_to_string("/proc/stat").ok()?;
        parse_proc_stat(&s)
    }

    /// The first line: cpu user nice system idle iowait irq softirq steal [guest guest_nice].
    /// guest time is already inside user, so only the first eight count.
    pub fn parse_proc_stat(s: &str) -> Option<CpuTicks> {
        let line = s.lines().find(|l| l.starts_with("cpu "))?;
        let v: Vec<u64> = line.split_whitespace().skip(1).take(8).filter_map(|x| x.parse().ok()).collect();
        if v.len() < 4 {
            return None;
        }
        let total: u64 = v.iter().sum();
        let idle = v[3] + v.get(4).copied().unwrap_or(0);
        Some(CpuTicks { busy: total - idle, total })
    }

    pub fn memory() -> Option<Memory> {
        let s = std::fs::read_to_string("/proc/meminfo").ok()?;
        let get = |key: &str| {
            s.lines()
                .find_map(|l| l.strip_prefix(key))
                .and_then(|r| r.trim().trim_end_matches("kB").trim().parse::<u64>().ok())
        };
        let total = get("MemTotal:")? * 1024;
        let avail = get("MemAvailable:")? * 1024;
        Some(Memory { total, used: total.saturating_sub(avail) })
    }

    pub fn procs() -> Vec<Proc> {
        // SAFETY: sysconf takes a constant.
        let tck = unsafe { libc::sysconf(libc::_SC_CLK_TCK) }.max(1) as u64;
        // SAFETY: sysconf takes a constant.
        let page = unsafe { libc::sysconf(libc::_SC_PAGESIZE) }.max(1) as u64;
        let Ok(dir) = std::fs::read_dir("/proc") else {
            return Vec::new();
        };
        dir.flatten()
            .filter_map(|e| e.file_name().to_str()?.parse::<u32>().ok())
            .filter_map(|pid| {
                let s = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
                parse_pid_stat(pid, &s, tck, page)
            })
            .collect()
    }

    /// /proc/<pid>/stat: "pid (comm) state ppid ...". comm may hold spaces and ')', so split after the last ')'.
    /// After it, field 4 (ppid) is index 1, utime 14 is 11, stime 15 is 12, cutime 16 is 13, cstime 17 is 14,
    /// rss 24 is 21. cutime and cstime are reaped children's, so a job's sum does not drop when a child exits.
    pub fn parse_pid_stat(pid: u32, s: &str, tck: u64, page: u64) -> Option<Proc> {
        let rest = &s[s.rfind(')')? + 1..];
        let f: Vec<&str> = rest.split_whitespace().collect();
        let n = |i: usize| f.get(i).and_then(|x| x.parse::<u64>().ok());
        let ticks = n(11)? + n(12)? + n(13)? + n(14)?;
        Some(Proc { pid, ppid: n(1)? as u32, mem: n(21)? * page, cpu_ns: ticks * 1_000_000_000 / tck })
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn proc_stat_counts_iowait_as_idle() {
            let t = parse_proc_stat("cpu  10 2 8 70 10 0 0 0 5 0\ncpu0 1 1 1 1\n").unwrap();
            assert_eq!(t.total, 100);
            assert_eq!(t.busy, 20);
        }

        #[test]
        fn pid_stat_survives_odd_command_names() {
            let s =
                "42 (a) b (c)) S 7 42 42 0 -1 4194560 100 0 0 0 250 50 0 0 20 0 1 0 100 1000 300 18446744073709551615";
            let p = parse_pid_stat(42, s, 100, 4096).unwrap();
            assert_eq!(p.ppid, 7);
            assert_eq!(p.cpu_ns, 3_000_000_000, "250 + 50 own ticks, 0 + 0 children's");
            assert_eq!(p.mem, 300 * 4096);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(pid: u32, ppid: u32, mem: u64) -> Proc {
        Proc { pid, ppid, mem, cpu_ns: mem * 10 }
    }

    #[test]
    fn a_job_counts_its_whole_tree_and_nothing_else() {
        let t = Tree::from_procs(vec![p(1, 0, 1), p(10, 1, 5), p(11, 10, 7), p(12, 11, 3), p(20, 1, 100)]);
        assert_eq!(t.usage(10), Some(Usage { procs: 3, mem: 15, cpu_ns: 150 }));
        assert_eq!(t.usage(99), None);
    }

    #[test]
    fn a_parent_loop_does_not_hang() {
        let t = Tree::from_procs(vec![p(0, 0, 1), p(5, 6, 1), p(6, 5, 1)]);
        assert_eq!(t.usage(5).map(|u| u.procs), Some(2));
        assert_eq!(t.usage(0).map(|u| u.procs), Some(1));
    }

    #[test]
    fn cpu_share_needs_counters_that_moved_forward() {
        let a = CpuTicks { busy: 100, total: 1000 };
        let b = CpuTicks { busy: 150, total: 1100 };
        assert_eq!(b.pct_since(&a), Some(50.0));
        assert_eq!(a.pct_since(&b), None);
        assert_eq!(a.pct_since(&a), None);
    }
}
