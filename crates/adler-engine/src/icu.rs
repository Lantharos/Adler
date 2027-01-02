//! Dates, numbers and sorting in every language ICU knows. V8 itself has what they need for the more
//! common ones. The rest is in the system's ICU, if it's the same version, or else in a file that packed
//! apps have beside their program.

use std::ffi::{CStr, c_void};
use std::fs::File;
use std::path::Path;
use std::ptr;

use rustix::mm::{MapFlags, ProtFlags, mmap};

/// The file with the data, in the program's folder. `adler bundle` puts it there.
const DATA_FILE: &str = "resources/icudt78l.dat";
const DATA_LIBRARY: &CStr = c"libicudata.so.78";
const DATA_SYMBOL: &CStr = c"icudt78_dat";

unsafe extern "C" {
    fn udata_setCommonData_78(data: *const c_void, status: *mut i32);
}

/// Gives V8 the data, which stays mapped for as long as the program runs.
pub(crate) fn use_every_language() {
    let Some(data) = from_system().or_else(from_file) else {
        return;
    };
    let mut status = 0;
    unsafe { udata_setCommonData_78(data, &mut status) };
    if status > 0 {
        eprintln!("adler: ICU refused the data for more languages (error {status})");
    }
}

fn from_file() -> Option<*const c_void> {
    let program = std::env::current_exe().ok()?;
    map(&program.with_file_name(DATA_FILE)).ok()
}

fn map(path: &Path) -> std::io::Result<*const c_void> {
    let file = File::open(path)?;
    let length = file.metadata()?.len() as usize;
    let data = unsafe {
        mmap(
            ptr::null_mut(),
            length,
            ProtFlags::READ,
            MapFlags::PRIVATE,
            &file,
            0,
        )
    }?;
    Ok(data.cast_const())
}

fn from_system() -> Option<*const c_void> {
    let library = unsafe { libc::dlopen(DATA_LIBRARY.as_ptr(), libc::RTLD_NOW | libc::RTLD_LOCAL) };
    if library.is_null() {
        return None;
    }
    let data = unsafe { libc::dlsym(library, DATA_SYMBOL.as_ptr()) };
    (!data.is_null()).then(|| data.cast_const())
}
