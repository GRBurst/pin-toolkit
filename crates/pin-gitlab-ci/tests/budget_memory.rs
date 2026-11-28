//! What the project model's budget units cost in memory (V1d2a.T23a, D387,
//! D366 amended): a counting allocator measures the peak heap of
//! `GitlabCi::project` on the §G.4 shapes, per unit of the cap, for one model
//! and for two models alive together (the post-check keeps the first while the
//! second runs). The numbers are heap bytes in one process; run with
//! `--test-threads=1` (the tests also take one lock).
//!
//! `measure_bytes_per_unit` prints the table (release, `--ignored
//! --nocapture`); `probe_peak_rss` runs one shape in one process and prints
//! `VmHWM`. Filters: `BUDGET_SHAPES=a,b`, `BUDGET_CAPS=400000,...`.

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::time::Instant;

use pin_core::files::MemFiles;
use pin_core::git::Remote;
use pin_core::origin::Project;
use pin_core::plugin::{KindSet, Plugin, ProjectEnv, Selection};
use pin_gitlab_ci::discover::PinTarget;
use pin_gitlab_ci::{GitlabCi, KINDS};

/// Live and peak heap bytes of the process.
struct Peak {
    live: AtomicUsize,
    peak: AtomicUsize,
}

impl Peak {
    const fn new() -> Self {
        Peak {
            live: AtomicUsize::new(0),
            peak: AtomicUsize::new(0),
        }
    }

    fn live(&self) -> usize {
        self.live.load(Relaxed)
    }

    fn peak(&self) -> usize {
        self.peak.load(Relaxed)
    }

    /// The peak from now on starts at the live bytes.
    fn reset_peak(&self) {
        self.peak.store(self.live(), Relaxed);
    }

    fn add(&self, n: usize) {
        let now = self.live.fetch_add(n, Relaxed) + n;
        self.peak.fetch_max(now, Relaxed);
    }

    fn sub(&self, n: usize) {
        self.live.fetch_sub(n, Relaxed);
    }
}

// SAFETY: every call forwards to `System` with the same arguments; the
// counters only observe the sizes.
unsafe impl GlobalAlloc for Peak {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        let p = unsafe { System.alloc(l) };
        if !p.is_null() {
            self.add(l.size());
        }
        p
    }

    unsafe fn alloc_zeroed(&self, l: Layout) -> *mut u8 {
        let p = unsafe { System.alloc_zeroed(l) };
        if !p.is_null() {
            self.add(l.size());
        }
        p
    }

    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        unsafe { System.dealloc(p, l) };
        self.sub(l.size());
    }

    unsafe fn realloc(&self, p: *mut u8, l: Layout, new: usize) -> *mut u8 {
        let q = unsafe { System.realloc(p, l, new) };
        if !q.is_null() {
            if new >= l.size() {
                self.add(new - l.size());
            } else {
                self.sub(l.size() - new);
            }
        }
        q
    }
}

#[global_allocator]
static A: Peak = Peak::new();

/// One measurement at a time: the counters are the whole process's.
static SERIAL: Mutex<()> = Mutex::new(());

fn serial() -> std::sync::MutexGuard<'static, ()> {
    SERIAL.lock().unwrap_or_else(|e| e.into_inner())
}

const MAIN: &str = ".gitlab-ci.yml";

fn env(cap: usize) -> ProjectEnv {
    ProjectEnv {
        gitlab_primary: "gitlab.example.com".to_string(),
        gitlab_explicit: true,
        gitlab_hosts: vec!["gitlab.example.com".to_string()],
        origin: Some(Remote {
            host: "gitlab.example.com".into(),
            port: None,
            path: "Group/Proj".into(),
        }),
        registry_image: Some(Ok("registry.example.com/group/proj".to_string())),
        units: Some(cap),
        ..ProjectEnv::default()
    }
}

fn project(files: &MemFiles, cap: usize) -> Project<PinTarget> {
    let sel = Selection::from(KindSet::defaults(&KINDS));
    GitlabCi
        .project(files, &env(cap), &sel)
        .expect("gitlab-ci has a project model")
}

// ---- the §G.4 shapes: `build(n)` grows with `n`, whatever `n` counts ----

/// A shape of §G.4: `build(n)` is monotone in `n`; `from` is the first size
/// tried, `max` the last (a shape that still fits there cannot reach a cap).
pub struct Shape {
    pub name: &'static str,
    pub from: usize,
    pub max: usize,
    pub build: fn(usize) -> MemFiles,
}

