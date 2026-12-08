//! Process identity, parent and controlling-console exclusion for explicit termination.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");
use super::Holder;
use std::{io, mem::MaybeUninit};
use windows_sys::Win32::{
    Foundation::{CloseHandle, FILETIME, HANDLE},
    System::Threading::{
        GetCurrentProcess, GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
        PROCESS_TERMINATE, TerminateProcess,
    },
};
#[repr(C)]
struct Basic {
    reserved1: usize,
    peb: usize,
    reserved2: [usize; 2],
    pid: usize,
    parent: usize,
}
#[allow(
    unsafe_code,
    reason = "system queries unavailable through the minimal feature graph"
)]
#[link(name = "ntdll")]
unsafe extern "system" {
    fn NtQueryInformationProcess(
        handle: HANDLE,
        class: u32,
        info: *mut Basic,
        len: u32,
        returned: *mut u32,
    ) -> i32;
}
#[allow(
    unsafe_code,
    reason = "read-only enumeration of processes attached to our console"
)]
#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetConsoleProcessList(buffer: *mut u32, count: u32) -> u32;
}
#[allow(
    unsafe_code,
    reason = "queries only the caller's process and console; bounded owned buffers"
)]
#[specmark::spec(
    deviates = "spec://core-ai-native/mechanisms/ENGINE-CONFORM-v0.1#rules",
    reason = "Caller process and console queries return only native process identifiers into bounded owned buffers."
)]
pub(super) fn protected(pid: u32) -> bool {
    if pid <= 4 || pid == std::process::id() {
        return true;
    }
    let mut basic = MaybeUninit::uninit();
    let mut size = 0;
    // SAFETY: class zero accepts this native pointer-width PROCESS_BASIC_INFORMATION layout.
    if unsafe {
        NtQueryInformationProcess(
            GetCurrentProcess(),
            0,
            basic.as_mut_ptr(),
            size_of::<Basic>() as u32,
            &mut size,
        )
    } < 0
        || size as usize != size_of::<Basic>()
    {
        return true;
    }
    if unsafe { basic.assume_init() }.parent == pid as usize {
        return true;
    }
    let mut ids = [0; 512];
    let n = unsafe { GetConsoleProcessList(ids.as_mut_ptr(), ids.len() as u32) } as usize;
    if n == 0 {
        return io::Error::last_os_error().raw_os_error() != Some(6);
    }
    n > ids.len() || ids[..n].contains(&pid)
}
struct Process(HANDLE);
impl Drop for Process {
    #[allow(unsafe_code, reason = "close owned process handle")]
    #[specmark::spec(
        deviates = "spec://core-ai-native/mechanisms/ENGINE-CONFORM-v0.1#rules",
        reason = "Drop closes the one owned process handle."
    )]
    fn drop(&mut self) {
        unsafe { CloseHandle(self.0) };
    }
}
#[allow(
    unsafe_code,
    reason = "verify creation FILETIME and terminate via the same kernel handle"
)]
#[specmark::spec(
    deviates = "spec://core-ai-native/mechanisms/ENGINE-CONFORM-v0.1#rules",
    reason = "Creation FILETIME and termination are evaluated on a single owned process handle."
)]
pub(super) fn signal(h: &Holder) -> io::Result<()> {
    if protected(h.pid) {
        return Err(io::Error::other("protected process"));
    }
    let handle = unsafe {
        OpenProcess(
            PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_TERMINATE,
            0,
            h.pid,
        )
    };
    if handle.is_null() {
        return Err(io::Error::last_os_error());
    }
    let p = Process(handle);
    let (mut c, mut e, mut k, mut u) = (
        FILETIME::default(),
        FILETIME::default(),
        FILETIME::default(),
        FILETIME::default(),
    );
    if unsafe { GetProcessTimes(p.0, &mut c, &mut e, &mut k, &mut u) } == 0 {
        return Err(io::Error::last_os_error());
    }
    let start = (u64::from(c.dwHighDateTime) << 32) | u64::from(c.dwLowDateTime);
    if start != h.start_time || protected(h.pid) {
        return Err(io::Error::other("process identity or console changed"));
    }
    if unsafe { TerminateProcess(p.0, 1) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}
