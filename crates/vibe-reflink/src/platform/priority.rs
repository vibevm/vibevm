//! Best-effort I/O policy, restricted to short-lived dedicated copy workers.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-072#VIBEDEPS-HYGIENE-AND-CAS");

#[allow(unsafe_code)]
#[specmark::spec(
    deviates = "spec://org.vibevm.core/vibevm/common/PROP-072#VIBEDEPS-HYGIENE-AND-CAS",
    reason = "Set current dedicated worker's I/O policy via platform ABI"
)]
pub(crate) fn with_background_io(enabled: bool, work: impl FnOnce()) {
    if enabled {
        #[cfg(target_os = "linux")]
        {
            // linux/ioprio.h: IOPRIO_PRIO_VALUE(IOPRIO_CLASS_BE, 7).
            const BE_LOWEST: libc::c_long = (2 << 13) | 7;
            const IOPRIO_WHO_PROCESS: libc::c_long = 1;
            // SAFETY: integer-only arguments; who=0 addresses this thread.
            unsafe {
                libc::syscall(
                    libc::SYS_ioprio_set,
                    IOPRIO_WHO_PROCESS,
                    0 as libc::c_long,
                    BE_LOWEST,
                );
            }
        }
        #[cfg(target_os = "macos")]
        {
            // Darwin <sys/resource.h>; the libc crate does not expose this ABI.
            unsafe extern "C" {
                fn setiopolicy_np(
                    kind: libc::c_int,
                    scope: libc::c_int,
                    policy: libc::c_int,
                ) -> libc::c_int;
            }
            const IOPOL_TYPE_DISK: i32 = 0;
            const IOPOL_SCOPE_THREAD: i32 = 1;
            const IOPOL_UTILITY: i32 = 4;
            // SAFETY: integer-only arguments restricted to the calling thread.
            unsafe {
                setiopolicy_np(IOPOL_TYPE_DISK, IOPOL_SCOPE_THREAD, IOPOL_UTILITY);
            }
        }
        #[cfg(windows)]
        {
            use windows_sys::Win32::System::Threading::{
                GetCurrentThread, SetThreadPriority, THREAD_MODE_BACKGROUND_BEGIN,
                THREAD_MODE_BACKGROUND_END,
            };
            struct Background;
            impl Drop for Background {
                fn drop(&mut self) {
                    // SAFETY: this guard is dropped on the thread that entered background mode.
                    unsafe {
                        SetThreadPriority(GetCurrentThread(), THREAD_MODE_BACKGROUND_END);
                    }
                }
            }
            // SAFETY: the pseudo-handle is always valid on the calling thread.
            let entered =
                unsafe { SetThreadPriority(GetCurrentThread(), THREAD_MODE_BACKGROUND_BEGIN) } != 0;
            let _guard = if entered { Some(Background) } else { None };
            work();
            return;
        }
    }
    work();
}
