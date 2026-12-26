//! What a long analysis asks the system for, so that the rest of the device stays fast.

use std::io;

/// How much the calling thread gives way to others, from 0 (normal) to 19.
#[cfg(any(target_os = "linux", target_os = "android"))]
const NICENESS: i32 = 10;

/// Makes the calling thread, and the threads that it starts later, give way to the others. It does
/// this on Linux and Android. On other systems it does nothing.
///
/// # Errors
///
/// The system refuses the change.
#[cfg_attr(
    any(target_os = "linux", target_os = "android"),
    expect(unsafe_code, reason = "the standard library has no safe call for this")
)]
pub fn give_way() -> io::Result<()> {
    #[cfg(any(target_os = "linux", target_os = "android"))]
    // SAFETY: the call has no pointers. The number 0 means the calling thread.
    if unsafe { libc::setpriority(libc::PRIO_PROCESS, 0, NICENESS) } != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

/// Gives the free memory of the process back to the system.
///
/// The allocator of glibc keeps what a model used, which is hundreds of megabytes, even after the
/// model is gone. Other systems return large blocks without help, so there it does nothing.
#[cfg_attr(
    all(target_os = "linux", target_env = "gnu"),
    expect(unsafe_code, reason = "the standard library has no safe call for this")
)]
pub fn release_memory() {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    // SAFETY: `malloc_trim` has no conditions. It locks the allocator, and it touches only memory
    // that nobody uses.
    unsafe {
        libc::malloc_trim(0);
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;

    #[test]
    fn threads_that_start_later_also_give_way() {
        let niceness = std::thread::spawn(|| {
            give_way().expect("the system accepts a lower priority");
            std::thread::spawn(|| std::fs::read_to_string("/proc/thread-self/stat"))
                .join()
                .expect("the thread ends")
        });
        let stat = niceness
            .join()
            .expect("the thread ends")
            .expect("Linux describes each thread");
        // The name of the thread can have spaces, and it ends with the last parenthesis.
        let (_, fields) = stat.rsplit_once(')').expect("the name has parentheses");
        assert_eq!(
            fields.split_whitespace().nth(16),
            Some(NICENESS.to_string().as_str())
        );
    }
}
