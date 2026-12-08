//! Best-effort background thread I/O scheduling, restored when the lease ends.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");
#[cfg(target_os = "macos")]
#[allow(unsafe_code, reason = "system I/O scheduling bindings")]
unsafe extern "C" {
    fn getiopolicy_np(kind: i32, scope: i32) -> i32;
    fn setiopolicy_np(kind: i32, scope: i32, policy: i32) -> i32;
}
pub(super) struct Priority(isize);
impl Priority {
    #[allow(unsafe_code, reason = "best-effort only on the current thread")]
    #[specmark::spec(
        deviates = "spec://core-ai-native/mechanisms/ENGINE-CONFORM-v0.1#rules",
        reason = "Thread-local OS scheduling changes are paired with restoration in Drop."
    )]
    pub(super) fn lower() -> Self {
        #[cfg(target_os = "linux")]
        {
            let old = unsafe { libc::syscall(libc::SYS_ioprio_get, 1, 0) };
            if old >= 0 {
                unsafe { libc::syscall(libc::SYS_ioprio_set, 1, 0, (2 << 13) | 7) };
            }
            Self(old as isize)
        }
        #[cfg(target_os = "macos")]
        {
            let old = unsafe { getiopolicy_np(0, 1) };
            if old >= 0 {
                unsafe { setiopolicy_np(0, 1, 4) };
            }
            Self(old as isize)
        }
        #[cfg(windows)]
        {
            use windows_sys::Win32::System::Threading::*;
            Self(unsafe {
                SetThreadPriority(GetCurrentThread(), THREAD_MODE_BACKGROUND_BEGIN as i32)
            } as isize)
        }
        #[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
        {
            Self(0)
        }
    }
}
impl Drop for Priority {
    #[allow(
        unsafe_code,
        reason = "restore scheduling priority on the current thread"
    )]
    #[specmark::spec(
        deviates = "spec://core-ai-native/mechanisms/ENGINE-CONFORM-v0.1#rules",
        reason = "Restore only current thread priority previously observed or successfully entered."
    )]
    fn drop(&mut self) {
        #[cfg(target_os = "linux")]
        if self.0 >= 0 {
            unsafe { libc::syscall(libc::SYS_ioprio_set, 1, 0, self.0 as libc::c_int) };
        }
        #[cfg(target_os = "macos")]
        if self.0 >= 0 {
            unsafe { setiopolicy_np(0, 1, self.0 as i32) };
        }
        #[cfg(windows)]
        if self.0 != 0 {
            use windows_sys::Win32::System::Threading::*;
            unsafe { SetThreadPriority(GetCurrentThread(), THREAD_MODE_BACKGROUND_END as i32) };
        }
    }
}
