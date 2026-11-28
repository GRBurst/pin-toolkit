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

/// The units one project evaluation may spend (T43, measured in release):
/// every hostile shape stops within 1 s and 450 MB, a project of 2000 jobs ×
/// 200 globals × 50 includes needs under half (about 1.1 M).
pub(crate) const MAX_UNITS: usize = 2_500_000;

/// The units of one parsed node: the file's tree and the value built from it
/// keep about 700 bytes per node for the whole evaluation.
const NODE_UNITS: usize = 4;

/// The listing entries a glob tests in the time of one unit (M-1, T45).
pub(crate) const ENTRIES_PER_UNIT: usize = 8;

/// The text bytes one unit stands for, beyond its entry.
const BYTES_PER_UNIT: usize = 64;

// The charge points (V1d2a.T23b, D387): every unit the model spends comes from
// one of these four, so the weights live in this file and nowhere else.

/// The units of one parsed node.
pub(crate) fn node_units() -> usize {
    NODE_UNITS
}

/// The units of a map key or a name that an entry copies (`bytes` long): one,
/// plus one per [`BYTES_PER_UNIT`], so a long key cannot multiply the memory
/// one unit stands for.
pub(crate) fn key_units(bytes: usize) -> usize {
    1 + bytes / BYTES_PER_UNIT
}

/// The units of a text a record copies (a composed value, a reason, a
/// context): the same weight as a key, with its own name.
pub(crate) fn copy_units(bytes: usize) -> usize {
    1 + bytes / BYTES_PER_UNIT
}

/// The units of one recorded occurrence, beyond the text it copies: none while
/// the occurrence scan is bounded by its steps (`MAX_OCC_STEPS`) alone.
pub(crate) fn occ_units() -> usize {
    0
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
