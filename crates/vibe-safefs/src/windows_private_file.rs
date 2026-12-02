//! Current-user-only Windows files. Check the descriptor on the same handle used for I/O.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-000#TS-USER-KEYRING");
use std::{
    ffi::OsStr,
    fs::File,
    io::{self, Read, Write},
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
        reason = "unsafe-gate: release one Windows local allocation returned by a security API (PROP-088#TG-ACCOUNT)"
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
        reason = "unsafe-gate: retain aligned length-checked token storage for the SID (PROP-088#TG-ACCOUNT)"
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
        reason = "unsafe-gate: borrow the SID from the live TokenUser buffer (PROP-088#TG-ACCOUNT)"
    )]
    #[allow(unsafe_code)]
    fn sid(&self) -> PSID {
        // SAFETY: GetTokenInformation initialized TOKEN_USER in this live allocation.
        unsafe { (*self.storage.as_ptr().cast::<TOKEN_USER>()).User.Sid }
    }
    #[specmark::spec(
        deviates = "spec://core-ai-native/mechanisms/ENGINE-CONFORM-v0.1#rules",
        reason = "unsafe-gate: convert owned Windows SID and security descriptor allocations (PROP-088#TG-ACCOUNT)"
    )]
    #[allow(unsafe_code)]
    fn descriptor(&self) -> io::Result<Allocation> {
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
            let sddl = wide(OsStr::new(&format!("O:{sid}D:P(A;;FA;;;{sid})")))?;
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
        reason = "unsafe-gate: validate the owner and sole ACE from a held descriptor on the open file handle (PROP-088#TG-ACCOUNT)"
    )]
    #[allow(unsafe_code)]
    fn verify(&self, f: &File) -> io::Result<()> {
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
                || control & SE_DACL_PROTECTED == 0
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
                || header.AceFlags != 0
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
    reason = "unsafe-gate: transfer ownership of a successful CreateFileW handle to File (PROP-088#TG-ACCOUNT)"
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
            FILE_SHARE_READ,
            sa,
            disposition,
            FILE_FLAG_OPEN_REPARSE_POINT,
            null_mut(),
        );
        if h == INVALID_HANDLE_VALUE {
            return Err(io::Error::last_os_error());
        }
        Ok(File::from_raw_handle(h))
    }
}
/// Read only a verified ordinary file, without following the final reparse point.
pub fn read(path: &Path, limit: usize) -> io::Result<Vec<u8>> {
    use std::os::windows::fs::MetadataExt;
    let f = open(path, GENERIC_READ, OPEN_EXISTING, null())?;
    let m = f.metadata()?;
    if !m.is_file()
        || m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
        || m.len() > limit as u64
    {
        return Err(refused());
    }
    User::current()?.verify(&f)?;
    let mut bytes = Vec::new();
    f.take(limit.saturating_add(1) as u64)
        .read_to_end(&mut bytes)?;
    if bytes.len() > limit {
        return Err(refused());
    }
    Ok(bytes)
}
/// Atomically replace a private state file; create with a protected DACL before writing any bytes.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let user = User::current()?;
    let sd = user.descriptor()?;
    let sa = SECURITY_ATTRIBUTES {
        nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: sd.0,
        bInheritHandle: 0,
    };
    let parent = path.parent().ok_or_else(refused)?;
    let tmp = parent.join(format!(".daemon-private-{}.tmp", std::process::id()));
    let mut f = open(&tmp, GENERIC_READ | GENERIC_WRITE | DELETE, CREATE_NEW, &sa)?;
    let result = (|| {
        user.verify(&f)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        rename(&f, path)
    })();
    drop(f);
    if result.is_err() {
        let _ = std::fs::remove_file(tmp);
    }
    result
}
#[specmark::spec(
    deviates = "spec://core-ai-native/mechanisms/ENGINE-CONFORM-v0.1#rules",
    reason = "unsafe-gate: rename a held private file using an aligned length-checked FILE_RENAME_INFO buffer (PROP-088#TG-ACCOUNT)"
)]
#[allow(unsafe_code)]
fn rename(f: &File, path: &Path) -> io::Result<()> {
    let name = wide(path.as_os_str())?;
    let offset = std::mem::offset_of!(FILE_RENAME_INFO, FileName);
    let n = (name.len() - 1).checked_mul(2).ok_or_else(refused)?;
    let size = size_of::<FILE_RENAME_INFO>() + n;
    let mut buf = vec![0usize; size.div_ceil(size_of::<usize>())];
    let len = u32::try_from(size).map_err(|_| refused())?; // SAFETY: aligned storage fits the fixed header and checked UTF-16 tail. Rename the held source, not a reopened path.
    unsafe {
        let info = buf.as_mut_ptr().cast::<FILE_RENAME_INFO>();
        (*info).Anonymous.ReplaceIfExists = true;
        (*info).FileNameLength = n as u32;
        std::ptr::copy_nonoverlapping(
            name.as_ptr().cast::<u8>(),
            buf.as_mut_ptr().cast::<u8>().add(offset),
            n,
        );
        if SetFileInformationByHandle(f.as_raw_handle(), FileRenameInfo, info.cast(), len) == 0 {
            return Err(io::Error::last_os_error());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn private_replacement_and_bounded_read() {
        let root = tempfile::tempdir().unwrap();
        let p = root.path().join("state");
        write_atomic(&p, b"first").unwrap();
        assert_eq!(read(&p, 5).unwrap(), b"first");
        write_atomic(&p, b"second").unwrap();
        assert!(read(&p, 5).is_err());
        assert_eq!(read(&p, 6).unwrap(), b"second");
    }
}
