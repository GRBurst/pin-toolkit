//! The work budget of one project evaluation (T43 M2, D366 amended): the map
//! entries built or copied, the scope bindings and the uses all spend units by
//! the text they copy ([`key_units`], [`copy_units`]), at most [`MAX_UNITS`]. Past
//! it the loops stop and `evaluate` fails safe:
//! every use is skipped with [`OVER`] and every definition is blocked.
//!
//! The meter is per thread and lives as long as its [`Meter`]: map entries are
//! built deep inside value merges, and a parameter through every merge and
//! walk would change every signature for one counter. Outside an evaluation
//! nothing is metered.

use std::cell::Cell;
use std::collections::{HashMap, HashSet};

use pin_core::yaml::{Doc, Tree};

/// The units one project evaluation may spend: the default of
/// `limits.project-units` (D387). It bounds the work, and the heap only by the
/// weights below: two models alive together (the post-check) peak at 500 MB on
/// the shapes of the table in `tests/budget_memory.rs`, but shapes found later
/// keep more: about 40 bytes per unit of the default (800 MB for one model,
/// `!reference []` by the thousand in followed files; 1.3 GB for a whole run)
/// and up to 58 bytes per unit spent below the cap (576 MB for 10.0 M units).
pub(crate) const MAX_UNITS: usize = pin_core::keys::DEFAULT_PROJECT_UNITS;

// The weights (V1d2a.T24, D387; table in `tests/budget_memory.rs`). The aim is
// at most 55 heap bytes per unit; it is measured per shape, not proven for all.
// It can only hold if whatever is kept per entry, alias or use is shared or
// paid for by its length (D703-D709). What each weight stands for (release,
// counting allocator, two models at the default cap; V1e-1d made the model
// lighter and kept the weights of nodes and keys, D633):
// - a parsed node keeps about 250 bytes (a flow sequence of 2-byte items),
//   (20 units: 12 B/unit): `NODE_UNITS`;
// - a merge charges a map entry five times (`KEY_UNITS` 2 → 10 units); a unit
//   of the merge shapes (`flat`, `extends`) stands for about 13 B;
// - a 4 KB key is kept once, whatever copies it (D631), and each copy still
//   spends one unit per `KEY_BYTES_PER_UNIT` bytes: `longkeys` peaks at 4 MB;
// - a use without a value keeps about 1 930 bytes in the whole pass (up to
//   1 520 of them in its two models); 500 MB at the default cap needs 76 units
//   for it (`unreaddoc`): `USE_UNITS` (D638), and its texts and definitions
//   are paid beside it (D707);
// - a part of its value keeps about 200 bytes more in two models: `PART_UNITS`
//   and its text (D707), and past the first `FREE_PARTS`, which image names as
//   people write them do not exceed, `MANY_PARTS_UNITS` more (D638);
//   Two models of such names peak at 478 MB (`fourrefs`, eight parts);
// - the 2 MB extends-heavy config (12 000 jobs) needs 13.7 M units, 70 % of
//   the default (`extends_heavy_2mb_fits_with_headroom` allows 80 %).

/// The units of one parsed node.
const NODE_UNITS: usize = 20;

/// The units one byte of a file reserves ([`file_units`]).
const RESERVE_UNITS_PER_BYTE: usize = 9;

/// The units of a map entry's key, plus one per [`KEY_BYTES_PER_UNIT`] bytes.
const KEY_UNITS: usize = 2;
const KEY_BYTES_PER_UNIT: usize = 24;

/// The text bytes one unit of a copied text stands for, beyond its entry:
/// as for a key (at 64 bytes, long texts alone kept 1.4 GB at the default; D706).
const COPY_BYTES_PER_UNIT: usize = 24;

/// The units of one use beyond what it copies, and of one part of its value
/// beyond its text ([`use_units`], [`part_units`]).
const USE_UNITS: usize = 80;
const PART_UNITS: usize = 2;

/// The parts of a use's value that pay no more than that, and the units each
/// further one pays on top ([`many_parts_units`]).
const FREE_PARTS: usize = 8;
const MANY_PARTS_UNITS: usize = 10;

/// The units of one occurrence beyond its copies (`occ_units`).
const OCC_UNITS: usize = 14;
/// The `what` bytes one unit of each of its two copies stands for.
const OCC_WHAT_BYTES_PER_UNIT: usize = 16;

/// The listing entries a glob tests in the time of one unit (M-1, T45).
pub(crate) const ENTRIES_PER_UNIT: usize = 8;

// The charge points (V1d2a.T23b, D387): every unit the model spends comes from
// one of these, so the weights live in this file and nowhere else.

/// The units of one parsed node.
pub(crate) fn node_units() -> usize {
    NODE_UNITS
}

/// The units of the node `t` without what is below it: a tag has its arguments
/// too, which the value and the file's facts each keep (D629, D710).
pub(crate) fn own_units(t: &Tree) -> usize {
    let args = match t {
        Tree::Tagged { args, .. } => args.as_slice(),
        _ => &[],
    };
    let args = args.iter().map(|w| 2 * key_units(w.value.len()));
    node_units() + args.sum::<usize>()
}

