# Shared crane arguments: source, name/version, and the dependency
# artifacts of the whole workspace with all features (one derivation shared
# by the package, every plugin override and every check).
{ lib, craneLib }:
let
  root = ../.;
  version = (lib.importTOML ../Cargo.toml).workspace.package.version;
  src = lib.fileset.toSource {
    inherit root;
    fileset = lib.fileset.unions [
      ../Cargo.toml
      ../Cargo.lock
      ../crates
      ../nix # crates/pin-toolkit/tests/key_names.rs scans nix/*.nix (D118)
      ../pin-ci-images.sh # oracle.rs `oracle_repo_root_has_script` (not env-gated)
      ../README.md # readme_keys.rs (K.T22, D118)
      ../.gitlab-ci.yml # variables_sources.rs `s13_this_repo_ci_file` (include_str!, V1d2b.T30)
      ../docs/superpowers/specs/2026-11-09-pin-toolkit-design.md # readme_keys.rs JOB_SECRETS lists (K final N2)
    ];
  };
  args = {
    inherit src version;
    pname = "pin-toolkit";
    strictDeps = true;
    cargoExtraArgs = "--locked --workspace --all-features";
  };
in
{
  inherit src version args;
  cargoArtifacts = craneLib.buildDepsOnly args;
}
