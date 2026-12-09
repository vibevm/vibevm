//! Current-user-only Windows files. Check the descriptor on the same handle used for I/O.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#JSONSLUG-ENGINE");
use std::{
    ffi::OsStr,
    fs::File,
    io,
    os::windows::{
        ffi::OsStrExt,
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
    },
    path::Path,
    ptr::{null, null_mut},
};
use windows_sys::Win32::{
    Foundation::*,
    Security::{Authorization::*, *},
    Storage::FileSystem::*,
    System::Threading::*,
};
fn refused() -> io::Error {
    io::Error::new(
        io::ErrorKind::PermissionDenied,
        "private file ownership or DACL not verified",
    )
}
fn wide(s: &OsStr) -> io::Result<Vec<u16>> {
    let mut v: Vec<_> = s.encode_wide().collect();
    if v.contains(&0) {
        return Err(refused());
    }
    v.push(0);
    Ok(v)
}
struct Allocation(*mut core::ffi::c_void);
impl Drop for Allocation {
    #[specmark::spec(
        deviates = "spec://core-ai-native/mechanisms/ENGINE-CONFORM-v0.1#rules",
        reason = "unsafe-gate: release one Windows local allocation returned by a security API (PROP-074#JSONSLUG-ENGINE)"
    )]
    #[allow(unsafe_code)]
    fn drop(&mut self) {
        // SAFETY: owns exactly one allocation returned by a LocalAlloc-based security API.
        unsafe {
            LocalFree(self.0);
        }
    }
}
struct User {
    storage: Vec<usize>,
}
impl User {
    #[specmark::spec(
        deviates = "spec://core-ai-native/mechanisms/ENGINE-CONFORM-v0.1#rules",
        reason = "unsafe-gate: retain aligned length-checked token storage for the SID (PROP-074#JSONSLUG-ENGINE)"
    )]
    #[allow(unsafe_code)]
    fn current() -> io::Result<Self> {
        // SAFETY: queried size is capped, storage is pointer-aligned and retained for all SID uses.
        unsafe {
            let mut h = null_mut();
            if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut h) == 0 {
                return Err(io::Error::last_os_error());
            }
            let handle = OwnedHandle::from_raw_handle(h);
            let mut size = 0;
            GetTokenInformation(handle.as_raw_handle(), TokenUser, null_mut(), 0, &mut size);
            if size < (size_of::<TOKEN_USER>() as u32) || size > 65536 {
                return Err(refused());
            }
            let mut storage = vec![0usize; (size as usize).div_ceil(size_of::<usize>())];
            if GetTokenInformation(
                handle.as_raw_handle(),
                TokenUser,
                storage.as_mut_ptr().cast(),
                size,
                &mut size,
            ) == 0
            {
                return Err(io::Error::last_os_error());
            }
            Ok(Self { storage })
        }
    }
    #[specmark::spec(
        deviates = "spec://core-ai-native/mechanisms/ENGINE-CONFORM-v0.1#rules",
        reason = "unsafe-gate: borrow the SID from the live TokenUser buffer (PROP-074#JSONSLUG-ENGINE)"
    )]
    #[allow(unsafe_code)]
    fn sid(&self) -> PSID {
        // SAFETY: GetTokenInformation initialized TOKEN_USER in this live allocation.
        unsafe { (*self.storage.as_ptr().cast::<TOKEN_USER>()).User.Sid }
    }
    #[specmark::spec(
        deviates = "spec://core-ai-native/mechanisms/ENGINE-CONFORM-v0.1#rules",
        reason = "unsafe-gate: convert owned Windows SID and security descriptor allocations (PROP-074#JSONSLUG-ENGINE)"
    )]
    #[allow(unsafe_code)]
    fn descriptor(&self, directory: bool) -> io::Result<Allocation> {
        // SAFETY: both conversions return owned, NUL-terminated/length-checked Windows allocations.
        unsafe {
            let mut text = null_mut();
            if ConvertSidToStringSidW(self.sid(), &mut text) == 0 {
                return Err(io::Error::last_os_error());
            }
            let _sid = Allocation(text.cast());
            let mut n = 0;
            while *text.add(n) != 0 {
                n += 1
            }
            let sid =
                String::from_utf16(std::slice::from_raw_parts(text, n)).map_err(|_| refused())?;
            let inherit = if directory { "OICI" } else { "" };
            let sddl = wide(OsStr::new(&format!("O:{sid}D:P(A;{inherit};FA;;;{sid})")))?;
            let mut sd = null_mut();
            if ConvertStringSecurityDescriptorToSecurityDescriptorW(
                sddl.as_ptr(),
                SDDL_REVISION_1,
                &mut sd,
                null_mut(),
            ) == 0
            {
                return Err(io::Error::last_os_error());
            }
            Ok(Allocation(sd))
        }
    }
    #[specmark::spec(
        deviates = "spec://core-ai-native/mechanisms/ENGINE-CONFORM-v0.1#rules",
        reason = "unsafe-gate: validate the owner and sole ACE from a held descriptor on the open file handle (PROP-074#JSONSLUG-ENGINE)"
    )]
    #[allow(unsafe_code)]
    fn verify(&self, f: &File, directory: bool) -> io::Result<()> {
        // SAFETY: owner, ACL and ACE pointers are borrowed from the returned descriptor, held until all checks finish.
        unsafe {
            let mut sd = null_mut();
            let mut owner = null_mut();
            let mut acl = null_mut();
            let res = GetSecurityInfo(
                f.as_raw_handle(),
                SE_FILE_OBJECT,
                OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION,
                &mut owner,
                null_mut(),
                &mut acl,
                null_mut(),
                &mut sd,
            );
            if res != 0 {
                return Err(io::Error::from_raw_os_error(res as i32));
            }
            let _sd = Allocation(sd);
            let mut control = 0;
            let mut revision = 0;
            if owner.is_null()
                || EqualSid(owner, self.sid()) == 0
                || GetSecurityDescriptorControl(sd, &mut control, &mut revision) == 0
                || directory && control & SE_DACL_PROTECTED == 0
                || acl.is_null()
                || IsValidAcl(acl) == 0
                || (*acl).AceCount != 1
            {
                return Err(refused());
            }
            let mut ace = null_mut();
            if GetAce(acl, 0, &mut ace) == 0 {
                return Err(refused());
            }
            let header = &*ace.cast::<ACE_HEADER>();
            if header.AceType != 0
                || if directory {
                    u32::from(header.AceFlags) != OBJECT_INHERIT_ACE | CONTAINER_INHERIT_ACE
                } else {
                    u32::from(header.AceFlags) & !INHERITED_ACE != 0
                }
                || usize::from(header.AceSize) < 8 + GetLengthSid(self.sid()) as usize
            {
                return Err(refused());
            }
            let allow = &*ace.cast::<ACCESS_ALLOWED_ACE>();
            let sid = std::ptr::addr_of!(allow.SidStart).cast_mut().cast();
            if allow.Mask != FILE_ALL_ACCESS || EqualSid(sid, self.sid()) == 0 {
                return Err(refused());
            }
            Ok(())
        }
    }
}
#[specmark::spec(
    deviates = "spec://core-ai-native/mechanisms/ENGINE-CONFORM-v0.1#rules",
    reason = "unsafe-gate: transfer ownership of a successful CreateFileW handle to File (PROP-074#JSONSLUG-ENGINE)"
)]
#[allow(unsafe_code)]
fn open(
    path: &Path,
    access: u32,
    disposition: u32,
    sa: *const SECURITY_ATTRIBUTES,
) -> io::Result<File> {
    let name = wide(path.as_os_str())?; // SAFETY: input strings/attributes outlive CreateFileW; success transfers a unique handle to File.
    unsafe {
        let h = CreateFileW(
            name.as_ptr(),
            access,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            sa,
            disposition,
            FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_BACKUP_SEMANTICS,
            null_mut(),
        );
        if h == INVALID_HANDLE_VALUE {
            return Err(io::Error::last_os_error());
        }
        Ok(File::from_raw_handle(h))
    }
}

