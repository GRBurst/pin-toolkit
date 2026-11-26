//! The variable core of the pipeline model: the lexer, `Computed`, bindings,
//! scopes and `compose` (V §6.3-§6.6; D294, D316).
// D314: unused until `evaluate` calls it (T25 removes this line).
#![cfg_attr(not(test), allow(dead_code))]