pub const SHAPES: &[Shape] = &[
    Shape {
        name: "flat",
        from: 1,
        max: 1 << 10,
        build: flat,
    },
    Shape {
        name: "extends",
        from: 1,
        max: 1 << 11,
        build: extends_heavy,
    },
    Shape {
        name: "fanout",
        from: 1,
        max: 1 << 12,
        build: fanout,
    },
    Shape {
        name: "longkeys",
        from: 1,
        max: 1 << 14,
        build: longkeys,
    },
    Shape {
        name: "flowseq",
        from: 1 << 10,
        max: 1 << 20,
        build: flowseq,
    },
    Shape {
        name: "occscan",
        from: 1,
        max: 1 << 12,
        build: occscan,
    },
    Shape {
        name: "aliasbomb",
        from: 1,
        max: 1 << 18,
        build: aliasbomb,
    },
    Shape {
        name: "matrix",
        from: 1,
        max: 1 << 15,
        build: matrix,
    },
    Shape {
        name: "roots",
        from: 1,
        max: 1 << 13,
        build: roots,
    },
    Shape {
        name: "deepchain",
        from: 1,
        max: 1 << 18,
        build: deepchain,
    },
];

/// 2000 jobs × 200 globals × 50 includes at `n` = 40 (`jobs` jobs over
/// `includes` files, `globals` global variables; the shape of the
/// `realistic_project_fits_half_the_budget` guard).
pub fn realistic(jobs: usize, globals: usize, includes: usize) -> MemFiles {
    let mut vars = String::from("  REG: registry.example.com/group\n  TAG: \"1.2.3\"\n");
    for i in 0..globals {
        vars += &match i % 4 {
            0 => format!("  IMG{i}: \"$REG/img{i}:$TAG\"\n"),
            _ => format!("  V{i}: \"value-{i}\"\n"),
        };
    }
    let incs: String = (0..includes)
        .map(|k| format!("  - local: ci/part{k}.yml\n"))
        .collect();
    let main = format!(
        "stages: [build, test, deploy]\nworkflow:\n  rules:\n    - if: $CI_COMMIT_BRANCH\nvariables:\n{vars}\
         default:\n  image: $REG/base:$TAG   # base\n  services: [docker:24, redis:7]\ninclude:\n{incs}\
         build:\n  stage: build\n  image:\n    name: \"node:20\"\n    entrypoint: [\"\"]\n  script: [npm ci, echo $V1]\n"
    );
    let mut files = MemFiles::new().run(MAIN, &main);
    for k in 0..includes {
        let mut t = format!(
            ".tpl{k}:\n  image: $REG/tool{k}:$TAG\n  variables:\n    A: x\n    B: $V3\n  rules:\n    - if: '$CI_COMMIT_BRANCH == \"main\"'\n      variables: {{DEPLOY: \"true\"}}\n    - when: manual\n  script: [echo $V1]\n"
        );
        for j in 0..jobs / includes {
            let (img, a) = ((j * 4) % globals / 4 * 4, (j * 4 + 1) % globals);
            t += &format!(
                "job{k}_{j}:\n  extends: .tpl{k}\n  stage: test\n  variables:\n    J1: \"$V{a}\"\n    J2: \"x-{j}\"\n    J3: \"$IMG{img}\"\n  services:\n    - $REG/db:$TAG\n    - name: redis:7\n      alias: cache\n  script: [echo $J1, make test]\n  artifacts:\n    paths: [out/]\n"
            );
            if j % 10 == 0 {
                t += &format!(
                    "deploy{k}_{j}:\n  stage: deploy\n  image: $IMG{img}\n  script: [deploy.sh]\n  needs: [job{k}_{j}]\n"
                );
            }
        }
        files = files.run(&format!("ci/part{k}.yml"), &t);
    }
    files
}

fn flat(n: usize) -> MemFiles {
    realistic(50 * n, 200, 50)
}

