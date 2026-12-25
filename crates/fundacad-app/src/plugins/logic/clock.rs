//! How long a plugin call ran: the time its own thread had a core, so a busy PC does not count against the plugin.

use std::time::{Duration, Instant};

pub struct Clock {
    began: Instant,
    mark: Option<thread::Mark>,
}

impl Clock {
    pub fn start() -> Clock {
        Clock { mark: thread::mark(), began: Instant::now() }
    }

    pub fn wall(&self) -> Duration {
        self.began.elapsed()
    }

    /// Only on the thread that started it. The wall time where the system does not say.
    pub fn ran(&self) -> Duration {
        let wall = self.wall();
        match (&self.mark, thread::mark()) {
            (Some(from), Some(to)) => thread::between(from, &to, wall).min(wall),
            _ => wall,
        }
    }
}

#[cfg(unix)]
mod thread {
    use std::time::Duration;

    pub type Mark = Duration;

    pub fn mark() -> Option<Mark> {
        let mut t = libc::timespec { tv_sec: 0, tv_nsec: 0 };
        let done = unsafe { libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID, &mut t) } == 0;
        done.then(|| Duration::new(t.tv_sec as u64, t.tv_nsec as u32))
    }

    pub fn between(from: &Mark, to: &Mark, _wall: Duration) -> Duration {
        to.saturating_sub(*from)
    }
}

// GetThreadTimes moves in steps of 15.6 ms, longer than a view event may take. The thread's cycles are fine enough and
// count at the rate of the time stamp counter, so the share of the two gives the time.
#[cfg(all(windows, target_arch = "x86_64"))]
mod thread {
    use std::time::Duration;

    use windows::Win32::System::Threading::GetCurrentThread;
    use windows::Win32::System::WindowsProgramming::QueryThreadCycleTime;

    pub struct Mark {
        thread: u64,
        all: u64,
    }

    pub fn mark() -> Option<Mark> {
        let mut thread = 0;
        unsafe { QueryThreadCycleTime(GetCurrentThread(), &mut thread) }.ok()?;
        Some(Mark { thread, all: unsafe { std::arch::x86_64::_rdtsc() } })
    }

    pub fn between(from: &Mark, to: &Mark, wall: Duration) -> Duration {
        let all = to.all.saturating_sub(from.all);
        if all == 0 {
            return wall;
        }
        wall.mul_f64((to.thread.saturating_sub(from.thread) as f64 / all as f64).min(1.))
    }
}

#[cfg(all(windows, not(target_arch = "x86_64")))]
mod thread {
    use std::time::Duration;

    use windows::Win32::Foundation::FILETIME;
    use windows::Win32::System::Threading::{GetCurrentThread, GetThreadTimes};

    pub type Mark = Duration;

    pub fn mark() -> Option<Mark> {
        let [mut made, mut ended, mut kernel, mut user] = [FILETIME::default(); 4];
        unsafe { GetThreadTimes(GetCurrentThread(), &mut made, &mut ended, &mut kernel, &mut user) }.ok()?;
        let ticks = |t: FILETIME| u64::from(t.dwHighDateTime) << 32 | u64::from(t.dwLowDateTime);
        Some(Duration::from_nanos((ticks(kernel) + ticks(user)) * 100))
    }

    pub fn between(from: &Mark, to: &Mark, _wall: Duration) -> Duration {
        to.saturating_sub(*from)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wait_does_not_count_and_work_does() {
        let c = Clock::start();
        std::thread::sleep(Duration::from_millis(200));
        assert!(c.wall() >= Duration::from_millis(200));
        assert!(c.ran() < Duration::from_millis(50), "{:?}", c.ran());

        let c = Clock::start();
        while c.ran() < Duration::from_millis(40) {
            assert!(c.wall() < Duration::from_secs(20), "the work is not counted");
        }
        assert!(c.ran() <= c.wall());
    }
}