/// The units a file of `bytes` must have room for before it is parsed (M2,
/// T43; T30 M1). The worst density is a node per two bytes, 10 units a byte;
/// the reserve takes 9, so that GitLab's 2 MiB fits the default (18.9 M of
/// 19.5 M) and a flow sequence of 2-byte items (the densest text) is refused
/// only between 1.95 and 2.17 MB, where one model peaks near 515 MB of heap
/// (`hostile_2mb_file_stays_bounded`).
pub(crate) fn file_units(bytes: usize) -> usize {
    RESERVE_UNITS_PER_BYTE.saturating_mul(bytes)
}

/// The units of a map key or a name that an entry copies (`bytes` long): a
/// long key cannot multiply the memory one unit stands for.
pub(crate) fn key_units(bytes: usize) -> usize {
    KEY_UNITS + bytes / KEY_BYTES_PER_UNIT
}

/// The units of a text a record copies (a composed value, a reason, a
/// context).
pub(crate) fn copy_units(bytes: usize) -> usize {
    1 + bytes / COPY_BYTES_PER_UNIT
}

/// The units of one use whose context, reason and written text are `texts`
/// bytes long and that keeps `defs` definitions apart from its parts (D707):
/// each pipeline adds one per image and include entry of its files, also of a
/// document charged once (D638).
pub(crate) fn use_units(texts: usize, defs: usize) -> usize {
    USE_UNITS + copy_units(texts) + defs
}

/// The units of one part of a use's value, a copy of `bytes` of text (D707).
pub(crate) fn part_units(bytes: usize) -> usize {
    PART_UNITS + copy_units(bytes)
}

/// The units of one recorded occurrence whose `what` is `bytes` long (T26
/// M1): about 365 bytes across two models plus about 2.6 per byte of `what`
/// (the occurrence and its key each keep it; the harness's `occdense` and
/// `occlong`). They are the most expensive units (19–23 B/unit for two
/// models at the default cap; `fanout` 16), by this estimate about 25 at
/// worst, at 15 bytes: occurrences mixed into any shape stay within the
/// target.
pub(crate) fn occ_units(bytes: usize) -> usize {
    OCC_UNITS + 2 * (1 + bytes / OCC_WHAT_BYTES_PER_UNIT)
}

/// What a value of `parts` parts pays beyond their [`part_units`] (D638):
/// nothing up to `FREE_PARTS`, as many as image names as people write them
/// have (`$REG/app:$TAG`: five).
pub(crate) fn many_parts_units(parts: usize) -> usize {
    MANY_PARTS_UNITS * parts.saturating_sub(FREE_PARTS)
}

/// The most bytes of a followed file (VD54).
pub(crate) const FOLLOWED_BYTES: usize = 1 << 20;

/// The most nodes of a followed file after alias and merge-key expansion
/// (VD54, D460).
pub(crate) const FOLLOWED_NODES: usize = 100_000;

/// The nodes of `docs` with every alias expanded (a merge key is an entry
/// whose value is an alias), saturating past `cap`. Each tree node is visited
/// once (an anchor's count is memoised), so an alias bomb costs its text, not
/// its expansion.
pub(crate) fn expanded_nodes(docs: &[Doc], cap: usize) -> usize {
    let mut total = 0usize;
    for root in docs.iter().filter_map(|d| d.root.as_ref()) {
        let mut anchors = HashMap::new();
        anchored(root, &mut anchors);
        let mut walk = Expand {
            anchors,
            memo: HashMap::new(),
            busy: HashSet::new(),
            cap,
        };
        total = total.saturating_add(walk.count(root));
        if total > cap {
            break;
        }
    }
    total
}

struct Expand<'a> {
    anchors: HashMap<usize, &'a Tree>,
    memo: HashMap<usize, usize>,
    /// The anchors being counted: an alias to one is a cycle, counted once.
    busy: HashSet<usize>,
    cap: usize,
}

impl<'a> Expand<'a> {
    /// Recursive, bounded (D545): a tree nests at most
    /// [`pin_core::yaml::MAX_DEPTH`] levels, and an alias adds one frame at
    /// most, as its anchor's node (written before it) is memoised in
    /// pre-order unless it is an ancestor (`busy`) or the cap stopped the
    /// count.
    fn count(&mut self, t: &'a Tree) -> usize {
        #[cfg(test)]
        super::value::steps::tick();
        let anchor = t.anchor();
        if let Some(a) = anchor {
            self.busy.insert(a);
        }
        let mut n = 1usize;
        let children: Vec<(usize, &'a Tree)> = match t {
            Tree::Scalar(_) => Vec::new(),
            Tree::Tagged { args, .. } => {
                n += args.len();
                Vec::new()
            }
            Tree::Alias { anchor, .. } => return self.alias(*anchor),
            Tree::Map { entries, .. } => entries.iter().map(|e| (1, &e.value)).collect(),
            Tree::Seq { items, .. } => items.iter().map(|i| (0, i)).collect(),
        };
        for (own, child) in children {
            n = n.saturating_add(own).saturating_add(self.count(child));
            if n > self.cap {
                break;
            }
        }
        if let Some(a) = anchor {
            self.busy.remove(&a);
            self.memo.insert(a, n);
        }
        n
    }

