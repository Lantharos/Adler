use std::ffi::{CStr, c_void};

const DATA_LIBRARY: &CStr = c"libicudata.so.78";
const DATA_SYMBOL: &CStr = c"icudt78_dat";

unsafe extern "C" {
    fn udata_setCommonData_78(data: *const c_void, status: *mut i32);
}

pub(crate) fn use_system_data() {
    let library = unsafe { libc::dlopen(DATA_LIBRARY.as_ptr(), libc::RTLD_NOW | libc::RTLD_LOCAL) };
    if library.is_null() {
        eprintln!(
            "adler: {} isn't installed, so some languages format dates and numbers in English",
            DATA_LIBRARY.to_string_lossy()
        );
        return;
    }
    let data = unsafe { libc::dlsym(library, DATA_SYMBOL.as_ptr()) };
    if data.is_null() {
        eprintln!(
            "adler: {} doesn't expose {}",
            DATA_LIBRARY.to_string_lossy(),
            DATA_SYMBOL.to_string_lossy()
        );
        unsafe { libc::dlclose(library) };
        return;
    }
    let mut status = 0;
    unsafe { udata_setCommonData_78(data, &mut status) };
    if status > 0 {
        eprintln!("adler: ICU refused the system's locale data (error {status})");
        unsafe { libc::dlclose(library) };
    }
}