/// `jobs` jobs over 20 includes: 60 globals, `.rules-a` with 35 rules, `.base`
/// with image, before_script, cache, artifacts and 20 variables; each job
/// `extends: [.base, .rules-a]` with 3 variables and a 4-line script (about
/// 165 bytes of file per job: 12 000 jobs are 2 MB).
pub fn extends_heavy_jobs(jobs: usize) -> MemFiles {
    let globals: String = (0..60)
        .map(|i| format!("  G{i}: \"value-{i}\"\n"))
        .collect();
    let rules: String = (0..35)
        .map(|i| format!("    - if: '$CI_COMMIT_BRANCH == \"b{i}\"'\n      when: on_success\n"))
        .collect();
    let bvars: String = (0..20).map(|i| format!("    B{i}: \"b-{i}\"\n")).collect();
    let incs: String = (0..20)
        .map(|k| format!("  - local: ci/p{k}.yml\n"))
        .collect();
    let main = format!(
        "variables:\n{globals}  REG: registry.example.com/g\n  TAG: \"1.2.3\"\n\
         .rules-a:\n  rules:\n{rules}.base:\n  image: $REG/base:$TAG\n  before_script: [echo a, echo b]\n  \
         cache: {{key: k, paths: [.cache/]}}\n  artifacts: {{paths: [out/], expire_in: 1 week}}\n  variables:\n{bvars}\
         include:\n{incs}"
    );
    let mut files = MemFiles::new().run(MAIN, &main);
    for k in 0..20 {
        let mut t = String::new();
        for j in 0..jobs / 20 {
            t += &format!(
                "job{k}_{j}:\n  extends: [.base, .rules-a]\n  variables:\n    J1: \"$G{}\"\n    J2: x-{j}\n    J3: y\n  \
                 script:\n    - echo $J1\n    - make build\n    - make test\n    - echo done\n",
                j % 60
            );
        }
        files = files.run(&format!("ci/p{k}.yml"), &t);
    }
    files
}

fn extends_heavy(n: usize) -> MemFiles {
    extends_heavy_jobs(20 * n)
}

/// `.a: &a` with `keys` keys of `width` bytes (longer than YAML's 1024 for an
/// implicit key: written as explicit keys), merged into `n` jobs.
fn merged(keys: usize, width: usize, n: usize) -> MemFiles {
    let pad = "k".repeat(width);
    let mut t = String::from(".a: &a\n");
    let key = |i| match width > 1000 {
        true => format!("  ? {pad}{i}\n  : v\n"),
        false => format!("  {pad}{i}: v\n"),
    };
    t += &(0..keys).map(key).collect::<String>();
    t += &(0..n)
        .map(|j| format!("j{j}:\n  <<: *a\n"))
        .collect::<String>();
    MemFiles::new().run(MAIN, &t)
}

/// Merge fan-out: K = M = `n`.
fn fanout(n: usize) -> MemFiles {
    merged(n, 1, n)
}

/// Keys of 4 KB: eight of them, merged into `n` jobs.
fn longkeys(n: usize) -> MemFiles {
    merged(8, 4000, n)
}

/// Four run files, each a flow sequence of `n` bytes.
fn flowseq(n: usize) -> MemFiles {
    let seq = format!("s: [{}]\n", "1,".repeat(n / 2));
    (0..4).fold(MemFiles::new(), |f, i| f.run(&format!("r{i}.yml"), &seq))
}

/// The occurrence scan near `MAX_OCC_STEPS`: `n` jobs whose script reads
/// 1300 variables, all defined globally.
fn occscan(n: usize) -> MemFiles {
    let defs: String = (0..1300).map(|k| format!("  V_{k}: \"v{k}\"\n")).collect();
    let reads: String = (0..1300).map(|k| format!("$V_{k} ")).collect();
    let jobs: String = (0..n)
        .map(|j| format!("j{j}:\n  script:\n    - \"echo {reads}\"\n"))
        .collect();
    MemFiles::new().run(MAIN, &format!("variables:\n{defs}{jobs}"))
}

/// Nine levels of anchors, each a list of ten aliases of the level below
/// (10^9 logical nodes), read by `n` jobs.
fn aliasbomb(n: usize) -> MemFiles {
    let mut t = String::from(".levels:\n  l0: &l0 [a, b, c, d, e, f, g, h, i, j]\n");
    for l in 1..9 {
        let items = vec![format!("*l{}", l - 1); 10].join(", ");
        t += &format!("  l{l}: &l{l} [{items}]\n");
    }
    t += &(0..n)
        .map(|j| format!("j{j}:\n  image: reg/x:$TAG\n  script: *l8\n"))
        .collect::<String>();
    MemFiles::new().run(MAIN, &format!("variables:\n  TAG: \"1.0\"\n{t}"))
}