use std::os::windows::fs::MetadataExt;
fn attributes(sd: &Allocation) -> SECURITY_ATTRIBUTES {
    SECURITY_ATTRIBUTES {
        nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: sd.0,
        bInheritHandle: 0,
    }
}
#[specmark::spec(
    deviates = "spec://core-ai-native/mechanisms/ENGINE-CONFORM-v0.1#rules",
    reason = "unsafe-gate: descriptor and NUL-terminated name remain live through CreateDirectoryW"
)]
#[allow(unsafe_code)]
pub(super) fn mkdir(path: &Path) -> io::Result<()> {
    let user = User::current()?;
    let sd = user.descriptor(true)?;
    let name = wide(path.as_os_str())?;
    if unsafe { CreateDirectoryW(name.as_ptr(), &attributes(&sd)) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}
pub(super) fn directory(path: &Path, private: bool) -> io::Result<()> {
    let f = open(
        path,
        FILE_READ_ATTRIBUTES | if private { READ_CONTROL } else { 0 },
        OPEN_EXISTING,
        null(),
    )?;
    let m = f.metadata()?;
    if !m.is_dir() || m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
        return Err(refused());
    }
    if private {
        User::current()?.verify(&f, true)?
    }
    Ok(())
}
pub(super) fn file(path: &Path, private: bool, new: bool) -> io::Result<File> {
    let f = if new {
        let sd = User::current()?.descriptor(false)?;
        open(
            path,
            GENERIC_READ | GENERIC_WRITE,
            CREATE_NEW,
            &attributes(&sd),
        )?
    } else {
        open(path, GENERIC_READ, OPEN_EXISTING, null())?
    };
    let m = f.metadata()?;
    if !m.is_file() || m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
        return Err(refused());
    }
    if private {
        User::current()?.verify(&f, false)?
    }
    Ok(f)
}
