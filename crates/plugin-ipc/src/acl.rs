//! Windows only: the block file is created with a security descriptor that grants access to the
//! current user and to nobody else. The default descriptor of a file inherits from its folder,
//! and a temp folder shared between users would let another account read or write the audio
//! of the plugin (and its control words). Unix does the same with mode `0600`.

use std::fs::File;
use std::io;
use std::os::windows::io::FromRawHandle;
use std::path::Path;
use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE, LocalFree};
use windows_sys::Win32::Security::Authorization::{
    ConvertSecurityDescriptorToStringSecurityDescriptorW, ConvertSidToStringSidW,
    ConvertStringSecurityDescriptorToSecurityDescriptorW, GetSecurityInfo, SDDL_REVISION_1,
};
use windows_sys::Win32::Security::{
    DACL_SECURITY_INFORMATION, GetTokenInformation, SECURITY_ATTRIBUTES, TOKEN_QUERY, TOKEN_USER,
    TokenUser,
};
use windows_sys::Win32::Storage::FileSystem::{
    CREATE_NEW, CreateFileW, DELETE, FILE_ATTRIBUTE_NORMAL, FILE_FLAG_DELETE_ON_CLOSE,
    FILE_GENERIC_READ, FILE_GENERIC_WRITE, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE,
};
use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

/// A wide, NUL-ended string for the Win32 calls.
fn wide(s: &std::ffi::OsStr) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    s.encode_wide().chain(std::iter::once(0)).collect()
}

/// The text of a NUL-ended wide string the system allocated, freed here.
///
/// # Safety
/// `p` is a valid NUL-ended `LocalAlloc`ed wide string, not used afterwards.
unsafe fn take_wide(p: *mut u16) -> String {
    // SAFETY: the caller guarantees `p` is a valid NUL-ended string, so the walk to the NUL and
    // the slice built from it stay inside the allocation.
    let text = unsafe {
        let mut len = 0;
        while *p.add(len) != 0 {
            len += 1;
        }
        String::from_utf16_lossy(std::slice::from_raw_parts(p, len))
    };
    // SAFETY: allocated by the system with `LocalAlloc`, freed once.
    unsafe { LocalFree(p.cast()) };
    text
}

/// The SID of the current user as text (`S-1-5-21-...`).
pub fn current_user_sid() -> io::Result<String> {
    let mut token: HANDLE = std::ptr::null_mut();
    // SAFETY: the current process pseudo-handle is always valid; `token` is a valid out slot.
    if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) } == 0 {
        return Err(io::Error::last_os_error());
    }
    let result = (|| {
        let mut need = 0u32;
        // SAFETY: a size query with no buffer; `need` is a valid out slot.
        unsafe { GetTokenInformation(token, TokenUser, std::ptr::null_mut(), 0, &mut need) };
        if need == 0 {
            return Err(io::Error::last_os_error());
        }
        // 8-byte aligned storage for the TOKEN_USER the call writes.
        let mut buf = vec![0u64; (need as usize).div_ceil(8)];
        // SAFETY: `buf` holds at least `need` bytes and is aligned for TOKEN_USER.
        let ok = unsafe {
            GetTokenInformation(token, TokenUser, buf.as_mut_ptr().cast(), need, &mut need)
        };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: the call filled `buf` with a TOKEN_USER whose SID points inside `buf`.
        let sid = unsafe { (*buf.as_ptr().cast::<TOKEN_USER>()).User.Sid };
        let mut text: *mut u16 = std::ptr::null_mut();
        // SAFETY: `sid` is a valid SID; `text` is a valid out slot.
        if unsafe { ConvertSidToStringSidW(sid, &mut text) } == 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: the call returned a LocalAlloc'ed NUL-ended string.
        Ok(unsafe { take_wide(text) })
    })();
    // SAFETY: `token` was opened above and is closed once.
    unsafe { CloseHandle(token) };
    result
}

/// The descriptor text of a file only `sid` may use: a protected DACL (nothing inherited) with
/// one entry that allows every file right to that user.
pub fn private_descriptor(sid: &str) -> String {
    format!("D:P(A;;FA;;;{sid})")
}

