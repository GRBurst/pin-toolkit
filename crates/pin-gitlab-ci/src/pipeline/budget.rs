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

/// The units one project evaluation may spend: the default of
/// `limits.project-units`, chosen so that two models alive together (the
/// post-check) peak at 500 MB on every hostile shape (D387).
pub(crate) const MAX_UNITS: usize = pin_core::keys::DEFAULT_PROJECT_UNITS;

// The weights (V1d2a.T24, D387; table in `tests/budget_memory.rs`): a unit
// stands for at most 55 heap bytes on every hostile shape at its cap. What
// sets each weight (release, counting allocator):
// - a parsed node keeps about 600 bytes (a flow sequence of 2-byte items),
//   (20 units: 30 B/unit): `NODE_UNITS`;
// - a map entry keeps about 300 bytes (key, value and index) and a merge
//   charges it five times: `KEY_UNITS` 2 → 10 units, 30 B/unit;
// - a 4 KB key keeps about 3.3 KB: one unit per `KEY_BYTES_PER_UNIT` bytes,
//   20 B/unit;
// - the 2 MB extends-heavy config (12 000 jobs) needs 12.4 M units, 64 % of
//   the default (`extends_heavy_2mb_fits_with_headroom` allows 80 %).

/// The units of one parsed node.
const NODE_UNITS: usize = 20;

/// The units one byte of a file reserves ([`file_units`]).
const RESERVE_UNITS_PER_BYTE: usize = 9;

/// The units of a map entry's key, plus one per [`KEY_BYTES_PER_UNIT`] bytes.
const KEY_UNITS: usize = 2;
const KEY_BYTES_PER_UNIT: usize = 24;

/// The text bytes one unit of a copied text stands for, beyond its entry.
const COPY_BYTES_PER_UNIT: usize = 64;

/// The units of one occurrence beyond its copies (`occ_units`).
const OCC_UNITS: usize = 14;
/// The `what` bytes one unit of each of its two copies stands for.
const OCC_WHAT_BYTES_PER_UNIT: usize = 16;

/// The listing entries a glob tests in the time of one unit (M-1, T45).
pub(crate) const ENTRIES_PER_UNIT: usize = 8;

// The charge points (V1d2a.T23b, D387): every unit the model spends comes from
// one of these four, so the weights live in this file and nowhere else.

/// The units of one parsed node.
pub(crate) fn node_units() -> usize {
    NODE_UNITS
}

/// The units a file of `bytes` must have room for before it is parsed (M2,
/// T43; T30 M1). The worst density is a node per two bytes, 10 units a byte;
/// the reserve takes 9, so that GitLab's 2 MiB fits the default (18.9 M of
/// 19.5 M) and a flow sequence of 2-byte items (the densest text) is refused
/// only between 1.95 and 2.17 MB, where it keeps ≤ 450 MB of heap.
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

/// The units of one recorded occurrence whose `what` is `bytes` long (T26
/// M1): about 365 bytes across two models plus about 2.6 per byte of `what`
/// (the occurrence and its key each keep it; the harness's `occdense` and
/// `occlong`), so it costs no more per unit than the worst shape (fanout,
/// 23.5 B/unit for two models; by this estimate about 25 at worst, at 15
/// bytes; measured 21–24): occurrences mixed into any shape stay within the
/// target.
pub(crate) fn occ_units(bytes: usize) -> usize {
    OCC_UNITS + 2 * (1 + bytes / OCC_WHAT_BYTES_PER_UNIT)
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
