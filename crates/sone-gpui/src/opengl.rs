use std::ffi::{c_char, c_int, c_void, CStr};
use std::mem;
use std::ptr;

pub const VENDOR_FILES_VARIABLE: &str = "__EGL_VENDOR_LIBRARY_FILENAMES";
const EGL_LIBRARY: &CStr = c"libEGL.so.1";
const EGL_EXTENSIONS: c_int = 0x3055;
const RTLD_NOW: c_int = 2;

type QueryString = unsafe extern "C" fn(display: *const c_void, name: c_int) -> *const c_char;

extern "C" {
    fn dlopen(file_name: *const c_char, flags: c_int) -> *mut c_void;
    fn dlsym(library: *mut c_void, symbol: *const c_char) -> *mut c_void;
}

pub fn load_vendors() {
    unsafe {
        let library = dlopen(EGL_LIBRARY.as_ptr(), RTLD_NOW);
        if library.is_null() {
            return;
        }
        let symbol = dlsym(library, c"eglQueryString".as_ptr());
        if symbol.is_null() {
            return;
        }
        let query_string = mem::transmute::<*mut c_void, QueryString>(symbol);
        query_string(ptr::null(), EGL_EXTENSIONS);
    }
}

#[cfg(test)]
mod tests {
    use std::process::Command;

    use super::{load_vendors, VENDOR_FILES_VARIABLE};

    #[test]
    fn no_vendor_is_loaded_and_the_variable_does_not_reach_child_processes() {
        const CHILD: &str = "SONE_OPENGL_CHILD";
        if std::env::var_os(CHILD).is_none() {
            let status = Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "opengl::tests::no_vendor_is_loaded_and_the_variable_does_not_reach_child_processes",
                ])
                .env(CHILD, "1")
                .env_remove(VENDOR_FILES_VARIABLE)
                .status()
                .unwrap();
            assert!(status.success());
            return;
        }
        crate::disable_opengl();
        load_vendors();
        let maps = std::fs::read_to_string("/proc/self/maps").unwrap();
        assert!(!maps.contains("/libEGL_"), "a vendor library is loaded");
        let child_variables = Command::new("env").output().unwrap().stdout;
        let child_variables = String::from_utf8_lossy(&child_variables);
        assert!(!child_variables.contains(VENDOR_FILES_VARIABLE));
    }
}