/// `n` jobs, each a 10 × 10 × 10 matrix.
fn matrix(n: usize) -> MemFiles {
    let axis = |name: &str| {
        format!(
            "        {name}: [{}]\n",
            (0..10)
                .map(|i| format!("{name}{i}"))
                .collect::<Vec<_>>()
                .join(", ")
        )
    };
    let jobs: String = (0..n)
        .map(|j| {
            format!(
                "j{j}:\n  image: reg/app:$A\n  script: [echo $B $C]\n  parallel:\n    matrix:\n      - A: [{}]\n{}{}",
                (0..10).map(|i| format!("a{i}")).collect::<Vec<_>>().join(", "),
                axis("B"),
                axis("C"),
            )
        })
        .collect();
    MemFiles::new().run(MAIN, &format!("variables:\n  TAG: \"1.0\"\n{jobs}"))
}

/// `n` run files that each include the same 40 files of 10 jobs.
fn roots(n: usize) -> MemFiles {
    let incs: String = (0..40)
        .map(|k| format!("  - local: shared/s{k}.yml\n"))
        .collect();
    let root = format!("variables:\n  TAG: \"1.0\"\ninclude:\n{incs}");
    let mut files = (0..n).fold(MemFiles::new(), |f, r| f.run(&format!("r{r}.yml"), &root));
    for k in 0..40 {
        let jobs: String = (0..10)
            .map(|j| format!("s{k}_{j}:\n  image: reg/s{k}:$TAG\n  script: [echo $TAG]\n"))
            .collect();
        files = files.repo(
            &format!("shared/s{k}.yml"),
            &format!("variables:\n  SV{k}: x\n{jobs}"),
        );
    }
    files
}

/// `n` jobs on one chain of 50 templates.
fn deepchain(n: usize) -> MemFiles {
    let mut t = String::from(
        "variables:\n  TAG: \"1.0\"\n.t0:\n  image: reg/t:$TAG\n  variables:\n    A0: x\n",
    );
    for k in 1..50 {
        t += &format!(
            ".t{k}:\n  extends: .t{}\n  variables:\n    A{k}: x\n",
            k - 1
        );
    }
    t += &(0..n)
        .map(|j| format!("j{j}:\n  extends: .t49\n  script: [echo $A3]\n"))
        .collect::<String>();
    MemFiles::new().run(MAIN, &t)
}

// ---- measurements ----

/// Does `shape` at size `n` exceed `cap`?
fn exceeds(shape: &Shape, n: usize, cap: usize) -> bool {
    let files = (shape.build)(n);
    project(&files, cap).exceeded
}

/// The largest size within `cap` (about 2 %; 0 = even the first size
/// exceeds it) and whether a larger one exceeds it at all.
pub fn fit_size(shape: &Shape, cap: usize) -> (usize, bool) {
    let (mut lo, mut hi) = (0, shape.from);
    while !exceeds(shape, hi, cap) {
        lo = hi;
        if hi >= shape.max {
            return (hi, false);
        }
        hi = (hi * 2).min(shape.max);
    }
    while hi - lo > (lo / 50).max(1) {
        let mid = (lo + hi) / 2;
        if exceeds(shape, mid, cap) {
            hi = mid;
        } else {
            lo = mid;
        }
    }
    (lo, true)
}

