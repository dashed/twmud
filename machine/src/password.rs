//! `crypt` of the C library.

use std::ffi::{CStr, CString, c_char};
use std::sync::Mutex;

/// The hash of a password, with a setting that is its salt or another hash. None: the library
/// refuses the setting, or one of the two has a 0 in it.
pub fn crypt(password: &[u8], setting: &[u8]) -> Option<Vec<u8>> {
    #[cfg_attr(not(target_os = "macos"), link(name = "crypt"))]
    unsafe extern "C" {
        #[link_name = "crypt"]
        fn c_crypt(key: *const c_char, setting: *const c_char) -> *mut c_char;
    }
    // crypt(3) returns a buffer that its next call overwrites.
    static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());
    let _guard = ONE_AT_A_TIME.lock().ok()?;
    let (key, setting) = (CString::new(password).ok()?, CString::new(setting).ok()?);
    // SAFETY: both arguments are valid C strings, and the result is null or a C string
    // that stays valid until the next call, which the lock holds off until it is copied.
    unsafe {
        let hash = c_crypt(key.as_ptr(), setting.as_ptr());
        (!hash.is_null()).then(|| CStr::from_ptr(hash).to_bytes().to_vec())
    }
}
