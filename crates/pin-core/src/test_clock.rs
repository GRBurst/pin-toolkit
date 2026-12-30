//! Speed bounds of tests: a thread's CPU time, and a bound whose miss counts
//! only on a host quiet enough to measure on.

use std::io::Write;
use std::sync::OnceLock;
use std::time::Instant;

/// Seconds of CPU this thread has used (Linux; elsewhere wall seconds).
pub fn thread_cpu() -> f64 {
    static START: OnceLock<Instant> = OnceLock::new();
    std::fs::read_to_string("/proc/thread-self/schedstat")
        .ok()
        .and_then(|s| schedstat_ns(&s))
        .map_or_else(
            || START.get_or_init(Instant::now).elapsed().as_secs_f64(),
            |ns| ns as f64 / 1e9,
        )
}

/// The CPU nanoseconds of a `schedstat` line, unless the thread was never
/// counted as scheduled (no accounting: `0 0 0`). `ns` alone can be 0 on a
/// fresh thread.
fn schedstat_ns(line: &str) -> Option<u64> {
    let mut fields = line.split_whitespace();
    let ns = fields.next()?.parse().ok()?;
    (fields.nth(1)? != "0").then_some(ns)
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
        assert!(!self.quiet_miss, "{what}: {best:.1} s CPU, over {secs} s");
        // not `eprintln!`: libtest hides that in a passing test
        let _ = writeln!(
            std::io::stderr(),
            "inconclusive: {what}: {best:.1} s CPU, over {secs} s ({busy})"
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn schedstat_without_accounting_is_absent() {
        assert_eq!(schedstat_ns("0 0 0\n"), None);
        assert_eq!(schedstat_ns("0 0 1\n"), Some(0));
        assert_eq!(schedstat_ns("1500 20 3\n"), Some(1500));
        assert_eq!(schedstat_ns(""), None);
    }

    /// Runs itself again as a child process, to see what libtest lets through.
    #[test]
    fn inconclusive_shows_in_a_passing_test() {
        const CHILD: &str = "PIN_CPU_BOUND_CHILD";
        if std::env::var_os(CHILD).is_some() {
            // a miss with no quiet one, whatever the host's load
            CpuBound {
                best: 1.0,
                ..CpuBound::new("probe", 0.0)
            }
            .check();
            return;
        }
        let out = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "test_clock::tests::inconclusive_shows_in_a_passing_test",
            ])
            .env(CHILD, "1")
            .env_remove("RUST_TEST_NOCAPTURE")
            .output()
            .unwrap();
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(out.status.success(), "{err}");
        assert!(err.contains("inconclusive: probe"), "{err:?}");
    }
}
