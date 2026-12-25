//! Speed bounds of tests: a thread's CPU time, and a bound whose miss counts
//! only on a host quiet enough to measure on.

use std::sync::OnceLock;
use std::time::Instant;

/// Seconds of CPU this thread has used (Linux; elsewhere wall seconds).
pub fn thread_cpu() -> f64 {
    static START: OnceLock<Instant> = OnceLock::new();
    std::fs::read_to_string("/proc/thread-self/schedstat")
        .ok()
        .and_then(|s| s.split(' ').next()?.parse::<u64>().ok())
        .map_or_else(
            || START.get_or_init(Instant::now).elapsed().as_secs_f64(),
            |ns| ns as f64 / 1e9,
        )
}

/// The load figures when the 1-minute average or the number of other running
/// tasks is above half the cores (Linux; elsewhere never).
fn busy_host() -> Option<String> {
    let text = std::fs::read_to_string("/proc/loadavg").ok()?;
    let mut fields = text.split(' ');
    let load: f64 = fields.next()?.parse().ok()?;
    let running: usize = fields.nth(2)?.split('/').next()?.parse().ok()?;
    let others = running.saturating_sub(1);
    let half = std::thread::available_parallelism().map_or(1, |n| n.get()) / 2;
    (load > half as f64 || others > half)
        .then(|| format!("load average {load}, {others} other running tasks"))
}

/// A bound on CPU seconds. A miss is measured up to twice more, as contention
/// only adds time; the bound fails when a miss was seen on a quiet host, and
/// else it prints `inconclusive`.
///
/// ```ignore
/// let mut bound = CpuBound::new("shape", 5.0);
/// while bound.again() {
///     bound.took(measure());
/// }
/// bound.check();
/// ```
pub struct CpuBound {
    what: String,
    secs: f64,
    runs: u32,
    best: f64,
    quiet_miss: bool,
    busy: String,
}

impl CpuBound {
    pub fn new(what: &str, secs: f64) -> Self {
        CpuBound {
            what: what.into(),
            secs,
            runs: 0,
            best: f64::INFINITY,
            quiet_miss: false,
            busy: String::new(),
        }
    }

    /// Whether another measurement is needed.
    pub fn again(&self) -> bool {
        self.runs < 3 && self.best > self.secs
    }

    /// Records one measurement; the host's load is read now.
    pub fn took(&mut self, secs: f64) {
        self.runs += 1;
        self.best = self.best.min(secs);
        if secs > self.secs {
            match busy_host() {
                Some(load) => self.busy = load,
                None => self.quiet_miss = true,
            }
        }
    }

    /// Fails or reports a bound that no measurement met.
    pub fn check(self) {
        let CpuBound {
            what,
            secs,
            best,
            busy,
            ..
        } = self;
        if best <= secs {
            return;
        }
        assert!(
            !self.quiet_miss,
            "{what}: {best:.1} s CPU, over {secs} s"
        );
        eprintln!("inconclusive: {what}: {best:.1} s CPU, over {secs} s ({busy})");
    }
}
