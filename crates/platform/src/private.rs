//! Files and folders only the current user can open: `0600` / `0700`, or on
//! Windows an access list with just the user and the system itself.

use std::{
    fs::{self, File},
    io,
    path::Path,
};

/// A new private folder; anything already there is an error, a planted link
/// included.
pub fn create_dir(path: &Path) -> io::Result<()> {
    imp::create_dir(path)
}

/// A new private file; anything already there is an error.
pub fn new_file(path: &Path) -> io::Result<File> {
    imp::open(path, fs::OpenOptions::new().write(true).create_new(true))
}

/// An empty file to write to, private when it is new.
pub fn replace_file(path: &Path) -> io::Result<File> {
    imp::open(
        path,
        fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true),
    )
}

/// Makes a folder that is there private.
pub fn protect_dir(path: &Path) -> io::Result<()> {
    imp::protect_dir(path)
}

/// Makes a file that is there private.
pub fn protect_file(path: &Path) -> io::Result<()> {
    imp::protect_file(path)
}

#[cfg(unix)]
mod imp {
    use std::{
        fs::{self, File, OpenOptions, Permissions},
        io,
        os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt},
        path::Path,
    };

    pub fn create_dir(path: &Path) -> io::Result<()> {
        fs::DirBuilder::new().mode(0o700).create(path)
    }

    pub fn open(path: &Path, options: &mut OpenOptions) -> io::Result<File> {
        options.mode(0o600).open(path)
    }

    pub fn protect_dir(path: &Path) -> io::Result<()> {
        fs::set_permissions(path, Permissions::from_mode(0o700))
    }

    pub fn protect_file(path: &Path) -> io::Result<()> {
        fs::set_permissions(path, Permissions::from_mode(0o600))
    }
}

#[cfg(windows)]
mod imp {
    use std::{
        fs::{self, File, OpenOptions},
        io,
        os::windows::ffi::OsStrExt,
        path::Path,
        ptr::null_mut,
    };
    use windows_sys::Win32::{
        Foundation::{CloseHandle, LocalFree},
        Security::{
            Authorization::{
                ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW,
                SDDL_REVISION_1, SE_FILE_OBJECT, SetNamedSecurityInfoW,
            },
            DACL_SECURITY_INFORMATION, GetSecurityDescriptorDacl, GetTokenInformation,
            PROTECTED_DACL_SECURITY_INFORMATION, TOKEN_QUERY, TOKEN_USER, TokenUser,
        },
        System::Threading::{GetCurrentProcess, OpenProcessToken},
    };

    pub fn create_dir(path: &Path) -> io::Result<()> {
        fs::create_dir(path)?;
        protect_dir(path).inspect_err(|_| {
            let _ = fs::remove_dir(path);
        })
    }

    pub fn open(path: &Path, options: &mut OpenOptions) -> io::Result<File> {
        let new = !path.exists();
        let file = options.open(path)?;
        if new {
            // Before anything is written to it.
            protect_file(path)?;
        }
        Ok(file)
    }

    pub fn protect_dir(path: &Path) -> io::Result<()> {
        // `OICI`: what is made inside gets the same list.
        protect(path, "OICI")
    }

    pub fn protect_file(path: &Path) -> io::Result<()> {
        protect(path, "")
    }

    /// Full access for the user and the system, nothing inherited (`P`).
    fn protect(path: &Path, inherit: &str) -> io::Result<()> {
        let user = user_sid()?;
        let list = format!("D:P(A;{inherit};FA;;;SY)(A;{inherit};FA;;;{user})");
        let list: Vec<u16> = list.encode_utf16().chain([0]).collect();
        let path: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
        let mut descriptor = null_mut();
        // SAFETY: both strings end with a zero; `descriptor` is freed below.
        let made = unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                list.as_ptr(),
                SDDL_REVISION_1,
                &mut descriptor,
                null_mut(),
            )
        };
        if made == 0 {
            return Err(io::Error::last_os_error());
        }
        let (mut present, mut defaulted, mut dacl) = (0, 0, null_mut());
        // SAFETY: `descriptor` came from the call above; `dacl` points into it
        // and is used before it is freed.
        let result = unsafe {
            if GetSecurityDescriptorDacl(descriptor, &mut present, &mut dacl, &mut defaulted) == 0 {
                Err(io::Error::last_os_error())
            } else {
                match SetNamedSecurityInfoW(
                    path.as_ptr(),
                    SE_FILE_OBJECT,
                    DACL_SECURITY_INFORMATION | PROTECTED_DACL_SECURITY_INFORMATION,
                    null_mut(),
                    null_mut(),
                    dacl,
                    null_mut(),
                ) {
                    0 => Ok(()),
                    code => Err(io::Error::from_raw_os_error(code as i32)),
                }
            }
        };
        // SAFETY: allocated by the system for us, not used again.
        unsafe { LocalFree(descriptor) };
        result
    }

    /// The current user's id as text (`S-1-5-21-…`).
    pub(super) fn user_sid() -> io::Result<String> {
        let mut token = null_mut();
        // SAFETY: the pseudo handle of this process needs no closing.
        if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) } == 0 {
            return Err(io::Error::last_os_error());
        }
        // `TOKEN_USER` and the id it points to: at most 88 bytes; `u64` aligns.
        let mut buffer = [0u64; 32];
        let mut used = 0;
        // SAFETY: the size given is the size of the buffer.
        let read = unsafe {
            GetTokenInformation(
                token,
                TokenUser,
                buffer.as_mut_ptr().cast(),
                size_of_val(&buffer) as u32,
                &mut used,
            )
        };
        let error = io::Error::last_os_error();
        // SAFETY: opened above, not used again.
        unsafe { CloseHandle(token) };
        if read == 0 {
            return Err(error);
        }
        let mut text: *mut u16 = null_mut();
        // SAFETY: the call above filled the buffer with a `TOKEN_USER`, whose
        // id points into the same buffer.
        let made = unsafe {
            let user = &*buffer.as_ptr().cast::<TOKEN_USER>();
            ConvertSidToStringSidW(user.User.Sid, &mut text)
        };
        if made == 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: a zero-terminated string from the system, freed once.
        unsafe {
            let length = (0..).take_while(|i| *text.add(*i) != 0).count();
            let sid = String::from_utf16_lossy(std::slice::from_raw_parts(text, length));
            LocalFree(text.cast());
            Ok(sid)
        }
    }
}

#[cfg(test)]
#[path = "tests/private.rs"]
mod tests;
