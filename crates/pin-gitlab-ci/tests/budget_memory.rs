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
//!
//! The whole pass before it is enabled (V1d2b.T19b, D408) runs each shape
//! in its own process (`cost_in_child`), so each `VmHWM` is that pass's.

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::time::Instant;

use pin_core::files::{Followed, MemFiles, ProjectFiles};
use pin_core::follow::External;
use pin_core::git::Remote;
use pin_core::origin::{Exceeded, Project};
use pin_core::plugin::{KindSet, Plugin, ProjectEnv, Selection};
use pin_core::test_clock::{CpuBound, thread_cpu};
use pin_core::yaml::take_parsed;
use pin_gitlab_ci::discover::PinTarget;
use pin_gitlab_ci::{GitlabCi, KINDS};

mod common;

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

fn project(files: &dyn ProjectFiles, cap: usize) -> Project<PinTarget> {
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
        name: "occdense",
        from: 1,
        max: 1 << 14,
        build: occdense,
    },
    Shape {
        name: "occlong",
        from: 1,
        max: 1 << 14,
        build: occlong,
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
    Shape {
        name: "refalias",
        from: 1,
        max: 1 << 14,
        build: refalias,
    },
    Shape {
        name: "unreaddoc",
        from: 1,
        max: 1 << 12,
        build: unreaddoc,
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
    extends_heavy_in(jobs, 20)
}

/// `extends_heavy_jobs` over `parts` included files (one part: all in `MAIN`).
fn extends_heavy_in(jobs: usize, parts: usize) -> MemFiles {
    extends_heavy_uses(jobs, parts, 0)
}

/// `extends_heavy_in` with `uses` jobs whose `image: $IMG_<n>` reads the
/// global `IMG_<n>` (V1d2b.T34: the 200 variable uses; none at `uses` 0).
fn extends_heavy_uses(jobs: usize, parts: usize, uses: usize) -> MemFiles {
    let globals: String = (0..60)
        .map(|i| format!("  G{i}: \"value-{i}\"\n"))
        .collect();
    let imgs: String = (0..uses)
        .map(|i| format!("  IMG_{i}: \"ghcr.io/o/app{i}:1.0\"\n"))
        .collect();
    let rules: String = (0..35)
        .map(|i| format!("    - if: '$CI_COMMIT_BRANCH == \"b{i}\"'\n      when: on_success\n"))
        .collect();
    let bvars: String = (0..20).map(|i| format!("    B{i}: \"b-{i}\"\n")).collect();
    let incs: String = (0..parts)
        .map(|k| format!("  - local: ci/p{k}.yml\n"))
        .collect();
    let include = if parts > 1 {
        format!("include:\n{incs}")
    } else {
        String::new()
    };
    let main = format!(
        "variables:\n{globals}{imgs}  REG: registry.example.com/g\n  TAG: \"1.2.3\"\n\
         .rules-a:\n  rules:\n{rules}.base:\n  image: $REG/base:$TAG\n  before_script: [echo a, echo b]\n  \
         cache: {{key: k, paths: [.cache/]}}\n  artifacts: {{paths: [out/], expire_in: 1 week}}\n  variables:\n{bvars}\
         {include}"
    );
    let mut bodies = vec![String::new(); parts];
    for (k, t) in bodies.iter_mut().enumerate() {
        for j in 0..jobs / parts {
            let u = k * (jobs / parts) + j;
            let image = if u < uses {
                format!("  image: $IMG_{u}\n")
            } else {
                String::new()
            };
            *t += &format!(
                "job{k}_{j}:\n  extends: [.base, .rules-a]\n{image}  variables:\n    J1: \"$G{}\"\n    J2: x-{j}\n    J3: y\n  \
                 script:\n    - echo $J1\n    - make build\n    - make test\n    - echo done\n",
                j % 60
            );
        }
    }
    match parts {
        1 => MemFiles::new().run(MAIN, &(main + &bodies[0])),
        _ => (bodies.iter().enumerate()).fold(MemFiles::new().run(MAIN, &main), |f, (k, t)| {
            f.run(&format!("ci/p{k}.yml"), t)
        }),
    }
}

/// V1d2b.T34 (D408): the 2 MB extends-heavy config (12 000 jobs over 20
/// includes) with 200 `image: $IMG_<n>` uses and their globals.
fn large_config() -> MemFiles {
    extends_heavy_uses(12_000, 20, 200)
}

/// V1d2b.T34 (T26 N4): one 4 MiB run file `services: [$A, …]`, past the cap.
fn dense_services() -> MemFiles {
    let uses = "$A,".repeat((4 << 20) / 3);
    MemFiles::new().run(
        MAIN,
        &format!("variables:\n  A: ghcr.io/o/a:1.0\nsvc:\n  image: $A\n  services: [{uses}]\n"),
    )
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

/// Occurrences packed densely (T26 M1): `n` run files, each 100 globals and
/// one job whose 20 script lines each read all of them (2000 occurrences per
/// file; small files, so the loader's per-file reserve never decides).
fn occdense(n: usize) -> MemFiles {
    occ_packed(n, "script")
}

/// `occdense` under a 63-byte job key, the `what` of every occurrence (T26
/// fix review F3).
fn occlong(n: usize) -> MemFiles {
    occ_packed(n, &"k".repeat(63))
}

fn occ_packed(n: usize, key: &str) -> MemFiles {
    let defs: String = (0..100).map(|k| format!("  V{k}: v\n")).collect();
    let reads: String = (0..100).map(|k| format!("$V{k} ")).collect();
    let script = format!("    - \"{reads}\"\n").repeat(20);
    let text = format!("variables:\n{defs}d:\n  {key}:\n{script}");
    (0..n).fold(MemFiles::new(), |f, i| f.run(&format!("r{i}.yml"), &text))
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

/// V1e-1d T1: `n` anchored lists of 64 `!reference` tags, each aliased at every
/// kind of position of `occur::at_use` a list of entries can hold (a key,
/// `image`, `image.name`, `services`, `services[i]`, `services[i].name`,
/// `include[n]` and its `component`, `project` and `ref`) and at two that
/// reach no use (`script`, `variables`): a walk that keeps each tag per
/// position holds 12 copies of it.
fn refalias(n: usize) -> MemFiles {
    let node = ["!reference [.base, image]"; 64].join(", ");
    let mut t =
        String::from("variables:\n  TAG: \"1.0\"\n.base:\n  image: reg/x:$TAG\n  script: [echo]\n");
    let mut include = String::from("include:\n");
    for k in 0..n {
        t += &format!(
            ".r{k}: &r{k} [{node}]\nk{k}: *r{k}\n\
             i{k}:\n  image: *r{k}\n  services: *r{k}\n  variables: {{V: *r{k}}}\n  script: *r{k}\n\
             j{k}:\n  image: {{name: *r{k}}}\n  services: [*r{k}, {{name: *r{k}}}]\n"
        );
        include += &format!("  - *r{k}\n  - {{component: *r{k}, project: *r{k}, ref: *r{k}}}\n");
    }
    MemFiles::new().run(MAIN, &(t + &include))
}

/// `n` run files that each include one file with 2 000 images in a document
/// GitLab does not read: a use per image and pipeline, next to no text (D638).
/// Its nodes are a tenth of the lowest cap, so the uses fill the rest.
fn unreaddoc(n: usize) -> MemFiles {
    let images = "$A,".repeat(2_000);
    let two = format!("a: {{script: [x]}}\n---\nx: {{services: [{images}]}}\n");
    let lib = MemFiles::new().repo("two.yml", &two);
    (0..n).fold(lib, |f, r| {
        f.run(&format!("r{r}.gitlab-ci.yml"), "include: two.yml\n")
    })
}

/// The shapes of images whose variables have (short) values: what a use keeps
/// grows with the parts of its value. Each part is charged for it (D707), and
/// more past the eighth (D638), so eight parts are the dearest per unit.
pub const NAMES: &[Shape] = &[
    Shape {
        name: "oneref",
        from: 1,
        max: 1 << 12,
        build: |n| names(n, 2_000, "$A"),
    },
    Shape {
        name: "fourrefs",
        from: 1,
        max: 1 << 12,
        build: |n| names(n, 2_000, "$A$A$A$A"),
    },
    Shape {
        name: "fourraw",
        from: 1,
        max: 1 << 12,
        build: |n| names(n, 2_000, "$R$R$R$R"),
    },
    Shape {
        name: "chain8",
        from: 1,
        max: 1 << 12,
        build: |n| names(n, 2_000, "$C5"),
    },
    Shape {
        name: "fiftyrefs",
        from: 1,
        max: 1 << 12,
        build: |n| names(n, 20, &"$A".repeat(50)),
    },
    Shape {
        name: "chain50",
        from: 1,
        max: 1 << 12,
        build: |n| names(n, 20, "$C49"),
    },
];

/// `n` run files that each include one file with one job of `images` services
/// `image`; `$A` is `a` and `$R` a raw one (two parts each), `$C<k>` reads `$A` through `k` + 1 more
/// names (`k` + 3 parts, one in the other).
fn names(n: usize, images: usize, image: &str) -> MemFiles {
    let chain: String = (1..50).map(|k| format!(", C{k}: $C{}", k - 1)).collect();
    let services = format!("{image},").repeat(images);
    let two = format!(
        "variables: {{A: a, R: {{value: a, expand: false}}, C0: $A{chain}}}\nx: {{script: [x], services: [{services}]}}\n"
    );
    let lib = MemFiles::new().repo("two.yml", &two);
    (0..n).fold(lib, |f, r| {
        f.run(&format!("r{r}.gitlab-ci.yml"), "include: two.yml\n")
    })
}

// ---- measurements ----

/// Does `shape` at size `n` exceed `cap`?
fn exceeds(shape: &Shape, n: usize, cap: usize) -> bool {
    cause_at(shape, n, cap).is_some()
}

/// The limit that `shape` at size `n` reaches within `cap`, if any.
fn cause_at(shape: &Shape, n: usize, cap: usize) -> Option<Exceeded> {
    project(&(shape.build)(n), cap).exceeded
}

/// The sizes around `cap` (about 2 % apart): the largest that fits (0 = even
/// the first size exceeds it) and the smallest that exceeds it (the largest
/// size when none does: `reaches_cap` is false then).
pub struct Fit {
    pub fit: usize,
    pub over: usize,
    pub reaches_cap: bool,
}

pub fn fit_size(shape: &Shape, cap: usize) -> Fit {
    let (mut lo, mut hi) = (0, shape.from);
    while !exceeds(shape, hi, cap) {
        lo = hi;
        if hi >= shape.max {
            return Fit {
                fit: hi,
                over: hi,
                reaches_cap: false,
            };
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
    Fit {
        fit: lo,
        over: hi,
        reaches_cap: true,
    }
}

/// The units the model spends on `files`: the least cap (within 1 %) that it
/// does not exceed. A shape sized by `fit_size` spends 80-100 % of `cap`.
fn units_of(files: &MemFiles, cap: usize) -> usize {
    let near = cap / 5 * 4;
    let (mut lo, mut hi) = if project(files, near).exceeded.is_some() {
        (near, cap)
    } else {
        (0, near)
    };
    while hi - lo > hi / 100 {
        let mid = (lo + hi) / 2;
        if project(files, mid).exceeded.is_some() {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    hi
}

/// Peak heap bytes of one `project()` on `shape` at size `over`, the smallest
/// that exceeds `cap` (the model stops at the cap), and its CPU seconds.
/// `BUDGET_OVER_PCT=200` takes a larger input (memory past the cap grows with
/// the input, not with the units).
pub fn one_peak(shape: &Shape, cap: usize, over: usize) -> (usize, f64) {
    let pct = std::env::var("BUDGET_OVER_PCT").map_or(100, |v| v.parse().expect("a percentage"));
    let over = (shape.build)((over * pct / 100).clamp(shape.from, shape.max));
    let base = A.live();
    A.reset_peak();
    let t = thread_cpu();
    let m = project(&over, cap);
    let (peak, secs) = (A.peak() - base, thread_cpu() - t);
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
#[derive(Clone)]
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
    let Fit {
        fit,
        over,
        reaches_cap,
    } = fit_size(shape, cap);
    let (one, secs) = one_peak(shape, cap, over);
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

/// `measure`, once per shape and cap in this process (the tests share rows).
fn row(shape: &Shape, cap: usize) -> Row {
    static ROWS: Mutex<Vec<Row>> = Mutex::new(Vec::new());
    let known = |r: &&Row| r.shape == shape.name && r.cap == cap;
    let hit = ROWS.lock().unwrap().iter().find(known).cloned();
    hit.unwrap_or_else(|| {
        let r = measure(shape, cap);
        ROWS.lock().unwrap().push(r.clone());
        r
    })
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
    chosen(SHAPES)
}

/// Those of `all` that `BUDGET_SHAPES` names; every one without it.
fn chosen(all: &'static [Shape]) -> Vec<&'static Shape> {
    let only = filtered("BUDGET_SHAPES");
    (all.iter())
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
    // Other test-harness threads allocate and free concurrently (the
    // counter is process-wide): read the base after the reset and allow a
    // few KiB of their frees in between (a 34-byte miss was seen).
    A.reset_peak();
    let base = A.live();
    let v = std::hint::black_box(vec![1u8; 1 << 20]);
    let grew = A.peak().saturating_sub(base);
    assert!(grew >= (1 << 20) - (1 << 12), "{grew} bytes");
    drop(v);
    assert!(
        A.live() < base + (1 << 16),
        "freed bytes leave the live count"
    );
}

/// The table of §F.8: `one` and `two` per unit of the cap, per shape and cap;
/// the seconds are CPU seconds of `one`.
#[test]
#[ignore = "release: prints the table"]
fn measure_bytes_per_unit() {
    for cap in caps() {
        for shape in [shapes(), chosen(NAMES)].concat() {
            print_row(&row(shape, cap));
        }
    }
}

/// One shape in its own process, for `VmHWM`: `BUDGET_SHAPE`, `BUDGET_CAP`,
/// `BUDGET_N` (the size, a larger one than the cap needs) and `BUDGET_MODELS`
/// (1 or 2: models alive together).
#[test]
#[ignore = "release: one shape per process"]
fn probe_peak_rss() {
    let Ok(name) = std::env::var("BUDGET_SHAPE") else {
        return; // not asked for: `--ignored` runs every ignored test
    };
    let var = |k: &str| std::env::var(k).unwrap_or_else(|_| panic!("{k}"));
    let shape = SHAPES.iter().find(|s| s.name == name).expect("a shape");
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
        "PROBE {} cap={cap} n={n} models={models} exceeded={exceeded:?} secs={secs:.2} heap={:.1} MB {}",
        shape.name,
        mb(heap),
        hwm.split_whitespace().collect::<Vec<_>>().join(" "),
    );
}

// ---- the limits of D387 (V1d2a.T24) ----

/// The default of `limits.project-units`, the budget of one model (D387).
const DEFAULT: usize = pin_core::keys::DEFAULT_PROJECT_UNITS;
/// The cap at which the debug test measures every shape.
const LOW_CAP: usize = 400_000;
/// A unit stands for at most this many heap bytes (D366 amended, D387).
const MAX_BYTES_PER_UNIT: usize = 55;
/// The peak heap of the post-check: two models alive (D387, H3c).
const TARGET_BYTES: usize = 500_000_000;

#[test]
fn hostile_shapes_cost_at_most_55_bytes_per_unit() {
    let _lock = serial();
    for shape in SHAPES {
        let size = fit_size(shape, LOW_CAP).over;
        let (one, _) = one_peak(shape, LOW_CAP, size);
        let per_unit = per_unit(one, LOW_CAP);
        assert!(
            per_unit <= MAX_BYTES_PER_UNIT as f64,
            "{}: {per_unit:.1} B/unit",
            shape.name
        );
    }
}

/// D638 (security review 2 N1): one model of [`NAMES`] too.
#[test]
fn variable_names_cost_at_most_55_bytes_per_unit() {
    let _lock = serial();
    let mut misses = Vec::new();
    for shape in NAMES {
        let size = fit_size(shape, LOW_CAP).over;
        let (one, _) = one_peak(shape, LOW_CAP, size);
        let per_unit = per_unit(one, LOW_CAP);
        if per_unit > MAX_BYTES_PER_UNIT as f64 {
            misses.push(format!("{}: {per_unit:.1} B/unit", shape.name));
        }
    }
    assert!(misses.is_empty(), "{misses:?}");
}

/// The T45 row: the 2 MB extends-heavy config (12 000 jobs) needs at most 80 %
/// of the default, whatever the weights are; the default is chosen for two
/// models (H3c), so this is where the two requirements meet.
#[test]
fn extends_heavy_2mb_fits_with_headroom() {
    let _lock = serial();
    let files = extends_heavy_jobs(12_000);
    let bytes: usize = (files.run_files().iter())
        .map(|f| f.text.as_ref().map_or(0, |t| t.len()))
        .sum();
    assert!((1_900_000..2_100_000).contains(&bytes), "{bytes} bytes");
    assert!(project(&files, DEFAULT / 5 * 4).exceeded.is_none());
}

/// M1 (T30): GitLab reads 2 MiB of one `.gitlab-ci.yml`; the file is not
/// refused before it is parsed (the reserve is 9 units per byte: 18.9 M of
/// the 19.5 M default).
#[test]
fn extends_heavy_2mb_single_file_fits() {
    let _lock = serial();
    let files = extends_heavy_in(12_000, 1);
    let bytes = files.run_files()[0].text.as_ref().map_or(0, |t| t.len());
    assert!((1_900_000..2_100_000).contains(&bytes), "{bytes} bytes");
    assert!(project(&files, DEFAULT).exceeded.is_none());
}

/// M2 (T30): the occurrence step cap follows the units, so raising
/// `limits.project-units` lifts a realistic project over the default (a fixed
/// step cap stopped `flat` at about 1.06 × the default whatever the setting).
/// M1 (T30): the densest 2 MiB file (a node per two bytes) passes the reserve
/// (9 units per byte) and exceeds the budget afterwards (1 M nodes are 21 M
/// units). Its one model peaks at 515 MB of heap: the §G.4 `flowseq` shape
/// splits the same nodes over four files and peaks at 240 MB, so the 500 MB
/// target does not cover this single file (§L, B.T34).
#[test]
#[ignore = "release"]
fn hostile_2mb_file_stays_bounded() {
    let _lock = serial();
    let files = MemFiles::new().run(MAIN, &format!("s: [{}]\n", "1,".repeat(1 << 20)));
    let base = A.live();
    A.reset_peak();
    let kept = project(&files, DEFAULT);
    let peak = A.peak() - base;
    assert!(kept.exceeded.is_some(), "1 M nodes spend 21 M units");
    assert!(peak <= 600_000_000, "{:.0} MB", mb(peak));
}

#[test]
#[ignore = "release"]
fn project_units_raise_lifts_flat() {
    let _lock = serial();
    let flat = SHAPES.iter().find(|s| s.name == "flat").unwrap();
    let size = fit_size(flat, DEFAULT / 5 * 6).over; // about 1.2 × the default
    let files = (flat.build)(size);
    assert!(
        project(&files, DEFAULT).exceeded.is_some(),
        "over the default"
    );
    assert!(project(&files, 2 * DEFAULT).exceeded.is_none(), "n={size}");
}

/// M2 (T30): a shape that reaches a cap reaches the unit cap, not a step cap
/// (a scan cut stopped `flat` and `fanout` at about 70 % of 1.5 × the default
/// and `units_linear_across_caps` measured them there). `occscan` and
/// `occdense` are shapes of the step cap itself (D387).
#[test]
#[ignore = "release"]
fn shapes_reach_the_unit_cap() {
    let _lock = serial();
    for cap in [DEFAULT, 3 * DEFAULT / 2] {
        for shape in SHAPES
            .iter()
            .filter(|s| !matches!(s.name, "occscan" | "occdense"))
        {
            let Fit {
                over, reaches_cap, ..
            } = fit_size(shape, cap);
            let cause = cause_at(shape, over, cap);
            assert!(
                !reaches_cap || cause == Some(Exceeded::Budget),
                "{} at {cap}: {cause:?}",
                shape.name
            );
        }
    }
}

#[test]
#[ignore = "release"]
fn units_linear_across_caps() {
    for cap in [DEFAULT, 3 * DEFAULT / 2] {
        for shape in SHAPES {
            let one = row(shape, cap).one;
            assert!(
                one <= MAX_BYTES_PER_UNIT * cap,
                "{} at {cap}: {:.1} B/unit",
                shape.name,
                per_unit(one, cap)
            );
        }
    }
}

#[test]
#[ignore = "release"]
fn two_models_fit_the_target_at_default() {
    for shape in SHAPES {
        let two = row(shape, DEFAULT).two;
        assert!(two <= TARGET_BYTES, "{}: {:.0} MB", shape.name, mb(two));
    }
}

/// The peak heap of two models of [`NAMES`] (D638, D707): within
/// [`TARGET_BYTES`], as every other shape (measured: 478 MB, `fourrefs`).
const NAMES_BYTES: usize = 500_000_000;

#[test]
#[ignore = "release"]
fn two_models_of_variable_names_stay_bounded() {
    let two = NAMES.iter().map(|s| (s.name, row(s, DEFAULT).two));
    let over: Vec<_> = two.filter(|(_, two)| *two > NAMES_BYTES).collect();
    assert!(over.is_empty(), "{over:?}");
}

/// N4 (T30): the seconds one model takes at the default cap, in CPU time of
/// this thread, so waiting for a core does not count ([`CpuBound`]).
#[test]
#[ignore = "release"]
fn timing_at_cap() {
    for shape in SHAPES {
        let _lock = serial();
        let over = fit_size(shape, DEFAULT).over;
        let mut bound = CpuBound::new(shape.name, 5.0);
        while bound.again() {
            bound.took(one_peak(shape, DEFAULT, over).1);
        }
        bound.check();
    }
}

/// Guard (Lane K): `limits.project-units` reaches the model through
/// `ProjectEnv.units`; without it the model takes the default.
#[test]
fn env_units_cap_the_model() {
    let _lock = serial();
    let files = extends_heavy_jobs(1_000);
    assert!(project(&files, DEFAULT / 100).exceeded.is_some());
    let sel = Selection::from(KindSet::defaults(&KINDS));
    let unset = ProjectEnv {
        units: None,
        ..env(0)
    };
    let default = GitlabCi.project(&files, &unset, &sel).expect("a model");
    assert!(default.exceeded.is_none());
}

// ---- texts a list repeats in a few bytes (D703) ----

/// The length of a text that an alias repeats, and how often.
const TEXT: usize = 64 << 10;
const TIMES: usize = 100;

/// The peak heap, in texts of [`TEXT`] bytes, of one model whose run file
/// includes a followed `build.yml`; `more`: files that one includes.
fn followed_texts(build: &str, more: &[(&str, &str)]) -> usize {
    followed_peak(("build.yml", build), more, DEFAULT).0 / TEXT
}

/// The peak heap in bytes of one model within `cap` whose run file includes
/// the followed file `(name, text)`, and whether it exceeds the cap; `more`:
/// files that one includes.
fn followed_peak((name, text): (&str, &str), more: &[(&str, &str)], cap: usize) -> (usize, bool) {
    let run = format!(
        "include:\n  - project: g/lib\n    file: {name}\nvariables:\n  TAG: \"1\"\n\
         app:\n  image: app:$TAG\n"
    );
    let base = MemFiles::new().run(MAIN, &run);
    let mut files = Followed::new(&base);
    let mut add = |file: &str, nested: bool, text: &str| {
        let at = External::Project {
            host: "gitlab.example.com".into(),
            project: "g/lib".into(),
            git_ref: None,
            file: file.into(),
        };
        files.insert(at, nested, &format!("g/lib:{file}"), Ok(text.into()));
    };
    add(name, false, text);
    more.iter().for_each(|(file, text)| add(file, true, text));
    let live = A.live();
    A.reset_peak();
    let model = project(&files, cap);
    (A.peak() - live, model.exceeded.is_some())
}

/// A model may hold a text this often (its file, tree and value among them),
/// whatever the length of the list that repeats it.
const MAX_TEXTS: usize = 40;

/// The rows `(what, build.yml)` whose model holds more texts than that.
fn copied(rows: &[(&'static str, String)]) -> Vec<(&'static str, usize)> {
    rows.iter()
        .map(|(what, build)| (*what, followed_texts(build, &[])))
        .filter(|(_, texts)| *texts > MAX_TEXTS)
        .collect()
}

/// Security review 3, N1: an alias repeats a text for 3 bytes; asking whether
/// a job starts a child copied it per entry (10 GB for a 558 KB file).
#[test]
fn aliased_trigger_list_is_not_copied() {
    let _lock = serial();
    let anchor = format!(".f: &f \"{}\"\n", "f".repeat(TEXT));
    let list = |entry: &str| {
        let entries = entry.repeat(TIMES);
        format!("{anchor}j: {{trigger: {{include: [{entries}]}}}}\n")
    };
    let jobs: String = (0..TIMES)
        .map(|j| format!("j{j}: {{trigger: {{include: *f}}}}\n"))
        .collect();
    let rows = [
        ("texts", list("*f,")),
        ("maps", list("{local: *f},")),
        ("jobs", format!("{anchor}{jobs}")),
    ];
    assert_eq!(copied(&rows), []);
}

/// Security review 3, N1: `extends:` copied the text of every entry, whether
/// or not a job has that name.
#[test]
fn aliased_extends_list_is_not_copied() {
    let _lock = serial();
    let (f, list) = ("f".repeat(TEXT), "*f,".repeat(TIMES));
    let unknown = format!(".f: &f \"{f}\"\nj: {{extends: [{list}]}}\n");
    let known = format!("{unknown}? \"{f}\"\n: {{script: [x]}}\n");
    assert_eq!(copied(&[("unknown", unknown), ("known", known)]), []);
}

/// D703: the other places that copied a text, or a name of up to the file's
/// length, once per list entry or job, and no unit paid for it.
#[test]
fn aliased_texts_are_not_copied_per_entry() {
    let _lock = serial();
    let (f, list) = ("f".repeat(TEXT), "*f,".repeat(TIMES));
    let anchor = format!(".f: &f \"{f}\"\n");
    let key = format!("? \"{f}\"\n:");
    let jobs: String = (0..TIMES)
        .map(|j| format!("j{j}: {{extends: *f}}\n"))
        .collect();
    let refs = "[!reference [none]],".repeat(TIMES);
    let rows = [
        ("extends: not a mapping", format!("{anchor}{key} x\n{jobs}")),
        (
            "extends: circular",
            format!("{anchor}{key} {{extends: *f}}\n{jobs}"),
        ),
        (
            "inherit",
            format!("{anchor}j: {{inherit: {{variables: [{list}], default: [{list}]}}}}\n"),
        ),
        (
            "!reference that fails",
            format!(".l: &l [{refs}]\n{key} *l\nj:\n  script: !reference [\"{f}\"]\n"),
        ),
    ];
    assert_eq!(copied(&rows), []);
}

/// D709: the values below one top-level key share its name, and the lines of
/// a file are indexed only while its references are read.
#[test]
fn a_files_keys_and_lines_are_kept_once() {
    let _lock = serial();
    // The tree holds the key once per value (D558); no more is kept.
    let keys: String = (0..TIMES).map(|k| format!("k{k}: x,")).collect();
    let text = format!("? \"{}\"\n: &m {{{keys}}}\n.z: *m\n", "f".repeat(TEXT));
    let texts = followed_texts(&text, &[]);
    assert!(texts <= TIMES + MAX_TEXTS, "{texts} texts");
    // 40 files of 64 KB of line ends: an index takes 16 bytes a line.
    let files: Vec<(String, String)> = (0..40)
        .map(|i| {
            let read = format!("t{i}:\n  a: [x]\nj{i}:\n  b: !reference [t{i}, a]\n");
            (format!("n{i}.yml"), read + &"\n".repeat(TEXT))
        })
        .collect();
    let more: Vec<(&str, &str)> = files.iter().map(|(f, t)| (&**f, &**t)).collect();
    let names: Vec<&str> = files.iter().map(|(f, _)| &**f).collect();
    let texts = followed_texts(&format!("include: [{}]\n", names.join(", ")), &more);
    assert!(texts <= 4 * MAX_TEXTS, "{texts} texts");
}

/// D710: all of a file's tree is paid for when the file is loaded, also the
/// documents that GitLab does not read and the arguments of a `!reference`,
/// whose facts are kept while the project is read (D629).
#[test]
fn trees_of_many_files_are_paid_for() {
    let _lock = serial();
    let list = "a,".repeat(15_000);
    let rows = [
        ("a document not read", format!("---\nx: [{list}]\n")),
        ("documents not read", "---\na\n".repeat(5000)),
        ("arguments", format!(".x: !reference [{list}]\n")),
        ("arguments of a tag", format!(".x: !tag [{list}]\n")),
        (
            "arguments not read",
            format!("---\nx: !reference [{list}]\n"),
        ),
    ];
    let cost = |(what, text): (&'static str, String)| {
        let files: Vec<(String, String)> = (0..40)
            .map(|i| (format!("n{i}.yml"), format!(".y{i}: x\n{text}")))
            .collect();
        let more: Vec<(&str, &str)> = files.iter().map(|(f, t)| (&**f, &**t)).collect();
        let names: Vec<&str> = files.iter().map(|(f, _)| &**f).collect();
        let build = format!("include: [{}]\n", names.join(", "));
        let (peak, over) = followed_peak(("build.yml", &build), &more, LOW_CAP);
        eprintln!("{what}: {} B/unit, over: {over}", peak / LOW_CAP);
        (what, over && peak <= MAX_BYTES_PER_UNIT * LOW_CAP)
    };
    let unpaid = rows.into_iter().map(cost).filter(|(_, paid)| !paid);
    assert_eq!(unpaid.collect::<Vec<_>>(), []);
}

/// D707: a use's reason is cut when the use is kept, not when it is printed.
#[test]
fn reasons_of_uses_are_cut() {
    let _lock = serial();
    // Below the 64 KiB one value may read (D316), or that is the reason.
    let (name, list) = ("v".repeat(TEXT - 1024), "*f,".repeat(TIMES));
    let text = format!(
        "variables:\n  B: &f \"${name}\"\n  ? \"{name}\"\n  : $B\n\
         j: {{script: [x], services: [{list}]}}\n"
    );
    assert_eq!(copied(&[("cycle", text)]), []);
}

/// D708: a script is kept once, not per chart that it names, and so is the
/// version that the charts of one command share.
#[test]
fn charts_of_a_script_share_its_text() {
    let _lock = serial();
    let image = "a: {image: \"$TAG/x\"}\n";
    let lines = "  - |\n".to_string() + &"    helm pull oci://r.io/a/b --version 1\n".repeat(1000);
    let version = format!(
        "  - \"helm pull --version {} {}\"\n",
        "1".repeat(TEXT),
        "oci://r.io/a/b ".repeat(TIMES)
    );
    let rows = [
        ("lines", format!("{image}j:\n  script:\n{lines}")),
        ("version", format!("{image}j:\n  script:\n{version}")),
    ];
    assert_eq!(copied(&rows), []);
}

/// Security review 4, P1 and P2: an alias of an anchor that lies in another
/// anchor repeats what is below it for a few bytes; the copies share it.
#[test]
fn nested_anchors_share_what_they_hold() {
    let _lock = serial();
    let nested = |inner: String| {
        let anchors = (0..TIMES).rev();
        let nest = anchors.fold(inner, |inner, i| format!("&a{i} [{inner}]"));
        let aliases: String = (0..TIMES).map(|i| format!("*a{i},")).collect();
        format!("j: {{script: [{nest}, {aliases}]}}\n")
    };
    let rows = [
        ("text", nested(format!("\"{}\"", "xa".repeat(TEXT / 2)))),
        ("names", nested(format!("\"{}\"", "$a".repeat(TEXT / 2)))),
        ("key", nested(format!("{{? \"{}\" : x}}", "k".repeat(TEXT)))),
        (
            "!reference",
            nested(format!("!reference [\"{}\", x]", "r".repeat(TEXT))),
        ),
    ];
    assert_eq!(copied(&rows), []);
}

/// Security review 4, P1: the lists that read one long text share its names.
#[test]
fn long_name_is_shared_by_the_lists_that_read_it() {
    let _lock = serial();
    let (name, lists) = ("v".repeat(TEXT), "[*f],".repeat(TIMES));
    let text = format!(".f: &f \"${name}\"\nj: {{script: [{lists}]}}\n");
    assert_eq!(copied(&[("lists", text)]), []);
}

/// D706: the bindings that a job's scope copies, with the reason why a value
/// is not readable, are paid for: jobs may share them through `extends`, and a
/// reason names a followed file by a label of up to 1.5 KB.
#[test]
fn bindings_of_shared_variables_cost_at_most_55_bytes_per_unit() {
    let _lock = serial();
    let file = format!("{}.yml", "l".repeat(1000));
    let vars = |value: &str| {
        (0..500)
            .map(|i| format!("V{i}: {value},"))
            .collect::<String>()
    };
    let jobs = |body: &str| {
        (0..500)
            .map(|j| format!("j{j}: {{{body}}}\n"))
            .collect::<String>()
    };
    let shared = |key: &str, value: String| {
        let jobs = jobs("extends: .t");
        format!(".t: {{script: [x], {key}: {value}}}\n{jobs}")
    };
    let long = format!(".v: &v {{? \"{}\" : [x]}}\n", "v".repeat(16 << 10));
    let rows = [
        ("null", shared("variables", format!("{{{}}}", vars("")))),
        (
            "typed",
            shared("variables", format!("{{{}}}", vars("1.20"))),
        ),
        (
            "!reference",
            shared("variables", format!("{{{}}}", vars("!reference [no]"))),
        ),
        (
            "rules",
            shared("rules", format!("[{{variables: {{{}}}}}]", vars("x"))),
        ),
        (
            "matrix",
            shared("parallel", format!("{{matrix: [{{{}}}]}}", vars("x"))),
        ),
        (
            "a list per job",
            long.clone() + &jobs("rules: [{variables: *v}], script: [x]"),
        ),
        (
            "a matrix per job",
            long + &jobs("parallel: {matrix: [*v]}, script: [x]"),
        ),
    ];
    assert_eq!(dear(&file, &rows), []);
}

/// D706: a copied text costs at most as much per unit as anything else, however
/// long it is: the value that each use of a list composes, its job's name.
#[test]
fn long_copies_cost_at_most_55_bytes_per_unit() {
    let _lock = serial();
    let (long, list) = ("k".repeat(32 << 10), "*f,".repeat(900));
    let read = |value: &str| format!("variables: {{TAG: x}}\n.h: &f \"{value}\"\n");
    let uses = format!("{{script: [x], services: [{list}]}}\n");
    let rows = [
        (
            "a value per use",
            read(&format!("$TAG/{long}")) + "j: " + &uses,
        ),
        (
            "a job name per use",
            read("$TAG") + &format!(".t: {uses}? \"{long}\"\n: {{extends: .t}}\n"),
        ),
    ];
    assert_eq!(dear("build.yml", &rows), []);
}

/// The rows `(what, text)` whose model, from a followed file `name`, peaks at
/// more than [`MAX_BYTES_PER_UNIT`] at the low cap, which each exceeds.
fn dear(name: &str, rows: &[(&'static str, String)]) -> Vec<(&'static str, usize)> {
    let cost = |(what, text): &(&'static str, String)| {
        // Below what a file reserves: the model parses it, then exceeds.
        assert!(9 * text.len() < LOW_CAP, "{what}: {} bytes", text.len());
        let (peak, over) = followed_peak((name, text), &[], LOW_CAP);
        assert!(over, "{what}: fits the cap");
        eprintln!("{what}: {} B/unit", peak / LOW_CAP);
        (*what, peak / LOW_CAP)
    };
    let costs = rows.iter().map(cost);
    costs.filter(|(_, b)| *b > MAX_BYTES_PER_UNIT).collect()
}

/// D707: a use pays for all it keeps: itself, its parts, the definitions it
/// read and the copy of the text that its target holds. Jobs repeat it through
/// `extends`, a list through aliases.
#[test]
fn uses_cost_at_most_55_bytes_per_unit() {
    let _lock = serial();
    let list = "*f,".repeat(8000);
    let jobs: String = (0..500)
        .map(|j| format!("j{j}: {{extends: .t}}\n"))
        .collect();
    let shared = |image: &str| {
        let services = format!("\"{image}\",").repeat(500);
        format!("variables: {{A: x}}\n.t: {{script: [x], services: [{services}]}}\n{jobs}")
    };
    // `a`'s target is of the kind of `j`'s uses: they are joined to it.
    let aliased = |image: &str, vars: &str| {
        format!(
            "variables: {{A: x{vars}}}\na: {{services: [&f \"{image}\"]}}\n\
             j: {{script: [x], services: [{list}]}}\n"
        )
    };
    let (reads, vars): (String, String) = (0..500)
        .map(|i| (format!("$V{i}"), format!(", V{i}: x")))
        .unzip();
    let name = "v".repeat(4 << 10);
    let rows = [
        ("composed", shared("$A")),
        ("two variables", shared("$A/$A:1")),
        ("undefined", shared("$NOPE")),
        ("parts", aliased(&"$A".repeat(2000), "")),
        ("texts", aliased(&format!("$A/{name}"), "")),
        ("definitions", aliased(&format!("{reads}$NOPE"), &vars)),
        ("targets", aliased(&format!("$NOPE/{name}"), "")),
    ];
    assert_eq!(dear("build.yml", &rows), []);
}

/// D707: two models that spend nearly all their units on uses are within the
/// 500 MB of D387 together: each keeps at most 12 bytes per unit.
#[test]
fn two_models_of_uses_fit_the_target() {
    let _lock = serial();
    let services = "\"$A\",".repeat(500);
    let jobs: String = (0..500)
        .map(|j| format!("j{j}: {{extends: .t}}\n"))
        .collect();
    let text = format!("variables: {{A: x}}\n.t: {{script: [x], services: [{services}]}}\n{jobs}");
    let (peak, over) = followed_peak(("build.yml", &text), &[], LOW_CAP);
    assert!(over && peak <= 12 * LOW_CAP, "{} B/unit", peak / LOW_CAP);
}

/// D706: a definition keeps where it is written, cut as a printer cuts it.
#[test]
fn definitions_do_not_copy_their_job_name() {
    let _lock = serial();
    let vars: String = (0..TIMES).map(|i| format!("V{i}: *f,")).collect();
    let text = format!(
        "? \"{}\"\n: {{variables: {{X: &f x}}}}\nj: {{script: [x], variables: {{{vars}}}}}\n",
        "k".repeat(TEXT)
    );
    assert_eq!(copied(&[("scope", text)]), []);
}

/// D706: a run file's `!reference` and value are in a reason, which is cut
/// where it is made, not copied per job or alias.
#[test]
fn reasons_of_a_run_file_are_cut() {
    let _lock = serial();
    let name = "f".repeat(TEXT);
    let jobs: String = (0..TIMES)
        .map(|j| format!("j{j}: {{script: [x]}}\n"))
        .collect();
    let (list, vars): (String, String) = (0..TIMES).map(|i| ("*r,", format!("V{i}: *n,"))).unzip();
    let rows = [
        (
            "variables: !reference",
            format!("variables: !reference [\"{name}\"]\n{jobs}"),
        ),
        (
            "aliases of a !reference",
            format!(".r: &r !reference [\"{name}\"]\nj: {{script: [{list}]}}\n"),
        ),
        (
            "an unquoted number",
            format!(
                ".n: &n 0{}\nj: {{script: [x], variables: {{{vars}}}}}\n",
                "1".repeat(TEXT)
            ),
        ),
    ];
    let texts = |text: &str| {
        let files = MemFiles::new().run(MAIN, text);
        let live = A.live();
        A.reset_peak();
        drop(project(&files, DEFAULT));
        (A.peak() - live) / TEXT
    };
    let rows = rows.map(|(what, text)| (what, texts(&text)));
    let copied: Vec<_> = rows.iter().filter(|(_, n)| *n > MAX_TEXTS).collect();
    assert!(copied.is_empty(), "{copied:?} of {rows:?}");
}

/// D706 (security review 5, M1): a `!reference` of a followed file keeps where
/// it is written, cut as a printer cuts it, not the file's label: past
/// `TEXT_MAX`, a longer label costs no more per tag.
#[test]
fn references_do_not_copy_their_file_label() {
    let _lock = serial();
    const TAGS: usize = 1000;
    let peak = |tag: &str, label: usize| {
        let list = format!("{tag},").repeat(TAGS);
        let text = format!("j: {{needs: [{list}]}}\n");
        let name = format!("{}.yml", "l".repeat(label));
        followed_peak((&name, &text), &[], DEFAULT).0
    };
    let tags = ["!reference x", "!reference [a]"];
    // Per tag, what 700 more bytes of label cost.
    let rows = tags.map(|tag| {
        let more = peak(tag, 1000).saturating_sub(peak(tag, 300));
        (tag, more / TAGS)
    });
    let copied: Vec<_> = rows.iter().filter(|(_, bytes)| *bytes > 100).collect();
    assert!(copied.is_empty(), "{copied:?} of {rows:?}");
}

/// D703: a value that reads many names is read outside a use: one occurrence
/// per name, each with the reading variable's name.
#[test]
fn long_name_is_not_copied_per_read() {
    let _lock = serial();
    let name = "v".repeat(TEXT);
    let (reads, others): (String, String) = (0..TIMES)
        .map(|i| (format!("$V{i} "), format!("  V{i}: x\n")))
        .unzip();
    let text = format!("variables:\n  ? \"{name}\"\n  : \"{reads}\"\n{others}j: {{script: [x]}}\n");
    assert_eq!(copied(&[("closure", text)]), []);
}

/// D703: a use that reads a conditional include's variable keeps why it
/// fails and what it reads otherwise, not the variable's name.
#[test]
fn long_conditional_name_is_not_copied_per_use() {
    let _lock = serial();
    // Below the 64 KiB one value may read (D316), or the use fails before.
    let (name, list) = ("v".repeat(TEXT - 1024), "*f,".repeat(TIMES));
    let over = format!("j:\n  variables:\n    ? \"{name}\"\n    : x\n");
    let include = "include: {local: over.yml, rules: [{if: $X}]}\n";
    let build = format!(
        "{include}.f: &f \"${name}/a\"\nvariables:\n  ? \"{name}\"\n  : y\nj: {{services: [{list}]}}\n"
    );
    let texts = followed_texts(&build, &[("over.yml", &over)]);
    assert!(texts <= MAX_TEXTS, "{texts} texts");
}

/// D703: what a conditional include replaces is kept with the name of its
/// job, once per replaced key.
#[test]
fn replaced_values_share_their_job_name() {
    let _lock = serial();
    let keys: String = (0..TIMES).map(|k| format!("k{k}: x,")).collect();
    let job = format!(".m: &m {{{keys}}}\n? \"{}\"\n: *m\n", "f".repeat(TEXT));
    let build = "include: [base.yml, {local: over.yml, rules: [{if: $X}]}]\n";
    let texts = followed_texts(build, &[("base.yml", &job), ("over.yml", &job)]);
    assert!(texts <= MAX_TEXTS, "{texts} texts");
}

/// D703: jobs that share a list of paths start each child once.
#[test]
fn started_children_are_kept_once() {
    let _lock = serial();
    let paths = format!("{MAIN},").repeat(2000);
    let jobs: String = (0..500)
        .map(|j| format!("j{j}: {{extends: .t}}\n"))
        .collect();
    let text = format!(".t: {{trigger: {{include: [{paths}]}}}}\n{jobs}");
    // One million paths of 14 bytes.
    let texts = followed_texts(&text, &[]);
    assert!(texts <= 10 * MAX_TEXTS, "{texts} texts");
}

/// D703: a name forwarded to many children is paid for by its length.
#[test]
fn forwarded_names_are_paid_by_length() {
    let _lock = serial();
    let (name, n) = ("v".repeat(TEXT), 400);
    let list: String = (0..n).map(|i| format!("c{i}.yml,")).collect();
    let text =
        format!("variables:\n  ? \"{name}\"\n  : x\nj: {{trigger: {{include: [{list}]}}}}\n");
    let main = MemFiles::new().run(MAIN, &text);
    let files = (0..n).fold(main, |f, i| f.repo(&format!("c{i}.yml"), "x: y\n"));
    let model = project(&files, 9 * text.len());
    assert_eq!(model.exceeded, Some(Exceeded::Budget));
}

/// D703: one job's uses stop at the budget. Below it each may copy its text;
/// what they pay for that is the budget's part (D387).
#[test]
fn uses_of_one_job_stop_at_the_budget() {
    let _lock = serial();
    let (f, n) = ("f".repeat(16 << 10), 2000);
    let list = "*f,".repeat(n);
    let text = format!("variables: {{A: x}}\n.f: &f \"$A/{f}\"\nj: {{services: [{list}]}}\n");
    // Just what the file reserves: room for the copies of some 700 uses.
    let model = project(&MemFiles::new().run(MAIN, &text), 9 * text.len());
    assert_eq!(model.exceeded, Some(Exceeded::Budget));
    assert!(model.uses.len() < n / 2, "{} uses", model.uses.len());
}

// ---- the whole pass before it is enabled (V1d2b.T19b, D408) ----

/// A shape's files: the walked run files, then the repository files.
struct Input {
    runs: Vec<(String, String)>,
    repos: Vec<(String, String)>,
}

/// The one pinnable group of every pass row: the post-check builds its
/// second model while the first is alive.
const PIN: (&str, &str) = (
    "pin.yml",
    "variables:\n  PIN_IMG: ghcr.io/o/pin:1.0\npin:\n  image: $PIN_IMG\n  script: [echo]\n",
);

impl Input {
    /// `files` and the pinnable group's run file.
    fn of(files: &MemFiles) -> Input {
        let all = (0..).map_while(|i| files.file(pin_core::origin::FileId(i)));
        let (mut runs, mut repos) = (Vec::new(), Vec::new());
        for f in all {
            let text = f.text.as_deref().expect("a shape's files are readable");
            let side = if f.in_run { &mut runs } else { &mut repos };
            side.push((f.rel.clone(), text.to_owned()));
        }
        runs.push((PIN.0.to_owned(), PIN.1.to_owned()));
        Input { runs, repos }
    }

    /// The `MemFiles` of the pass's reader: the table's run files in its
    /// order (its ids), then the repository files.
    fn mem<'t>(&self, runs: impl IntoIterator<Item = (&'t str, &'t str)>) -> MemFiles {
        let m = runs
            .into_iter()
            .fold(MemFiles::new(), |m, (r, t)| m.run(r, t));
        (self.repos.iter()).fold(m, |m, (r, t)| m.repo(r, t))
    }

    fn files(&self) -> MemFiles {
        self.mem(self.runs.iter().map(|(r, t)| (r.as_str(), t.as_str())))
    }
}

/// What one pass cost: heap peak over the live bytes before it, the
/// process's `VmHWM`.
struct PassCost {
    report: pin_core::report::Report,
    heap: usize,
    rss: usize,
    secs: f64,
}

/// One pass (`run_project_in`, pin mode) over `input` at the default cap:
/// the run files on disk under the crate's `.tmp/`, the reader a
/// `MemFiles` of the table and `input`'s repository files, the fakes.
fn pass_cost(
    rt: &tokio::runtime::Runtime,
    f: &common::Fakes,
    name: &str,
    input: &Input,
) -> PassCost {
    use pin_core::files::ProjectFile;
    use pin_core::plugin::DynPlugin;
    use pin_core::run::{Repo, Route, RunOptions, run_project_in};
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(format!(".tmp/budget-pass-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for (rel, text) in &input.runs {
        let p = dir.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }
    let sel = Selection::from(KindSet::defaults(&KINDS));
    let plugin: &dyn DynPlugin = &GitlabCi;
    let routes: Vec<Route> = (input.runs.iter())
        .map(|(rel, _)| Route {
            plugin,
            sel: &sel,
            path: dir.join(rel),
            display: rel.clone(),
        })
        .collect();
    let o = RunOptions {
        dry_run: false,
        check: false,
        concurrency: 4,
    };
    let ctx = pass_ctx(f);
    let read = |_: &std::path::Path, table: Vec<ProjectFile>, _: u32| {
        let runs = table
            .iter()
            .map(|t| (t.rel.as_str(), t.text.as_deref().unwrap()));
        let files: Box<dyn ProjectFiles + Sync> = Box::new(input.mem(runs));
        Ok(files)
    };
    let env = ProjectEnv {
        git_root: dir.clone(),
        ..env(DEFAULT)
    };
    let repo = Repo {
        root: &dir,
        reader: &read,
        env,
    };
    let base = A.live();
    A.reset_peak();
    let t = Instant::now();
    let report = rt.block_on(run_project_in(&routes, &ctx, o, &repo));
    let (heap, rss, secs) = (
        A.peak() - base,
        status_bytes("VmHWM:"),
        t.elapsed().as_secs_f64(),
    );
    let _ = std::fs::remove_dir_all(&dir);
    PassCost {
        report,
        heap,
        rss,
        secs,
    }
}

/// The fakes on a fresh ctx; the fake registry answers every host the
/// shapes compose to (no test reaches the network).
fn pass_ctx(f: &common::Fakes) -> pin_core::run::Ctx {
    use pin_core::run::{Ctx, ResolverEnv, UpdatePolicy, now_unix};
    let mut env = ResolverEnv::default();
    env.gitlab.primary = "gitlab.example.com".into();
    let hosts = ["docker.io", "ghcr.io", "registry.example.com"];
    let registry = pin_core::oci::RegistryClient::new(
        Default::default(),
        hosts.map(|h| (h.to_string(), f.registry.uri())).into(),
    );
    Ctx::new(UpdatePolicy::for_tests(), now_unix(), env)
        .with_oci(Ok(registry))
        .with_gitlab("gitlab.example.com", Ok(common::gitlab_client(f)))
}

/// The row of the pinnable group.
fn pin_row(r: &pin_core::report::Report) -> &pin_core::report::Row {
    let mut rows = r.results.iter().filter(|row| row.file == PIN.0);
    let row = rows
        .next()
        .unwrap_or_else(|| panic!("a row in {}: {r:?}", PIN.0));
    assert!(rows.next().is_none(), "one row in {}: {r:?}", PIN.0);
    row
}

/// The largest size of `shape` whose files with the pinnable group fit the
/// default cap, and whether that size spends ≥ 90 % of it (`false` when
/// the shape cannot reach the cap: its largest size is taken).
fn at_cap(shape: &Shape) -> (usize, bool) {
    let Fit {
        fit, reaches_cap, ..
    } = fit_size(shape, DEFAULT);
    let mut n = fit.max(shape.from);
    let files = |n| Input::of(&(shape.build)(n)).files();
    while n > shape.from && project(&files(n), DEFAULT).exceeded.is_some() {
        n -= (n / 100).max(1);
    }
    let at_90 = reaches_cap && project(&files(n), DEFAULT / 10 * 9).exceeded.is_some();
    (n, at_90)
}

/// The process's `key` line of `/proc/self/status` (`VmHWM`, `VmRSS`), in
/// bytes.
fn status_bytes(key: &str) -> usize {
    let status = std::fs::read_to_string("/proc/self/status").unwrap();
    let line = status.lines().find(|l| l.starts_with(key)).unwrap();
    let kb: usize = line.split_whitespace().nth(1).unwrap().parse().unwrap();
    kb * 1024
}

/// The text of an exceeded first model's rows (`exceeded_reason(Budget)`).
const BUDGET_TEXT: &str = "the project model exceeds its limit (raise limits.project-units)";

/// `hostile_2mb_file_stays_bounded`'s file, a job of `child_pass_cost`.
const FLOW: &str = "flow2mb";
/// `large_config` and `dense_services` (V1d2b.T34): one child each.
const LARGE: &str = "large";
const DENSE: &str = "dense";

fn flow_2mb() -> MemFiles {
    MemFiles::new().run(MAIN, &format!("s: [{}]\n", "1,".repeat(1 << 20)))
}

/// What one pass cost in its own process.
struct Cost {
    heap: usize,
    rss: usize,
    secs: f64,
    rows: usize,
}

/// The pass over `name` (a shape, or `FLOW`) at size `n` in its own
/// process: the test binary again, running only `child_pass_cost`. M4 (d)
/// as built (V1d2b.T19b): `VmHWM` is per process and monotonic, and the
/// memory the sizing frees stays resident (fanout: 922 MB after it), so a
/// pass measured in the sizing's process reads the sizing; resetting
/// `VmHWM` (`/proc/self/clear_refs`) only brings it down to that RSS.
fn cost_in_child(name: &str, n: usize) -> Cost {
    let exe = std::env::current_exe().expect("the test binary");
    let args = ["child_pass_cost", "--exact", "--ignored", "--nocapture"];
    let out = std::process::Command::new(exe)
        .args(args)
        .env("BUDGET_PASS", format!("{name}:{n}"))
        // checkpoint 2b L4: glibc arenas per thread move RSS with the core
        // count; two arenas (and two workers, `child_pass_cost`) on any host
        .env("MALLOC_ARENA_MAX", "2")
        .output()
        .expect("the test binary runs");
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{name}: {stdout}\n{stderr}");
    let line = (stdout.lines().find_map(|l| l.split_once("COST ")))
        .unwrap_or_else(|| panic!("{name}: no cost in {stdout}"))
        .1;
    let field = |k: &str| {
        (line
            .split(' ')
            .find_map(|kv| kv.strip_prefix(k)?.strip_prefix('=')))
        .unwrap_or_else(|| panic!("{k} in {line}"))
    };
    Cost {
        heap: field("heap").parse().unwrap(),
        rss: field("rss").parse().unwrap(),
        secs: field("secs").parse().unwrap(),
        rows: field("rows").parse().unwrap(),
    }
}

/// The child of `cost_in_child` (`BUDGET_PASS=<name>:<n>`): one pass over
/// the job's files and the pinnable group; asserts the group's row and
/// prints the cost.
#[test]
#[ignore = "release: one pass per process"]
fn child_pass_cost() {
    let Ok(job) = std::env::var("BUDGET_PASS") else {
        return; // not asked for: `--ignored` runs every ignored test
    };
    let (name, n) = job.split_once(':').expect("<name>:<n>");
    let input = Input::of(&match name {
        FLOW => flow_2mb(),
        LARGE => large_config(),
        DENSE => dense_services(),
        _ => (SHAPES
            .iter()
            .find(|s| s.name == name)
            .expect("a shape")
            .build)(n.parse().unwrap()),
    });
    // two workers, not one per CPU: the RSS does not follow the host (L4)
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap();
    let fakes = rt.block_on(common::start_fakes());
    let c = pass_cost(&rt, &fakes, name, &input);
    let pin = pin_row(&c.report);
    if name == FLOW || name == DENSE {
        // the model exceeds: one model; the group's row names the cause
        assert_eq!(pin.status, pin_core::report::Status::Skipped, "{pin:?}");
        assert_eq!(pin.reason.as_deref(), Some(BUDGET_TEXT));
    } else {
        // pinned: the post-check built its second model with the first alive
        assert_eq!(
            pin.status,
            pin_core::report::Status::Pinned,
            "{name}: {pin:?}"
        );
        assert!(pin.var.is_some(), "{name}: the group's row");
    }
    let rows = c.report.results.len();
    println!(
        "COST heap={} rss={} secs={} rows={rows}",
        c.heap, c.rss, c.secs
    );
}

fn print_cost(name: &str, n: usize, at_90: bool, c: &Cost) {
    println!(
        "PASS {name:<10} n={n:>7} ≥90%={at_90:<5} heap {:>6.1} MB  VmHWM {:>6.1} MB  {:>5.2}s  rows {}",
        mb(c.heap),
        mb(c.rss),
        c.secs,
        c.rows,
    );
}

/// Peak RSS of the pass (D408, M4 (c)).
const TARGET_RSS: usize = 700_000_000;
/// The 2 MiB flow file: one model keeps about 520 MB heap and 650 MB RSS
/// (T30 residual (1)); D408 accepts 600 MB and 750 MB for this row only.
const FLOW_HEAP: usize = 600_000_000;
const FLOW_RSS: usize = 750_000_000;

/// M4 (c): each hostile §G.4 shape at ≥ 90 % of the default cap, without
/// exceeding it, with one pinnable group: the whole pass with the
/// post-check (two models alive) stays ≤ 500 MB heap and ≤ 700 MB RSS,
/// each in its own process (`cost_in_child`).
#[test]
#[ignore = "release"]
fn pass_peak_memory_hostile_at_cap() {
    let _lock = serial();
    let mut misses = Vec::new();
    for shape in shapes() {
        let (n, at_90) = at_cap(shape);
        let c = cost_in_child(shape.name, n);
        print_cost(shape.name, n, at_90, &c);
        if !at_90 {
            misses.push(format!("{}: below 90 % of the cap at n={n}", shape.name));
        }
        if c.heap > TARGET_BYTES || c.rss > TARGET_RSS {
            let (h, r) = (mb(c.heap), mb(c.rss));
            misses.push(format!("{}: heap {h:.0} MB, VmHWM {r:.0} MB", shape.name));
        }
    }
    assert!(misses.is_empty(), "{misses:#?}");
}

/// M4 (c), T30 residual (1): `hostile_2mb_file_stays_bounded`'s file and
/// the pinnable group; the model exceeds, so one model and the group's row
/// `skipped (<exceeded_reason>)` (asserted by the child); heap ≤ 600 MB,
/// RSS ≤ 750 MB (D408).
#[test]
#[ignore = "release"]
fn pass_peak_memory_2mb_flow_file() {
    let _lock = serial();
    let c = cost_in_child(FLOW, 1 << 20);
    print_cost(FLOW, 1 << 20, false, &c);
    assert!(c.heap <= FLOW_HEAP, "{:.0} MB", mb(c.heap));
    assert!(c.rss <= FLOW_RSS, "VmHWM {:.0} MB", mb(c.rss));
}

/// M4 (d) as built: a pass's `VmHWM` is its own process's, not what the
/// measuring process touched before it.
#[test]
#[ignore = "release"]
fn vmhwm_is_per_shape() {
    let _lock = serial();
    const BIG: usize = 256 << 20;
    let touched = std::hint::black_box(vec![1u8; BIG]);
    assert!(
        status_bytes("VmRSS:") >= BIG / 4 * 3,
        "the allocation is touched"
    );
    let c = cost_in_child("deepchain", 1);
    drop(touched);
    assert!(c.rss < 64 << 20, "{:.0} MB", mb(c.rss));
}

/// V1d2b.T34 (D408, §L.1a L2): the 2 MB extends-heavy config with 200
/// variable uses, the whole pass (pre-scan, model, post-check model) in its
/// own process: heap ≤ 500 MB and VmHWM ≤ 700 MB.
#[test]
#[ignore = "release"]
fn pass_peak_memory_large_config() {
    let _lock = serial();
    let c = cost_in_child(LARGE, 0);
    print_cost(LARGE, 0, false, &c);
    assert!(c.heap <= TARGET_BYTES, "{:.0} MB", mb(c.heap));
    assert!(c.rss <= TARGET_RSS, "VmHWM {:.0} MB", mb(c.rss));
}

/// The dense services file (T26 N4, D408 residual): one row per `$` target
/// past the cap was already there before the pass (main e76b3ff: 12.9 GB
/// RSS, 539 s), and the 1.4 M rows alone are ~400 MB; a regression bound at
/// the measured peak + ~10 % (2 992 MB heap, 2 337 MB VmHWM, V1d2b.T34;
/// 3 132 MB and 2 526 MB before and after V1e-1d).
const DENSE_HEAP: usize = 3_300_000_000;
const DENSE_RSS: usize = 2_600_000_000;

/// V1d2b.T34 (T26 N4): one 4 MiB run file `services: [$A, …]` past the cap
/// (the model exceeds: the group's row is skipped, asserted by the child):
/// within the regression bound of D408's residual (`DENSE_HEAP`,
/// `DENSE_RSS`), not the 500/700 MB target.
#[test]
#[ignore = "release"]
fn pass_peak_memory_dense_services_file() {
    let _lock = serial();
    let c = cost_in_child(DENSE, 0);
    print_cost(DENSE, 0, false, &c);
    assert!(c.heap <= DENSE_HEAP, "{:.0} MB", mb(c.heap));
    assert!(c.rss <= DENSE_RSS, "VmHWM {:.0} MB", mb(c.rss));
}

// ---- the follow-heavy case (V1e1a.T42; review M4, M6) ----

/// 150 followed files (the request cap, D506) of 64 KiB each (the longest
/// file the V1e1a.T41 chain test serves).
const FOLLOWED_FILES: usize = 150;
const FOLLOWED_FILE_BYTES: usize = 64 << 10;
/// The plan's bound (V1e1a.T42): heap peak within 10 × the followed bytes.
/// Measured 10.7 × after V1e-1d (105 MB heap, 129 MB VmHWM; 22.3 × while
/// every file kept its YAML tree, D565, and 13.4 × while every copy of a map
/// held its own keys, D631). The peak is one model's: the first is dropped to
/// its uses before the second is built. It holds each followed file's
/// `Value`, the merged pipeline's copies and the job scopes, as for every
/// shape of this file. The assertion is the regression bound at the
/// measurement + 15 %; the plan's 10 × needs more (D565).
const FOLLOW_HEAP: usize = 120_300_000;
const FOLLOW_RSS: usize = 148_300_000;

/// The two bodies of a followed file, both about 64 KiB: `Realistic` is
/// what a shared template looks like (jobs of ~700 bytes: image, variables,
/// eight script lines, rules); `Dense` the most nodes a 64 KiB file holds
/// as jobs (~100 bytes each), the worst case the model budget bounds.
#[derive(Clone, Copy, PartialEq)]
enum Body {
    Realistic,
    Dense,
}

impl Body {
    fn name(self) -> &'static str {
        match self {
            Body::Realistic => "realistic",
            Body::Dense => "dense",
        }
    }

    /// Followed file `k`; the marker rides in a value nothing reads (D502,
    /// §G.1b).
    fn text(self, k: usize) -> String {
        let mut text = String::from("variables:\n  UNUSED: \"glpat-secret::never-sent\"\n");
        for j in 0.. {
            let job = match self {
                Body::Dense => format!(
                    "f{k}j{j}:\n  stage: test\n  image: registry.example.com/teama/img{j}:1.{j}\n  script:\n    - echo {k} {j}\n"
                ),
                Body::Realistic => {
                    let script: String = (0..8)
                        .map(|l| format!("    - ./scripts/run-tests.sh --target \"{k}-{j}-{l}\" --report junit.xml\n"))
                        .collect();
                    format!(
                        "f{k}j{j}:\n  stage: test\n  image: registry.example.com/teama/img{j}:1.{j}\n  variables:\n    SUITE: \"{k}-{j}\"\n  script:\n{script}  rules:\n    - if: '$CI_COMMIT_BRANCH == \"main\"'\n"
                    )
                }
            };
            if text.len() + job.len() > FOLLOWED_FILE_BYTES {
                break;
            }
            text.push_str(&job);
        }
        text
    }
}

/// Followed file `k` of the final review's H2 shape (T46b, D567): 77 KB
/// within every VD54 cap whose paths hold about 245 MB, near D558's 256 MiB:
/// `.x<k>.v` nests 250 flow mappings around 38 000 ones.
fn deep_paths_text(k: usize) -> String {
    format!(
        "variables:\n  UNUSED: \"glpat-secret::never-sent\"\n.x{k}:\n  v: {}[{}1]{}\n",
        "{a: ".repeat(250),
        "1,".repeat(37_999),
        "}".repeat(250)
    )
}

/// The run file: it names `n` files and reads its own `$TAG`.
fn follow_run(n: usize) -> String {
    let includes: String = (0..n)
        .map(|k| format!("  - project: teama/ci-lib\n    file: f{k}.yml\n"))
        .collect();
    format!(
        "include:\n{includes}variables:\n  TAG: \"1.0\"\napp:\n  image: registry.example.com/teama/app:$TAG\n"
    )
}

/// The child of `pass_peak_memory_follow_heavy` (`BUDGET_FOLLOW=realistic`
/// or `dense`): the run file over `MemFiles` + `Followed` holding the 150
/// files, built the way the follow phase hands them to the model, two models
/// alive (the post-check). Prints the heap peak from before the texts exist,
/// the followed bytes, VmHWM and the first model's exceeded state.
#[test]
#[ignore = "release: one pass per process"]
fn child_follow_cost() {
    let Ok(which) = std::env::var("BUDGET_FOLLOW") else {
        return; // not asked for: `--ignored` runs every ignored test
    };
    let body = if which == "dense" {
        Body::Dense
    } else {
        Body::Realistic
    };
    // `deep<N>` (T46b): N files of the final review's H2 shape.
    let deep = which
        .strip_prefix("deep")
        .map(|n| n.parse::<usize>().unwrap());
    let n = deep.unwrap_or(FOLLOWED_FILES);
    use pin_core::files::Followed;
    use pin_core::follow::External;
    let before = A.live();
    A.reset_peak();
    let t = Instant::now();
    let base = MemFiles::new().run(MAIN, &follow_run(n));
    let mut files = Followed::new(&base);
    let mut bytes = 0;
    for k in 0..n {
        let text = match deep {
            Some(_) => deep_paths_text(k),
            None => body.text(k),
        };
        let file = format!("f{k}.yml");
        bytes += text.len();
        let e = External::Project {
            host: "gitlab.example.com".into(),
            project: "teama/ci-lib".into(),
            git_ref: None,
            file: file.clone(),
        };
        files.insert(e, false, &format!("teama/ci-lib:{file}"), Ok(text.into()));
    }
    let sel = Selection::from(KindSet::defaults(&KINDS));
    let kept: Vec<_> = (0..2)
        .map(|_| {
            let p = GitlabCi.project(&files, &env(DEFAULT), &sel);
            p.expect("gitlab-ci has a project model")
        })
        .collect();
    let secs = t.elapsed().as_secs_f64();
    let heap = A.peak() - before;
    println!(
        "FCOST heap={heap} rss={} followed={bytes} secs={secs:.2} exceeded={:?} uses={}",
        status_bytes("VmHWM:"),
        kept[0].exceeded,
        kept[0].uses.len(),
    );
}

/// One `child_follow_cost` process: (heap, VmHWM, followed bytes, the
/// exceeded state, the printed line).
fn follow_in_child(which: &str) -> (usize, usize, usize, String, String) {
    let exe = std::env::current_exe().expect("the test binary");
    let args = ["child_follow_cost", "--exact", "--ignored", "--nocapture"];
    let out = std::process::Command::new(exe)
        .args(args)
        .env("BUDGET_FOLLOW", which)
        .env("MALLOC_ARENA_MAX", "2")
        .output()
        .expect("the test binary runs");
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{which}: {stdout}\n{stderr}");
    let line = (stdout.lines().find_map(|l| l.split_once("FCOST ")))
        .unwrap_or_else(|| panic!("{which}: no cost in {stdout}"))
        .1
        .to_string();
    let field = |k: &str| {
        (line
            .split(' ')
            .find_map(|kv| kv.strip_prefix(k)?.strip_prefix('=')))
        .unwrap_or_else(|| panic!("{k} in {line}"))
        .to_string()
    };
    let num = |k: &str| field(k).parse::<usize>().unwrap();
    (
        num("heap"),
        num("rss"),
        num("followed"),
        field("exceeded"),
        line.clone(),
    )
}

/// V1e1a.T46b (D567): the realistic and dense follow-heavy sets (150 ×
/// 64 KiB) take a small part of the shared path budget, so the budget
/// refuses only hostile shapes.
#[test]
fn follow_heavy_paths_far_below_budget() {
    let _lock = serial(); // the allocator counters are the process's
    for body in [Body::Realistic, Body::Dense] {
        let mut left = pin_core::yaml::MAX_PATH_BYTES;
        for k in 0..FOLLOWED_FILES {
            pin_core::yaml::tree_within(&body.text(k), &mut left).unwrap();
        }
        let used = pin_core::yaml::MAX_PATH_BYTES - left;
        println!("PATHS {} {:.1} MB", body.name(), mb(used));
        assert!(
            used <= pin_core::yaml::MAX_PATH_BYTES / 4,
            "{}: {used}",
            body.name()
        );
    }
}

/// V1e1a.T46f (spot check F2, D571): 150 followed files refused after a
/// full walk (the spot check's shape: 110 000 items 80 sequences deep,
/// 220 KB, past `FOLLOWED_NODES`), checked in want order against one
/// project budget. Before, each was walked whole and took nothing (1.36 s
/// each, about 200 s); now the first takes what its paths hold, the second
/// is cut at what is left and takes the rest, and the others are cut at
/// their first path.
#[test]
#[ignore = "release"]
fn refused_followed_files_walk_once() {
    let _lock = serial();
    let text = format!(
        "v: {}{}1{}\n",
        "[".repeat(80),
        "1,".repeat(109_999),
        "]".repeat(80)
    );
    walks_once("REFUSED", &text);
}

/// [`FOLLOWED_FILES`] copies of `text` refused against one path budget: the
/// parser gets through at most `ONCE` texts in all (a full walk of each
/// would be 150), and the CPU time stays under 10 s.
fn walks_once(label: &str, text: &str) {
    const ONCE: usize = 3;
    let mut bound = CpuBound::new(label, 10.0);
    while bound.again() {
        let mut left = pin_core::yaml::MAX_PATH_BYTES;
        take_parsed();
        let start = thread_cpu();
        for _ in 0..FOLLOWED_FILES {
            let got = GitlabCi.external_ok(text, &mut left);
            assert_eq!(got, Err("too large".into()));
        }
        let secs = thread_cpu() - start;
        let parsed = take_parsed();
        println!(
            "{label} {FOLLOWED_FILES} files {secs:.2} s, left {left}, parsed {:.2} texts",
            parsed as f64 / text.len() as f64
        );
        assert_eq!(left, 0);
        // at least one text: a counter that stops counting gives 0
        assert!(parsed >= text.len(), "{parsed} of {}", text.len());
        assert!(parsed <= ONCE * text.len(), "{parsed} of {}", text.len());
        bound.took(secs);
    }
    bound.check();
}

/// V1e1a.T46i (review M1, D574): 150 followed files of the T46f shape plus
/// 400 tab separators (`kN:\tx`): each tab is a failed walk and a retry,
/// until `RETRY_BUDGET` runs out and the error stands. Before, each walk
/// was bounded alone and the file took only its size (24.7 s each, about
/// 62 min per pass); now the retries draw on the project budget, so the
/// first file spends it and the others are cut at their first path. Also
/// prints what one run file of this shape costs `scan` (unchanged: run
/// files keep a per-walk bound) and the loader's `tree_within` (charged).
#[test]
#[ignore = "release"]
fn tab_retry_followed_files_walk_once() {
    let _lock = serial();
    let tabs: String = (0..400).map(|i| format!("k{i}:\tx\n")).collect();
    let text = format!(
        "v: {}{}1{}\n{tabs}",
        "[".repeat(80),
        "1,".repeat(109_999),
        "]".repeat(80)
    );
    walks_once("TAB RETRIES", &text);
    let start = Instant::now();
    let mut run = pin_core::yaml::MAX_PATH_BYTES;
    let tree = pin_core::yaml::tree_within(&text, &mut run).map(|_| ());
    let tree_secs = start.elapsed().as_secs_f64();
    println!("RUN FILE tree_within {tree_secs:.2} s, left {run}, {tree:?}");
    let start = Instant::now();
    let scan = pin_core::yaml::scan(&text, pin_core::yaml::ScanOpts::default()).map(|_| ());
    let scan_secs = start.elapsed().as_secs_f64();
    println!("RUN FILE scan {scan_secs:.2} s, {scan:?}");
}

/// V1e1a.T46b (final review H2, D567): 14 followed files of 77 KB whose
/// paths each hold about 245 MB (before: 3.6 GB heap, 7.8 GB VmHWM, 157 s)
/// share one path budget per model: the first is loaded, the next is too
/// large, so the pass stays within the 500 MB / 700 MB targets.
#[test]
#[ignore = "release"]
fn pass_peak_memory_follow_deep_paths() {
    let _lock = serial();
    let (heap, rss, followed, _, line) = follow_in_child("deep14");
    println!(
        "PASS followdeep14 followed {:>5.1} MB  heap {:>6.1} MB  VmHWM {:>6.1} MB  {line}",
        mb(followed),
        mb(heap),
        mb(rss),
    );
    assert!(heap <= TARGET_BYTES && rss <= TARGET_RSS, "{line}");
}

/// V1e1a.T42 (review M4, M6): the follow-heavy case — 150 followed files ×
/// 64 KiB through `MemFiles` + `Followed`, two models alive, each body in
/// its own process like the other `pass_peak_memory_*` rows. A realistic
/// template set stays within the budget and within `FOLLOW_HEAP` /
/// `FOLLOW_RSS` (heap peak, followed texts included, per followed byte: see
/// there); the densest set may exceed the
/// model budget (the group is then skipped) and stays within the
/// 500 MB / 700 MB targets of every other row.
#[test]
#[ignore = "release"]
fn pass_peak_memory_follow_heavy() {
    let _lock = serial();
    for body in [Body::Realistic, Body::Dense] {
        let (heap, rss, followed, exceeded, line) = follow_in_child(body.name());
        println!(
            "PASS followheavy {:<9} followed {:>5.1} MB  heap {:>6.1} MB ({:.1}x)  VmHWM {:>6.1} MB  {line}",
            body.name(),
            mb(followed),
            mb(heap),
            heap as f64 / followed as f64,
            mb(rss),
        );
        assert!(
            followed >= FOLLOWED_FILES * (FOLLOWED_FILE_BYTES - 1000),
            "{line}"
        );
        if body == Body::Realistic {
            assert_eq!(exceeded, "None", "{line}");
            assert!(heap <= FOLLOW_HEAP && rss <= FOLLOW_RSS, "{line}");
        } else {
            assert!(heap <= TARGET_BYTES && rss <= TARGET_RSS, "{line}");
        }
    }
}
