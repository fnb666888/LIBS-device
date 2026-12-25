//! Independent Windows host measurements are available even when businessd is closed.
use super::*;
#[cfg(windows)]
fn cpu() -> Option<(u64, u64)> {
    use windows_sys::Win32::{Foundation::FILETIME, System::Threading::GetSystemTimes};
    let mut t = [FILETIME::default(); 3];
    let [idle, kernel, user] = &mut t;
    // SAFETY: three disjoint writable FILETIME buffers.
    if unsafe { GetSystemTimes(idle, kernel, user) } == 0 {
        return None;
    }
    let [i, k, u] = t.map(|v| ((v.dwHighDateTime as u64) << 32) | v.dwLowDateTime as u64);
    Some((i, k + u))
}
#[cfg(windows)]
pub(super) async fn collect(running: bool, ports: &[String]) -> Value {
    use windows_sys::Win32::{
        Storage::FileSystem::GetDiskFreeSpaceExW,
        System::SystemInformation::{GetTickCount64, GlobalMemoryStatusEx, MEMORYSTATUSEX},
    };
    let mut ram = MEMORYSTATUSEX {
        dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    // SAFETY: GetTickCount64 takes no arguments; memory status has the required size.
    let uptime = unsafe { GetTickCount64() } / 1000;
    let mut out = json!({"hostname":env::var("COMPUTERNAME").ok(),"uptime_s":uptime,"businessd_reachable":running,"ports":ports});
    if unsafe { GlobalMemoryStatusEx(&mut ram) } != 0 {
        out["memory_pct"] = json!(ram.dwMemoryLoad);
        out["ram_total_bytes"] = json!(ram.ullTotalPhys);
        out["ram_free_bytes"] = json!(ram.ullAvailPhys);
    }
    let mut free = 0;
    let mut total = 0;
    let disk = env::var("SystemDrive").unwrap_or_else(|_| "C:".into());
    let root: Vec<u16> = format!("{disk}\\\0").encode_utf16().collect();
    // SAFETY: the root is NUL-terminated UTF-16, the final optional pointer is null.
    if unsafe { GetDiskFreeSpaceExW(root.as_ptr(), &mut free, &mut total, std::ptr::null_mut()) }
        != 0
    {
        out["system_drive"] = json!(disk);
        out["disk_free_bytes"] = json!(free);
        out["disk_total_bytes"] = json!(total);
    }
    let before = cpu();
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    if let (Some((i0, t0)), Some((i1, t1))) = (before, cpu())
        && t1 > t0
        && i1 >= i0
        && i1 - i0 <= t1 - t0
    {
        out["cpu_pct"] = json!(((1. - (i1 - i0) as f64 / (t1 - t0) as f64) * 1000.).round() / 10.);
    }
    out
}
#[cfg(not(windows))]
pub(super) async fn collect(running: bool, ports: &[String]) -> Value {
    json!({"businessd_reachable":running,"ports":ports})
}
