//! The machine's CPU and memory, for Settings → Server → Health. A container shares the
//! machine's kernel, and `/proc/stat` and `/proc/meminfo` aren't kept per container, so
//! reading them from inside Docker gives the whole VPS with nothing more to set up.

use std::{sync::Mutex, time::Duration};

use klue_engine::remote::Host;

/// How often the CPU is measured; what Health shows is the use over the last such stretch.
const EVERY: Duration = Duration::from_secs(10);

static CPU: Mutex<Option<f32>> = Mutex::new(None);

/// Time the cores spent busy and in all, since the machine started.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Times {
    busy: u64,
    all: u64,
}

/// The first line of `/proc/stat`, `cpu  user nice system idle iowait irq softirq steal …`,
/// and how many cores follow it. Guest time is part of user time already, so it's left out.
fn parse_stat(text: &str) -> Option<(Times, u32)> {
    let mut lines = text.lines();
    let fields: Vec<u64> = lines.next()?.strip_prefix("cpu ")?.split_whitespace().take(8).filter_map(|f| f.parse().ok()).collect();
    if fields.len() < 4 {
        return None;
    }
    let all: u64 = fields.iter().sum();
    let idle = fields[3] + fields.get(4).copied().unwrap_or(0);
    let cores = lines.filter(|l| l.strip_prefix("cpu").is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_digit()))).count() as u32;
    Some((Times { busy: all - idle, all }, cores))
}

/// Used and total memory from `/proc/meminfo`: used is what isn't available, as `free` counts it.
fn parse_meminfo(text: &str) -> Option<(u64, u64)> {
    let kb = |name: &str| -> Option<u64> { text.lines().find_map(|l| l.strip_prefix(name)?.trim().strip_suffix("kB")?.trim().parse().ok()) };
    let total = kb("MemTotal:")?;
    let available = kb("MemAvailable:").or_else(|| Some(kb("MemFree:")? + kb("Buffers:").unwrap_or(0) + kb("Cached:").unwrap_or(0)))?;
    Some((total.saturating_sub(available) * 1024, total * 1024))
}

fn usage(before: Times, after: Times) -> Option<f32> {
    let all = after.all.checked_sub(before.all).filter(|a| *a > 0)?;
    let busy = after.busy.saturating_sub(before.busy).min(all);
    Some(busy as f32 * 100.0 / all as f32)
}

fn read_stat() -> Option<(Times, u32)> {
    parse_stat(&std::fs::read_to_string("/proc/stat").ok()?)
}

/// Measures the CPU every few seconds, for as long as the server runs. Where there's no
/// `/proc` (a server tried out on a Mac), it stops at once.
pub async fn measure() {
    let Some((mut last, _)) = read_stat() else { return };
    // The first reading a second after start, so Health has one almost at once.
    let mut wait = Duration::from_secs(1);
    loop {
        tokio::time::sleep(wait).await;
        wait = EVERY;
        let Some((now, _)) = read_stat() else { continue };
        if let Some(cpu) = usage(last, now)
            && let Ok(mut c) = CPU.lock()
        {
            *c = Some(cpu);
        }
        last = now;
    }
}

/// The machine now; `None` where it can't be read.
pub fn now() -> Option<Host> {
    let (ram_used, ram_total) = parse_meminfo(&std::fs::read_to_string("/proc/meminfo").ok()?)?;
    let cores = read_stat().map_or(0, |(_, cores)| cores);
    let cpu = CPU.lock().ok().and_then(|c| *c);
    Some(Host { cpu, cores, ram_used, ram_total })
}

#[cfg(test)]
mod tests {
    use super::*;

    const STAT: &str = "cpu  4705 150 1120 16250 520 0 30 25 0 0\ncpu0 2350 75 560 8125 260 0 15 12 0 0\ncpu1 2355 75 560 8125 260 0 15 13 0 0\nintr 114930548 113199788 3 0 5 263 0 4 [...]\nctxt 1990473\nbtime 1062191376\n";

    #[test]
    fn reads_the_cores_and_what_share_of_them_was_busy() {
        let (before, cores) = parse_stat(STAT).unwrap();
        assert_eq!(cores, 2);
        assert_eq!(before, Times { busy: 4705 + 150 + 1120 + 30 + 25, all: 4705 + 150 + 1120 + 16250 + 520 + 30 + 25 });
        // 300 ticks pass, 75 of them busy.
        let after = Times { busy: before.busy + 75, all: before.all + 300 };
        assert_eq!(usage(before, after), Some(25.0));
        assert_eq!(usage(before, before), None, "no time passed");
        assert_eq!(parse_stat("intr 1 2 3\n"), None);
    }

    #[test]
    fn used_memory_is_what_isnt_available() {
        let meminfo = "MemTotal:        4028580 kB\nMemFree:          212340 kB\nMemAvailable:    2914404 kB\nBuffers:           98760 kB\nCached:          2520112 kB\n";
        assert_eq!(parse_meminfo(meminfo), Some(((4028580 - 2914404) * 1024, 4028580 * 1024)));
        // Old kernels have no MemAvailable.
        let old = "MemTotal: 1000 kB\nMemFree: 100 kB\nBuffers: 50 kB\nCached: 250 kB\n";
        assert_eq!(parse_meminfo(old), Some((600 * 1024, 1000 * 1024)));
    }

    #[test]
    fn this_machine_can_be_read() {
        if std::path::Path::new("/proc/meminfo").exists() {
            let host = now().unwrap();
            assert!(host.ram_total > 0 && host.ram_used <= host.ram_total && host.cores > 0, "{host:?}");
        }
    }
}