    fn alias(&mut self, anchor: usize) -> usize {
        if let Some(n) = self.memo.get(&anchor) {
            return *n;
        }
        match self.anchors.get(&anchor) {
            Some(t) if !self.busy.contains(&anchor) => self.count(t),
            _ => 1,
        }
    }
}

/// Every anchored node of `t`, by anchor id. Recursive, at most
/// [`pin_core::yaml::MAX_DEPTH`] deep (D545).
fn anchored<'a>(t: &'a Tree, out: &mut HashMap<usize, &'a Tree>) {
    if let Some(a) = t.anchor() {
        out.insert(a, t);
    }
    match t {
        Tree::Map { entries, .. } => entries.iter().for_each(|e| anchored(&e.value, out)),
        Tree::Seq { items, .. } => items.iter().for_each(|i| anchored(i, out)),
        Tree::Scalar(_) | Tree::Alias { .. } | Tree::Tagged { .. } => {}
    }
}

/// The reason of every use once the budget is exceeded.
pub(crate) const OVER: &str = "the project model exceeds its limit";

// (spent, cap) of the running evaluation.
thread_local!(static METER: Cell<Option<(usize, usize)>> = const { Cell::new(None) });

/// Meters this thread until dropped; the previous meter comes back then.
pub(crate) struct Meter {
    prev: Option<(usize, usize)>,
}

impl Meter {
    pub(crate) fn start(cap: usize) -> Meter {
        let prev = METER.with(|m| m.replace(Some((0, cap))));
        Meter { prev }
    }
}

impl Drop for Meter {
    fn drop(&mut self) {
        #[cfg(test)]
        LAST.with(|l| l.set(METER.with(|m| m.get()).map_or(0, |(s, _)| s)));
        METER.with(|m| m.set(self.prev));
    }
}

/// Spends `n` units; `false` once the budget is exceeded.
pub(crate) fn spend(n: usize) -> bool {
    METER.with(|m| match m.get() {
        None => true,
        Some((spent, cap)) => {
            let spent = spent.saturating_add(n);
            m.set(Some((spent, cap)));
            spent <= cap
        }
    })
}

/// The units the running evaluation may spend (0 outside one).
pub(crate) fn cap() -> usize {
    METER.with(|m| m.get().map_or(0, |(_, cap)| cap))
}

/// Room for `n` more units, not spent; without it the budget counts as
/// exceeded from then on.
pub(crate) fn reserve(n: usize) -> bool {
    METER.with(|m| match m.get() {
        Some((spent, cap)) if spent.saturating_add(n) > cap => {
            m.set(Some((usize::MAX, cap)));
            false
        }
        _ => true,
    })
}

// The units the last meter spent (tests read it).
#[cfg(test)]
thread_local!(static LAST: Cell<usize> = const { Cell::new(0) });

#[cfg(test)]
pub(crate) fn spent() -> usize {
    LAST.with(Cell::get)
}

/// The budget is exceeded: the caller stops its work.
pub(crate) fn over() -> bool {
    !spend(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expanded_nodes_is_linear_in_the_text() {
        // An alias DAG of 40 levels has 2^40 paths: counted in a step per
        // tree node, saturating past the cap (§K R4 step budget).
        let text = super::super::value::alias_dag(40, "leaf: 1");
        let docs = pin_core::yaml::tree(&text).expect("valid YAML");
        super::super::value::steps::budget(1_000);
        assert!(expanded_nodes(&docs, FOLLOWED_NODES) > FOLLOWED_NODES);
        // A small DAG is counted exactly enough: far under the cap.
        let docs = pin_core::yaml::tree(&super::super::value::alias_dag(3, "leaf: 1"))
            .expect("valid YAML");
        assert!(expanded_nodes(&docs, FOLLOWED_NODES) < 100);
        super::super::value::steps::budget(usize::MAX);
    }

    #[test]
    fn expanded_nodes_survives_a_cycle() {
        // An alias to an enclosing anchor counts once, never recurses.
        if let Ok(docs) = pin_core::yaml::tree("a: &x [*x, 1]\nb: *x\n") {
            assert!(expanded_nodes(&docs, FOLLOWED_NODES) < 20);
        }
    }

    #[test]
    fn meter_counts_until_dropped() {
        assert!(spend(usize::MAX), "unmetered");
        {
            let _m = Meter::start(3);
            assert!(spend(2) && spend(1) && !over());
            assert!(!spend(1) && over());
        }
        assert!(!over(), "the meter ends with its guard");
    }
}
