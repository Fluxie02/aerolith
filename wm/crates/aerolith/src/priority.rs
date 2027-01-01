//! The main thread gets its turn before ordinary programs, so that a busy
//! machine does not make the pointer stutter. It sleeps almost all the time.

use tracing::{debug, info};

/// Lowest realtime priority: below sound and the kernel's own threads.
const REALTIME: libc::c_int = 1;
/// What rtkit may give to anyone who sits at the machine.
const NICE: i32 = -11;

/// Called on the main thread, once. Threads and programs started from here do
/// not inherit it.
pub fn raise() {
    if realtime() {
        return info!("the main thread has realtime priority");
    }
    // Ordinary scheduling, but children start again at the normal priority.
    set_policy(libc::SCHED_OTHER, 0);
    // SAFETY: plain libc calls without pointers. On Linux this is about the
    // calling thread only.
    let (thread, raised) = unsafe {
        let raised = libc::setpriority(libc::PRIO_PROCESS, 0, NICE) == 0;
        (libc::gettid(), raised)
    };
    if raised {
        return info!("the main thread has a raised priority");
    }
    aerolith_services::raise_thread(thread as u64, NICE, |result| match result {
        Ok(()) => info!("the main thread has a raised priority, from rtkit"),
        Err(err) => debug!("normal priority: {err}"),
    });
}

fn realtime() -> bool {
    set_policy(libc::SCHED_RR, REALTIME)
}

fn set_policy(policy: libc::c_int, priority: libc::c_int) -> bool {
    // SAFETY: a zeroed sched_param is valid, and 0 is the calling thread.
    unsafe {
        let mut param: libc::sched_param = std::mem::zeroed();
        param.sched_priority = priority;
        libc::sched_setscheduler(0, policy | libc::SCHED_RESET_ON_FORK, &param) == 0
    }
}

#[cfg(test)]
mod tests {
    /// Other threads stay as they were, whatever we were allowed to do.
    #[test]
    fn threads_do_not_inherit_it() {
        std::thread::spawn(|| {
            super::realtime();
            // SAFETY: plain libc call without pointers.
            let inner = std::thread::spawn(|| unsafe { libc::sched_getscheduler(0) });
            assert_eq!(inner.join().unwrap(), libc::SCHED_OTHER);
        })
        .join()
        .unwrap();
    }
}
