//! Step 8 of the pass (V §5.4; D400): group splices merged with the
//! per-file findings (one edit per scalar, touching splices conflict,
//! refused edit sites and non-run files never written, definitions read by
//! unpinned uses not pinned per file), then the write guards of
//! `plan_file` over the merged set, before the post-check. Lane M.
