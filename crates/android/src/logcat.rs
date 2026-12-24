use std::ffi::{CString, c_int};
use std::fs::File;
use std::io::{BufRead, BufReader};
use std::os::fd::{AsRawFd, FromRawFd};
use std::sync::Once;

use ndk_sys::android_LogPriority as Priority;

pub const TAG: &std::ffi::CStr = c"Horde";

fn write(priority: Priority, text: &str) {
    if let Ok(text) = CString::new(text.replace('\0', " ")) {
        unsafe {
            ndk_sys::__android_log_write(priority.0 as c_int, TAG.as_ptr(), text.as_ptr());
        }
    }
}

pub fn install() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let default = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            write(Priority::ANDROID_LOG_ERROR, &format!("panic: {info}"));
            default(info);
        }));
        let mut ends: [c_int; 2] = [0; 2];
        if unsafe { libc::pipe(ends.as_mut_ptr()) } != 0 {
            return;
        }
        let (read, to_log) = unsafe { (File::from_raw_fd(ends[0]), File::from_raw_fd(ends[1])) };
        for fd in [libc::STDOUT_FILENO, libc::STDERR_FILENO] {
            unsafe { libc::dup2(to_log.as_raw_fd(), fd) };
        }
        let _ = std::thread::Builder::new()
            .name("logcat".into())
            .spawn(move || {
                for line in BufReader::new(read).split(b'\n') {
                    let Ok(line) = line else { break };
                    write(Priority::ANDROID_LOG_INFO, &String::from_utf8_lossy(&line));
                }
            });
    });
}
