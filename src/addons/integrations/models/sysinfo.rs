use serde_json::{json, Value};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

// System memory / GPU snapshots. Split out of models.rs: these are cohesive,
// platform-specific helpers with no dependency on the model runtime or download
// state. `runtime_snapshot` in the parent module consumes the three pub(crate)
// entry points below.

#[cfg(target_os = "windows")]
fn windows_physical_memory() -> (u64, u64) {
    #[repr(C)]
    struct MemoryStatusEx {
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
    #[link(name = "kernel32")]
    extern "system" {
        fn GlobalMemoryStatusEx(buffer: *mut MemoryStatusEx) -> i32;
    }
    let mut status = MemoryStatusEx {
        length: std::mem::size_of::<MemoryStatusEx>() as u32,
        memory_load: 0,
        total_phys: 0,
        avail_phys: 0,
        total_page_file: 0,
        avail_page_file: 0,
        total_virtual: 0,
        avail_virtual: 0,
        avail_extended_virtual: 0,
    };
    if unsafe { GlobalMemoryStatusEx(&mut status) } != 0 {
        (status.total_phys, status.avail_phys)
    } else {
        (0, 0)
    }
}

#[cfg(target_os = "linux")]
fn meminfo_bytes(contents: &str, name: &str) -> u64 {
    contents.lines().find_map(|line| {
        line.strip_prefix(name)?.split_whitespace().next()?
            .parse::<u64>().ok().map(|kb| kb.saturating_mul(1024))
    }).unwrap_or(0)
}

pub(crate) fn total_memory() -> u64 {
    #[cfg(target_os = "windows")]
    { return windows_physical_memory().0; }
    #[cfg(target_os = "macos")]
    {
        if let Ok(output) = std::process::Command::new("sysctl")
            .args(["-n", "hw.memsize"]).output()
        {
            if let Ok(text) = String::from_utf8(output.stdout) {
                if let Ok(value) = text.trim().parse::<u64>() { return value; }
            }
        }
    }
    #[cfg(target_os = "linux")]
    {
        if let Ok(text) = std::fs::read_to_string("/proc/meminfo") {
            return meminfo_bytes(&text, "MemTotal:");
        }
    }
    #[cfg(not(target_os = "windows"))]
    0
}

pub(crate) fn available_memory() -> u64 {
    #[cfg(target_os = "windows")]
    { return windows_physical_memory().1; }
    #[cfg(target_os = "linux")]
    {
        if let Ok(text) = std::fs::read_to_string("/proc/meminfo") {
            return meminfo_bytes(&text, "MemAvailable:");
        }
    }
    #[cfg(target_os = "macos")]
    {
        if let Ok(output) = std::process::Command::new("vm_stat").output() {
            if output.status.success() {
                let text = String::from_utf8_lossy(&output.stdout);
                let page_size = text.split("page size of").nth(1)
                    .and_then(|tail| tail.split_whitespace().next())
                    .and_then(|number| number.parse::<u64>().ok())
                    .unwrap_or(4096);
                let mut pages = 0u64;
                for name in ["Pages free:", "Pages inactive:", "Pages speculative:"] {
                    if let Some(line) = text.lines().find(|line| line.trim_start().starts_with(name)) {
                        let value = line.trim().trim_start_matches(name).trim()
                            .trim_end_matches('.').parse::<u64>().unwrap_or(0);
                        pages = pages.saturating_add(value);
                    }
                }
                return pages.saturating_mul(page_size);
            }
        }
    }
    #[cfg(not(target_os = "windows"))]
    0
}

/// Free bytes on the volume holding `path`; 0 when the platform cannot
/// report it (callers treat 0 as unknown, never as "empty disk").
pub(crate) fn disk_free_bytes(path: &std::path::Path) -> u64 {
    #[cfg(target_os = "windows")]
    {
        #[link(name = "kernel32")]
        extern "system" {
            fn GetDiskFreeSpaceExW(
                dir: *const u16,
                free_to_caller: *mut u64,
                total: *mut u64,
                total_free: *mut u64,
            ) -> i32;
        }
        let wide: Vec<u16> = path.to_string_lossy().encode_utf16().chain([0]).collect();
        let mut free = 0u64;
        let ok = unsafe {
            GetDiskFreeSpaceExW(wide.as_ptr(), &mut free, std::ptr::null_mut(), std::ptr::null_mut())
        };
        return if ok != 0 { free } else { 0 };
    }
    #[cfg(not(target_os = "windows"))]
    {
        // `df -k` is available on macOS and Linux.
        let Ok(output) = std::process::Command::new("df")
            .args(["-k", &path.to_string_lossy()])
            .output()
        else {
            return 0;
        };
        if !output.status.success() {
            return 0;
        }
        String::from_utf8_lossy(&output.stdout)
            .lines()
            .nth(1)
            .and_then(|line| line.split_whitespace().nth(3))
            .and_then(|kb| kb.parse::<u64>().ok())
            .map(|kb| kb.saturating_mul(1024))
            .unwrap_or(0)
    }
}

// Discrete NVIDIA VRAM only. Apple MLX/Metal shares system memory and must not
// add a synthetic GPU budget to the system RAM estimate.
pub(crate) fn gpu_memory_snapshot() -> Value {
    #[cfg(target_os = "macos")]
    { return Value::Null; }
    #[cfg(not(target_os = "macos"))]
    {
        static CACHE: OnceLock<Mutex<(std::time::Instant, Value)>> = OnceLock::new();
        let cache = CACHE.get_or_init(|| Mutex::new((
            std::time::Instant::now() - Duration::from_secs(60), Value::Null
        )));
        let Ok(mut cache) = cache.lock() else { return Value::Null };
        if cache.0.elapsed() < Duration::from_secs(30) { return cache.1.clone(); }
        let value = std::process::Command::new("nvidia-smi")
            .args(["--query-gpu=memory.free,name", "--format=csv,noheader,nounits"])
            .output()
            .ok()
            .filter(|output| output.status.success())
            .map(|output| {
                let text = String::from_utf8_lossy(&output.stdout);
                text.lines().filter_map(|line| {
                    let (mb, name) = line.split_once(',')?;
                    let free = mb.trim().parse::<u64>().ok()?.saturating_mul(1024 * 1024);
                    (free > 0).then(|| (free, name.trim().to_string()))
                }).max_by_key(|(free, _)| *free)
            })
            .flatten()
            .map(|(free, name)| json!({"kind":format!("NVIDIA CUDA · {name}"), "free":free}))
            .unwrap_or(Value::Null);
        *cache = (std::time::Instant::now(), value.clone());
        value
    }
}