/// The units the model spends on `files`: the least cap (within 1 %) that
/// it does not exceed.
fn units_of(files: &MemFiles, cap: usize) -> usize {
    let (mut lo, mut hi) = (0, cap);
    while hi - lo > hi / 100 {
        let mid = (lo + hi) / 2;
        if project(files, mid).exceeded {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    hi
}

/// Peak heap bytes of one `project()` on `shape` sized to exceed `cap` (twice
/// the fitting size; the model stops at the cap) and its seconds.
pub fn one_peak(shape: &Shape, cap: usize, fit: usize) -> (usize, f64) {
    let over = (shape.build)((2 * fit).clamp(shape.from, shape.max));
    let base = A.live();
    A.reset_peak();
    let t = Instant::now();
    let m = project(&over, cap);
    let (peak, secs) = (A.peak() - base, t.elapsed().as_secs_f64());
    drop(m);
    (peak, secs)
}

/// Peak heap bytes of two `project()`s on `files`, the first alive while the
/// second runs (the post-check, H3c).
fn two_peak(files: &MemFiles, cap: usize) -> usize {
    let base = A.live();
    A.reset_peak();
    let first = project(files, cap);
    let second = project(files, cap);
    let peak = A.peak() - base;
    drop((first, second));
    peak
}

/// One shape at one cap (§F.8).
pub struct Row {
    pub shape: &'static str,
    pub cap: usize,
    /// Size that fits (`n`), units its model spends.
    pub fit: usize,
    pub units: usize,
    /// Whether a larger size exceeds the cap at all.
    pub reaches_cap: bool,
    pub one: usize,
    pub two: usize,
    pub secs: f64,
}

pub fn measure(shape: &Shape, cap: usize) -> Row {
    let _lock = serial();
    let (fit, reaches_cap) = fit_size(shape, cap);
    let (one, secs) = one_peak(shape, cap, fit);
    let under = (shape.build)(fit.max(shape.from));
    let units = units_of(&under, cap);
    let two = two_peak(&under, cap);
    Row {
        shape: shape.name,
        cap,
        fit,
        units,
        reaches_cap,
        one,
        two,
        secs,
    }
}

fn per_unit(bytes: usize, cap: usize) -> f64 {
    bytes as f64 / cap as f64
}

fn mb(bytes: usize) -> f64 {
    bytes as f64 / 1e6
}

fn print_row(r: &Row) {
    println!(
        "{:<10} cap={:>9} fit={:>7} units={:>9} ({:>3.0}%){} | one {:>6.1} B/unit {:>6.1} MB {:>5.2}s | two {:>6.1} B/unit {:>6.1} MB",
        r.shape,
        r.cap,
        r.fit,
        r.units,
        100.0 * r.units as f64 / r.cap as f64,
        if r.reaches_cap { " " } else { "*" },
        per_unit(r.one, r.cap),
        mb(r.one),
        r.secs,
        per_unit(r.two, r.cap),
        mb(r.two),
    );
}

fn filtered(var: &str) -> Option<Vec<String>> {
    std::env::var(var)
        .ok()
        .map(|v| v.split(',').map(str::to_owned).collect())
}

fn shapes() -> Vec<&'static Shape> {
    let only = filtered("BUDGET_SHAPES");
    (SHAPES.iter())
        .filter(|s| only.as_ref().is_none_or(|o| o.iter().any(|n| n == s.name)))
        .collect()
}

fn caps() -> Vec<usize> {
    let default = pin_core::keys::DEFAULT_PROJECT_UNITS;
    match filtered("BUDGET_CAPS") {
        Some(c) => c.iter().map(|c| c.parse().expect("a cap")).collect(),
        None => vec![400_000, default, 3 * default / 2],
    }
}

#[test]
fn allocator_counts_a_known_allocation() {
    let _lock = serial();
    let base = A.live();
    A.reset_peak();
    let v = std::hint::black_box(vec![1u8; 1 << 20]);
    assert!(A.peak() - base >= 1 << 20, "{} bytes", A.peak() - base);
    drop(v);
    assert!(
        A.live() < base + (1 << 16),
        "freed bytes leave the live count"
    );
}

/// The table of §F.8: `one` and `two` per unit of the cap, per shape and cap.
#[test]
#[ignore = "release: prints the table"]
fn measure_bytes_per_unit() {
    for cap in caps() {
        for shape in shapes() {
            print_row(&measure(shape, cap));
        }
    }
}

/// One shape in its own process, for `VmHWM`: `BUDGET_SHAPE`, `BUDGET_CAP`,
/// `BUDGET_N` (the size, a larger one than the cap needs) and `BUDGET_MODELS`
/// (1 or 2: models alive together).
#[test]
#[ignore = "release: one shape per process"]
fn probe_peak_rss() {
    let var = |k: &str| std::env::var(k).unwrap_or_else(|_| panic!("{k}"));
    let shape = SHAPES
        .iter()
        .find(|s| s.name == var("BUDGET_SHAPE"))
        .unwrap();
    let (cap, n): (usize, usize) = (
        var("BUDGET_CAP").parse().unwrap(),
        var("BUDGET_N").parse().unwrap(),
    );
    let models: usize = var("BUDGET_MODELS").parse().unwrap();
    let files = (shape.build)(n);
    let base = A.live();
    A.reset_peak();
    let t = Instant::now();
    let kept: Vec<_> = (0..models).map(|_| project(&files, cap)).collect();
    let secs = t.elapsed().as_secs_f64();
    let heap = A.peak() - base;
    let exceeded = kept[0].exceeded;
    let status = std::fs::read_to_string("/proc/self/status").unwrap();
    let hwm = status
        .lines()
        .find(|l| l.starts_with("VmHWM"))
        .unwrap_or("VmHWM: ?");
    println!(
        "PROBE {} cap={cap} n={n} models={models} exceeded={exceeded} secs={secs:.2} heap={:.1} MB {}",
        shape.name,
        mb(heap),
        hwm.split_whitespace().collect::<Vec<_>>().join(" "),
    );
}
