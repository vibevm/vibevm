//! Assign a suspended child to a private lifetime-owned Job before its first instruction.
#![allow(unsafe_code)]
use std::{
    io,
    mem::{size_of, zeroed},
    os::windows::{
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
        process::CommandExt,
    },
    process::{Child, Command, ExitStatus},
    ptr,
};
use windows_sys::Win32::{
    Foundation::{HANDLE, WAIT_OBJECT_0, WAIT_TIMEOUT},
    System::{
        JobObjects::*,
        Threading::{
            CREATE_SUSPENDED, GetProcessIdOfThread, OpenThread, ResumeThread,
            THREAD_QUERY_LIMITED_INFORMATION, THREAD_SUSPEND_RESUME, WaitForSingleObject,
        },
    },
};
// Win32_Security is not a crate feature: use the nullable-attributes form only.
#[link(name = "kernel32")]
unsafe extern "system" {
    fn CreateToolhelp32Snapshot(flags: u32, pid: u32) -> HANDLE;
    fn Thread32First(snapshot: HANDLE, entry: *mut ThreadEntry) -> i32;
    fn Thread32Next(snapshot: HANDLE, entry: *mut ThreadEntry) -> i32;
    fn CreateJobObjectW(attributes: *const std::ffi::c_void, name: *const u16) -> HANDLE;
}
#[repr(C)]
#[derive(Default)]
struct ThreadEntry {
    size: u32,
    usage: u32,
    id: u32,
    owner: u32,
    priority: i32,
    delta: i32,
    flags: u32,
}
// The workspace MSRV predates ChildExt::main_thread_handle. A suspended new process has one thread; open its handle and verify ownership before resuming.
#[specmark::spec(
    deviates = "spec://core-ai-native/mechanisms/ENGINE-CONFORM-v0.1#rules",
    reason = "Only a validated thread handle of the owned suspended process is resumed; all handles are RAII-owned."
)]
fn resume(child: &Child) -> io::Result<()> {
    unsafe {
        let snap = CreateToolhelp32Snapshot(4, 0);
        if snap == windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE {
            return Err(io::Error::last_os_error());
        }
        let snapshot = OwnedHandle::from_raw_handle(snap);
        let mut entry = ThreadEntry {
            size: size_of::<ThreadEntry>() as u32,
            ..Default::default()
        };
        let mut ok = Thread32First(snapshot.as_raw_handle(), &mut entry);
        while ok != 0 {
            if entry.size >= 16 && entry.owner == child.id() {
                let handle = OpenThread(
                    THREAD_SUSPEND_RESUME | THREAD_QUERY_LIMITED_INFORMATION,
                    0,
                    entry.id,
                );
                if handle.is_null() {
                    return Err(io::Error::last_os_error());
                }
                let thread = OwnedHandle::from_raw_handle(handle);
                if GetProcessIdOfThread(thread.as_raw_handle()) != child.id() {
                    return Err(io::Error::other("thread identity changed"));
                }
                if ResumeThread(thread.as_raw_handle()) != 1 {
                    return Err(io::Error::other("primary thread not singly suspended"));
                }
                return Ok(());
            }
            entry.size = size_of::<ThreadEntry>() as u32;
            ok = Thread32Next(snapshot.as_raw_handle(), &mut entry);
        }
        Err(io::Error::other("suspended thread not found"))
    }
}
pub(super) struct Owned {
    pub child: Child,
    job: OwnedHandle,
}
impl Owned {
    #[specmark::spec(
        deviates = "spec://core-ai-native/mechanisms/ENGINE-CONFORM-v0.1#rules",
        reason = "Windows Job containment requires Win32 FFI; all information buffers are initialized, handles owned, and assignment precedes resume."
    )]
    pub(super) fn spawn(cmd: &mut Command) -> io::Result<Self> {
        // SAFETY: null attributes means non-inheritable; null name means private.
        let raw = unsafe { CreateJobObjectW(ptr::null(), ptr::null()) };
        if raw.is_null() {
            return Err(io::Error::last_os_error());
        }
        let job = unsafe { OwnedHandle::from_raw_handle(raw) };
        let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = unsafe { zeroed() };
        info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        if unsafe {
            SetInformationJobObject(
                raw,
                JobObjectExtendedLimitInformation,
                std::ptr::from_ref(&info).cast(),
                size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            )
        } == 0
        {
            return Err(io::Error::last_os_error());
        }
        let mut child = cmd.creation_flags(CREATE_SUSPENDED).spawn()?;
        let attached = if unsafe { AssignProcessToJobObject(raw, child.as_raw_handle()) } == 0 {
            Err(io::Error::last_os_error())
        } else {
            resume(&child)
        };
        if let Err(err) = attached {
            let _ = child.kill();
            let _ = child.wait();
            return Err(err);
        }
        Ok(Self { child, job })
    }
    #[specmark::spec(
        deviates = "spec://core-ai-native/mechanisms/ENGINE-CONFORM-v0.1#rules",
        reason = "WaitForSingleObject polls a live Child-owned process handle without transferring ownership."
    )]
    pub(super) fn exited(&self) -> io::Result<bool> {
        match unsafe { WaitForSingleObject(self.child.as_raw_handle(), 0) } {
            WAIT_OBJECT_0 => Ok(true),
            WAIT_TIMEOUT => Ok(false),
            _ => Err(io::Error::last_os_error()),
        }
    }
    #[specmark::spec(
        deviates = "spec://core-ai-native/mechanisms/ENGINE-CONFORM-v0.1#rules",
        reason = "TerminateJobObject receives only this supervisor-owned Job handle, then the Child is reaped."
    )]
    pub(super) fn finish(&mut self, _cancel: bool) -> io::Result<ExitStatus> {
        if unsafe { TerminateJobObject(self.job.as_raw_handle(), 1) } == 0 {
            return Err(io::Error::last_os_error());
        }
        self.child.wait()
    }
}
