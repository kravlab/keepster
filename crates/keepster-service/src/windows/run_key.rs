//! The user's `Run` key, whose values Windows starts at the interactive logon: writing, looking for and
//! removing the tray's (ticket 67, issue 52).

use std::io;
use std::ptr;

use super::to_wide;

/// The key under `HKCU` whose values Windows starts at the user's interactive logon (ticket 67).
pub(crate) const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";

/// Write `command` as the `REG_SZ` value `name` under [`RUN_KEY`], replacing one of that name.
pub(crate) fn set_run_value(name: &str, command: &str) -> io::Result<()> {
    use windows_sys::Win32::Foundation::ERROR_SUCCESS;
    use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, REG_SZ, RegSetKeyValueW};

    let subkey = to_wide(RUN_KEY);
    let name = to_wide(name);
    let data = to_wide(command);
    let bytes = u32::try_from(data.len() * 2)
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "the command is too long"))?;
    // SAFETY: the key and value names are NUL-terminated, and `data` holds `bytes` bytes, its own
    // terminating NUL included, as `REG_SZ` requires.
    let written = unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            name.as_ptr(),
            REG_SZ,
            data.as_ptr().cast(),
            bytes,
        )
    };
    if written != ERROR_SUCCESS {
        return Err(io::Error::from_raw_os_error(written as i32));
    }

    Ok(())
}

/// Whether there is a value `name` under [`RUN_KEY`], of whatever type and content.
pub(crate) fn has_run_value(name: &str) -> io::Result<bool> {
    use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
    use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_ANY, RegGetValueW};

    let subkey = to_wide(RUN_KEY);
    let name = to_wide(name);
    // SAFETY: both names are NUL-terminated; with every output pointer null, nothing is written.
    let found = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            name.as_ptr(),
            RRF_RT_ANY,
            ptr::null_mut(),
            ptr::null_mut(),
            ptr::null_mut(),
        )
    };
    match found {
        ERROR_SUCCESS => Ok(true),
        ERROR_FILE_NOT_FOUND => Ok(false),
        error => Err(io::Error::from_raw_os_error(error as i32)),
    }
}

/// Remove the value `name` under [`RUN_KEY`]; whether there was one.
pub(crate) fn delete_run_value(name: &str) -> io::Result<bool> {
    use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
    use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, RegDeleteKeyValueW};

    let subkey = to_wide(RUN_KEY);
    let name = to_wide(name);
    // SAFETY: both names are NUL-terminated.
    let deleted = unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, subkey.as_ptr(), name.as_ptr()) };
    match deleted {
        ERROR_SUCCESS => Ok(true),
        ERROR_FILE_NOT_FOUND => Ok(false),
        error => Err(io::Error::from_raw_os_error(error as i32)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_value_nobody_wrote_is_not_there() {
        // Only read: writing one would change the machine, which no test does.
        let found = has_run_value("Keepster test value that nothing writes");

        assert!(!found.expect("the user's Run key can be read"));
    }
}