/// Creates `path` exclusively (it must not exist) for reading and writing, deleted when the last
/// handle closes, with a descriptor that lets only the current user open it. Other processes may
/// share it (read, write, delete) as long as they are the same user.
pub fn create_private_file(path: &Path) -> io::Result<File> {
    let sddl = wide(std::ffi::OsStr::new(&private_descriptor(
        &current_user_sid()?,
    )));
    let mut descriptor = std::ptr::null_mut();
    // SAFETY: `sddl` is a NUL-ended wide string; `descriptor` is a valid out slot.
    let ok = unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            sddl.as_ptr(),
            SDDL_REVISION_1,
            &mut descriptor,
            std::ptr::null_mut(),
        )
    };
    if ok == 0 {
        return Err(io::Error::last_os_error());
    }
    let attributes = SECURITY_ATTRIBUTES {
        nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: descriptor,
        bInheritHandle: 0,
    };
    let name = wide(path.as_os_str());
    // SAFETY: `name` is NUL-ended; `attributes` points to a valid descriptor that outlives the
    // call.
    let handle = unsafe {
        CreateFileW(
            name.as_ptr(),
            FILE_GENERIC_READ | FILE_GENERIC_WRITE | DELETE,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            &attributes,
            CREATE_NEW,
            FILE_ATTRIBUTE_NORMAL | FILE_FLAG_DELETE_ON_CLOSE,
            std::ptr::null_mut(),
        )
    };
    let error = (handle == INVALID_HANDLE_VALUE).then(io::Error::last_os_error);
    // SAFETY: `descriptor` was allocated by the conversion call and is freed once.
    unsafe { LocalFree(descriptor) };
    match error {
        Some(e) => Err(e),
        // SAFETY: a valid file handle the call just returned, owned from here on.
        None => Ok(unsafe { File::from_raw_handle(handle) }),
    }
}

/// `sddl` as the system writes it back (`D:...`), for the tests: the system may shorten a SID to
/// its alias (the built-in Administrator is `LA`), so a descriptor read from a file compares with
/// this, not with the text it was made from.
pub fn normalized_text(sddl: &str) -> io::Result<String> {
    let wide_sddl = wide(std::ffi::OsStr::new(sddl));
    let mut descriptor = std::ptr::null_mut();
    // SAFETY: `wide_sddl` is a NUL-ended wide string; `descriptor` is a valid out slot.
    let ok = unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            wide_sddl.as_ptr(),
            SDDL_REVISION_1,
            &mut descriptor,
            std::ptr::null_mut(),
        )
    };
    if ok == 0 {
        return Err(io::Error::last_os_error());
    }
    let mut text: *mut u16 = std::ptr::null_mut();
    // SAFETY: `descriptor` is valid (from the call above); `text` is a valid out slot.
    let ok = unsafe {
        ConvertSecurityDescriptorToStringSecurityDescriptorW(
            descriptor,
            SDDL_REVISION_1,
            DACL_SECURITY_INFORMATION,
            &mut text,
            std::ptr::null_mut(),
        )
    };
    let error = (ok == 0).then(io::Error::last_os_error);
    // SAFETY: allocated by the first conversion, freed once.
    unsafe { LocalFree(descriptor) };
    match error {
        Some(e) => Err(e),
        // SAFETY: a LocalAlloc'ed NUL-ended string from the call above.
        None => Ok(unsafe { take_wide(text) }),
    }
}

/// The DACL of an open file as descriptor text (`D:...`), for the tests.
pub fn dacl_text(file: &File) -> io::Result<String> {
    use std::os::windows::io::AsRawHandle;
    let mut descriptor = std::ptr::null_mut();
    // SAFETY: the handle is a valid open file; only the descriptor out slot is asked for.
    let status = unsafe {
        GetSecurityInfo(
            file.as_raw_handle(),
            1, // SE_FILE_OBJECT
            DACL_SECURITY_INFORMATION,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            &mut descriptor,
        )
    };
    if status != 0 {
        return Err(io::Error::from_raw_os_error(status as i32));
    }
    let mut text: *mut u16 = std::ptr::null_mut();
    // SAFETY: `descriptor` is valid (from the call above); `text` is a valid out slot.
    let ok = unsafe {
        ConvertSecurityDescriptorToStringSecurityDescriptorW(
            descriptor,
            SDDL_REVISION_1,
            DACL_SECURITY_INFORMATION,
            &mut text,
            std::ptr::null_mut(),
        )
    };
    let error = (ok == 0).then(io::Error::last_os_error);
    // SAFETY: allocated by `GetSecurityInfo`, freed once.
    unsafe { LocalFree(descriptor) };
    match error {
        Some(e) => Err(e),
        // SAFETY: a LocalAlloc'ed NUL-ended string from the call above.
        None => Ok(unsafe { take_wide(text) }),
    }
}
