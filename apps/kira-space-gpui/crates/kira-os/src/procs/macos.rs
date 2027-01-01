use std::collections::HashSet;
use std::ffi::OsString;
use std::io;
use std::mem::{size_of, zeroed};
use std::os::unix::ffi::OsStringExt as _;
use std::path::PathBuf;
use std::sync::{LazyLock, Mutex};

use mach2::mach_time::{mach_timebase_info, mach_timebase_info_data_t};

use super::{Entry, Reading};

const PROC_ALL_PIDS: u32 = 1;

fn failed(what: &str) -> io::Error {
    io::Error::other(format!("{what} failed: {}", io::Error::last_os_error()))
}

fn bsd_info(pid: i32) -> Option<libc::proc_bsdinfo> {
    // SAFETY: a plain C struct, for which zeroes are a value.
    let mut info: libc::proc_bsdinfo = unsafe { zeroed() };
    let size = size_of::<libc::proc_bsdinfo>() as i32;
    // SAFETY: the buffer is `size` bytes long and the call writes no more.
    let read =
        unsafe { libc::proc_pidinfo(pid, libc::PROC_PIDTBSDINFO, 0, (&raw mut info).cast(), size) };
    (read == size).then_some(info)
}

fn exe(pid: i32) -> Option<String> {
    let mut path = vec![0_u8; libc::PROC_PIDPATHINFO_MAXSIZE as usize];
    // SAFETY: the buffer is as long as the length given.
    let read = unsafe { libc::proc_pidpath(pid, path.as_mut_ptr().cast(), path.len() as u32) };
    let read = usize::try_from(read).ok().filter(|read| *read > 0)?;
    path.truncate(read);
    Some(String::from_utf8_lossy(&path).into_owned())
}

pub(super) fn folder(pid: i32) -> Option<PathBuf> {
    // SAFETY: a plain C struct, for which zeroes are a value.
    let mut info: libc::proc_vnodepathinfo = unsafe { zeroed() };
    let size = size_of::<libc::proc_vnodepathinfo>() as i32;
    // SAFETY: the buffer is `size` bytes long and the call writes no more.
    let read = unsafe {
        libc::proc_pidinfo(
            pid,
            libc::PROC_PIDVNODEPATHINFO,
            0,
            (&raw mut info).cast(),
            size,
        )
    };
    if read != size {
        return None;
    }
    // `libc` splits the path array in pieces; it ends at the first zero.
    let path: Vec<u8> = info
        .pvi_cdir
        .vip_path
        .iter()
        .flatten()
        .take_while(|c| **c != 0)
        .map(|c| c.cast_unsigned())
        .collect();
    (!path.is_empty()).then(|| PathBuf::from(OsString::from_vec(path)))
}

pub(super) fn list() -> io::Result<Vec<Entry>> {
    // SAFETY: a null buffer of size 0 asks for the size.
    let bytes = unsafe { libc::proc_listpids(PROC_ALL_PIDS, 0, std::ptr::null_mut(), 0) };
    let Some(count) = usize::try_from(bytes).ok().filter(|bytes| *bytes > 0) else {
        return Err(failed("proc_listpids"));
    };
    // Room for processes started between the two calls.
    let mut pids = vec![0_i32; count / size_of::<i32>() + 64];
    let room = (pids.len() * size_of::<i32>()) as i32;
    // SAFETY: the buffer is `room` bytes long and the call writes no more.
    let bytes = unsafe { libc::proc_listpids(PROC_ALL_PIDS, 0, pids.as_mut_ptr().cast(), room) };
    let Some(read) = usize::try_from(bytes).ok().filter(|bytes| *bytes > 0) else {
        return Err(failed("proc_listpids"));
    };
    pids.truncate(read / size_of::<i32>());
    Ok(pids
        .into_iter()
        .filter_map(|pid| {
            let (path, info) = (exe(pid), bsd_info(pid));
            // Dropped only when both fail: an entry without a path still keeps a parent chain.
            if path.is_none() && info.is_none() {
                return None;
            }
            Some(Entry {
                pid,
                parent: info.map_or(0, |info| info.pbi_ppid.cast_signed()),
                exe: path.unwrap_or_default(),
            })
        })
        .collect())
}

pub(super) fn parent(pid: i32) -> Option<i32> {
    bsd_info(pid).map(|info| info.pbi_ppid.cast_signed())
}

/// Mach ticks to seconds: 1/1 on Intel, 125/3 on Apple silicon.
fn seconds(ticks: u64) -> f64 {
    static TIMEBASE: LazyLock<f64> = LazyLock::new(|| {
        let mut info = mach_timebase_info_data_t { numer: 0, denom: 0 };
        // SAFETY: the call fills the struct it is given.
        unsafe { mach_timebase_info(&mut info) };
        if info.denom == 0 {
            1.0
        } else {
            f64::from(info.numer) / f64::from(info.denom)
        }
    });
    ticks as f64 * *TIMEBASE / 1e9
}

pub(super) fn start_ms(pid: i32) -> Option<i64> {
    let info = bsd_info(pid)?;
    let seconds = i64::try_from(info.pbi_start_tvsec).ok()?;
    let micros = i64::try_from(info.pbi_start_tvusec).ok()?;
    Some(seconds.saturating_mul(1000).saturating_add(micros / 1000))
}

pub(super) fn sample(pid: i32) -> Option<Reading> {
    // SAFETY: a plain C struct, for which zeroes are a value.
    let mut usage: libc::rusage_info_v2 = unsafe { zeroed() };
    // SAFETY: the flavour names this struct, which the call fills.
    let result =
        unsafe { libc::proc_pid_rusage(pid, libc::RUSAGE_INFO_V2, (&raw mut usage).cast()) };
    if result == 0 {
        return Some(Reading {
            cpu_seconds: seconds(usage.ri_user_time) + seconds(usage.ri_system_time),
            memory_bytes: usage.ri_phys_footprint,
            started: usage.ri_proc_start_abstime,
        });
    }
    if io::Error::last_os_error().raw_os_error() != Some(libc::EPERM) {
        return None;
    }
    resident(pid)
}

/// The footprint is refused for some helper processes: resident size then, never a zero, which
/// would show as a spike once the call answers again.
fn resident(pid: i32) -> Option<Reading> {
    static WARNED: LazyLock<Mutex<HashSet<i32>>> = LazyLock::new(Default::default);
    let first = kira_base::sync::lock(&WARNED).insert(pid);
    if first {
        tracing::warn!(
            scope = "metrics",
            pid,
            "process footprint refused, counting resident size"
        );
    }
    // SAFETY: a plain C struct, for which zeroes are a value.
    let mut task: libc::proc_taskinfo = unsafe { zeroed() };
    let size = size_of::<libc::proc_taskinfo>() as i32;
    // SAFETY: the buffer is `size` bytes long and the call writes no more.
    let read =
        unsafe { libc::proc_pidinfo(pid, libc::PROC_PIDTASKINFO, 0, (&raw mut task).cast(), size) };
    if read != size {
        return None;
    }
    let info = bsd_info(pid)?;
    Some(Reading {
        cpu_seconds: seconds(task.pti_total_user) + seconds(task.pti_total_system),
        memory_bytes: task.pti_resident_size,
        started: info.pbi_start_tvsec * 1_000_000 + info.pbi_start_tvusec,
    })
}
