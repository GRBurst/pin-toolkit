# Flake checks (spec §8.1): the cargo gate's legs (scripts/gate.sh) as
# sandboxed derivations sharing one dependency build, plus the plugin
# builds, the static binary, the container and the Home Manager module.
{ pkgs, crane, home-manager, self }:
let
  inherit (pkgs) lib;
  system = pkgs.stdenv.hostPlatform.system;
  craneLib = crane.mkLib pkgs;
  common = import ./common.nix { inherit lib craneLib; };
  ca = common.args // { inherit (common) cargoArtifacts; };
  pkg = self.packages.${system}.pin-toolkit;
  testEnv = {
    INSTA_UPDATE = "no"; # a snapshot mismatch fails; nothing is written
    CI = "true";
  };
  # gate.sh runs `cargo test` in the dev profile; the flake checks build in the
  # release profile. Keep debug assertions and overflow checks on for the
  # workspace crates (dependencies stay shared release artifacts), so the
  # debug_assert!s in pin-core run in CI too (review A-M1).
  workspaceCrates = map (d: (lib.importTOML ../crates/${d}/Cargo.toml).package.name)
    (lib.attrNames (lib.filterAttrs (_: t: t == "directory") (builtins.readDir ../crates)));
  devAssertions = lib.concatMapStrings
    (c: " --config profile.release.package.${c}.debug-assertions=true --config profile.release.package.${c}.overflow-checks=true")
    workspaceCrates;
  allPlugins = import ./plugins.nix lib;
  plugins =
    {
      plugins-none = pkg.override { plugins = [ ]; };
      # the all-plugins package (Cachix path) gets its own layout check: with more
      # than one plugin no per-plugin build coincides with it
      plugins-all = pkg;
    }
    // lib.genAttrs' allPlugins (p: lib.nameValuePair "plugins-${p}" (pkg.override { plugins = [ p ]; }));
  hmConfig = extra: (home-manager.lib.homeManagerConfiguration {
    inherit pkgs;
    modules = [
      self.homeManagerModules.default
      {
        home = { username = "u"; homeDirectory = if pkgs.stdenv.hostPlatform.isDarwin then "/Users/u" else "/home/u"; stateVersion = "25.05"; };
        programs.pin-toolkit.enable = true;
      }
      extra
    ];
  }).config;
  full = hmConfig { programs.pin-toolkit.settings = { concurrency = 4; trusted-registries = [ "registry.example.com/team" ]; trust-gitlab-registry = true; own-path-api = true; hosts."gitlab.example.com" = { kind = "gitlab"; token-env = "GITLAB_EXAMPLE_TOKEN"; }; hosts."gitlab.other.example" = { kind = "gitlab"; registry = "registry.example.com:5050"; remote-reads = true; remote-read-paths = [ "acme/" ".config/x" ]; }; "repo-remote-reads" = { mode = "ask-once"; allow = [ { root = "/home/u/projects/a"; origin = null; reads = [ "own-path-api" ]; hosts = [ "gitlab.example.com" ]; } ]; deny = [ { root = "/home/u/projects/b"; } ]; }; }; };
  trimmed = hmConfig { programs.pin-toolkit.plugins.gitlab-ci.enable = false; };
  noPlugins = hmConfig { programs.pin-toolkit.plugins = { gitlab-ci.enable = false; helm.enable = false; }; };
  # The bare module on stub options (HM's own evaluation only throws failed
  # assertions; this can read their messages and the generated file's recipe).
  stubEval = pkgs': extra:
    let
      stub = { options = {
        assertions = lib.mkOption { type = lib.types.listOf lib.types.raw; default = [ ]; };
        home.packages = lib.mkOption { type = lib.types.listOf lib.types.package; default = [ ]; };
        xdg.configFile = lib.mkOption { type = lib.types.attrsOf lib.types.raw; default = { }; };
      }; };
    in
    lib.evalModules {
      modules = [ stub self.homeManagerModules.default { _module.args.pkgs = pkgs'; programs.pin-toolkit.enable = true; } extra ];
    };
  stubConfig = pkgs': extra: (stubEval pkgs' extra).config;
  failedAssertions = extra:
    map (a: a.message) (lib.filter (a: !a.assertion) (stubConfig pkgs extra).assertions);
  # Evaluation of `settings` fails (a type or unknown-option error). builtins.tryEval
  # cannot read the message, so every negative has a positive control that differs
  # from it in the one offending value.
  settingsFail = extra: !(builtins.tryEval (builtins.toJSON (stubConfig pkgs extra).programs.pin-toolkit.settings)).success;
  host = h: { programs.pin-toolkit.settings.hosts."gitlab.example.com" = h; };
  # a build platform that cannot run the host's binaries (cross-built generation)
  noExec = pkgs // { stdenv = pkgs.stdenv // { buildPlatform = pkgs.stdenv.buildPlatform // { canExecute = _: false; }; }; };
  validated = pkgs': lib.hasInfix "config check" (stubConfig pkgs' { }).xdg.configFile."pin-toolkit/config.toml".source.buildCommand;
  # The module's options against the committed global schema (K.T21b): the
  # names, the integer bounds, the host kinds and the `*-env` secret rule. Every
  # mismatch is listed; the hm-module check asserts there is none.
  schema = lib.importJSON ../crates/pin-toolkit/schemas/global.schema.json;
  settingsOptions = lib.removeAttrs ((stubEval pkgs { }).options.programs.pin-toolkit.settings.type.getSubOptions [ ]) [ "_module" ];
  deref = p: if p ? "$ref" then schema."$defs".${lib.removePrefix "#/$defs/" p."$ref"} else p;
  # leaf properties as { path, def }; `hosts` (additionalProperties) is a leaf
  schemaLeaves = prefix: props: lib.concatLists (lib.mapAttrsToList
    (n: p:
      let d = deref p; in
      if d ? properties then schemaLeaves (prefix ++ [ n ]) d.properties
      else [ { path = prefix ++ [ n ]; def = d; } ])
    props);
  leaves = lib.filter (l: l.path != [ "version" ]) (schemaLeaves [ ] schema.properties);
  dotted = lib.concatStringsSep ".";
  hmNames = map (o: dotted o.loc) (lib.collect lib.isOption settingsOptions);
  hostVariants = (deref schema.properties.hosts.additionalProperties).oneOf;
  hostOptions = lib.removeAttrs (settingsOptions.hosts.type.getSubOptions [ ]) [ "_module" ];
  hostWith = h: { programs.pin-toolkit.settings.hosts."h.example" = h; };
  nameOf = n: lib.concatStrings (lib.genList (_: "a") (n - 1)) + "A";
  # K final review N3: `gitlab-host` against the schema's `pattern` (anchors
  # stripped: builtins.match matches the whole string) and secret prefixes.
  gitlabHostDef = schema.properties.gitlab-host;
  gitlabHostRe = lib.removePrefix "^" (lib.removeSuffix "$" gitlabHostDef.pattern);
  gitlabHostFails = v: settingsFail { programs.pin-toolkit.settings.gitlab-host = v; };
  hostSamples = [
    "gitlab.com" "GitLab.Example.com:8443" "localhost" "1.2.3.4" "a" "a-b.c"
    "h:1" "h:9999" "h:10000" "h:59999" "h:60000" "h:64999" "h:65000" "h:65499"
    "h:65500" "h:65529" "h:65530" "h:65535" "h:065535" "h:0080"
    "h:0" "h:000" "h:65536" "h:70000" "h:99999" "h:" "h:+80" "h:1:2"
    "https://gitlab.com" "gitlab.com/" "-a.com" "a-.com" "a..b" "a." ".a" ""
    "a b" "a_b.com" "ä.com" "user@gitlab.com"
  ];
  # D266 (plan review N2): the module's `reads` and `hosts` against the schema
  # by evaluation, not by reading the enum functor payload: every schema switch
  # evaluates in an allow entry, a non-switch and empty lists do not (D271).
  entryWith = e: { programs.pin-toolkit.settings."repo-remote-reads".allow = [ ({ root = "/home/u/app"; } // e) ]; };
  switchNames = (deref (deref schema.properties."repo-remote-reads").properties.allow).items.properties.reads.items.enum;
  switchMismatches =
    lib.concatMap (s: lib.optional (settingsFail (entryWith { reads = [ s ]; })) "reads: the module rejects the schema switch ${s}") switchNames
    ++ lib.optional (!settingsFail (entryWith { reads = [ "not-a-switch" ]; })) "reads: the module accepts a non-switch"
    ++ lib.optional (settingsFail (entryWith { reads = [ "own-path-api" ]; })) "control: reads = [ own-path-api ] must evaluate"
    ++ lib.optional (settingsFail (entryWith { reads = [ "own-path-api" ]; hosts = [ "gitlab.example.com" ]; })) "control: hosts = [ gitlab.example.com ] must evaluate"
    ++ lib.optional (settingsFail (entryWith { })) "control: an entry with only root must evaluate"
    ++ lib.optional (!settingsFail (entryWith { reads = [ ]; })) "reads: the module accepts an empty list"
    ++ lib.optional (!settingsFail (entryWith { hosts = [ ]; })) "hosts: the module accepts an empty list";
  hmMismatches =
    switchMismatches
    ++ lib.optional (lib.sort lib.lessThan (map (l: dotted l.path) leaves) != lib.sort lib.lessThan hmNames)
      "option names differ: schema ${toString (map (l: dotted l.path) leaves)}, module ${toString hmNames}"
    ++ lib.optional
      (lib.sort lib.lessThan (lib.unique (lib.concatMap (v: lib.attrNames v.properties) hostVariants)) != lib.sort lib.lessThan (lib.attrNames hostOptions))
      "host option names differ from the schema's host variants"
    ++ lib.concatMap
      (l:
        let t = (lib.getAttrFromPath l.path settingsOptions).type; in
        lib.optional (l.def ? minimum && l.def ? maximum && !(
          t.check l.def.minimum && t.check l.def.maximum
          && !t.check (l.def.minimum - 1) && !t.check (l.def.maximum + 1)))
          "${dotted l.path}: bounds differ from ${toString l.def.minimum}..${toString l.def.maximum}")
      (lib.filter (l: lib.hasAttrByPath l.path settingsOptions) leaves) # a missing option is reported by the names row
    ++ lib.concatMap
      (v:
        lib.concatMap
          (n:
            let d = v.properties.${n}; in
            lib.optionals (d ? x-pin-secret-prefixes)
              (lib.concatMap
                (p: lib.optional (!settingsFail (hostWith { kind = v.properties.kind.const; ${n} = p + "ABC"; }))
                  "${n}: accepts the secret prefix ${p}")
                d.x-pin-secret-prefixes
              ++ lib.optionals (d ? maxLength) (
                lib.optional (settingsFail (hostWith { kind = v.properties.kind.const; ${n} = nameOf d.maxLength; }))
                  "${n}: rejects a name of ${toString d.maxLength} characters"
                ++ lib.optional (!settingsFail (hostWith { kind = v.properties.kind.const; ${n} = nameOf (d.maxLength + 1); }))
                  "${n}: accepts a name of ${toString (d.maxLength + 1)} characters")))
          (lib.attrNames v.properties))
      hostVariants
    ++ lib.concatMap
      (v: lib.optional ((builtins.match gitlabHostRe v != null) == gitlabHostFails v)
        "gitlab-host: module and schema pattern disagree on ${builtins.toJSON v}")
      hostSamples
    ++ lib.concatMap
      (p: lib.optional (!gitlabHostFails (p + "abc") || !gitlabHostFails (lib.toUpper p + "abc"))
        "gitlab-host: accepts the secret prefix ${p}")
      gitlabHostDef.x-pin-secret-prefixes
    ++ lib.concatMap
      (k: lib.optional (settingsFail (hostWith { kind = k; })) "host kind ${k} rejected")
      (lib.head hostVariants).properties.kind.enum
    ++ lib.concatMap
      (v: lib.optionals (v.properties ? ca-file) [
        (lib.optionalString (settingsFail (hostWith { kind = v.properties.kind.const; ca-file = "/abs/ca.pem"; })) "ca-file: rejects an absolute path")
        (lib.optionalString (!settingsFail (hostWith { kind = v.properties.kind.const; ca-file = "rel/ca.pem"; })) "ca-file: accepts a relative path")
      ])
      hostVariants;
  # M-R (T33; PT-C32 M-R part, PT-C33; D266, D271; plan review L7): the typed
  # `repo-remote-reads` options. (c) two modules, one allow entry each; (d) and
  # (e) build; (g) the tricky fixture's roots, written as Nix literals here.
  validRead = { mode = "ask-once"; allow = [ { root = "/home/u/projects/a"; origin = null; reads = [ "own-path-api" ]; hosts = [ "gitlab.example.com" ]; } ]; };
  oneEntry = root: { programs.pin-toolkit.settings."repo-remote-reads" = { mode = "ask"; allow = [ { inherit root; } ]; }; };
  twoModules = (stubConfig pkgs { imports = [ (oneEntry "/home/u/a") (oneEntry "/home/u/b") ]; }).programs.pin-toolkit.settings."repo-remote-reads";
  stateExport = hmConfig {
    imports = [ ../crates/pin-toolkit/tests/data/state-export.nix ];
    programs.pin-toolkit.settings."repo-remote-reads".allow = [ { root = "/home/u/hand"; } ];
  };
  noSuchDir = hmConfig { programs.pin-toolkit.settings."repo-remote-reads".allow = [ { root = "/home/u/no-such-dir"; } ]; };
  # F2 (D536): the build's `config check --global` runs with HOME=/homeless-shelter.
  groups = hmConfig { programs.pin-toolkit.settings = { trusted-groups = [ "~/projects" "/home/u/work" ]; group-config-in-ci = false; }; };
  trickyAllow = (hmConfig { imports = [ ../crates/pin-toolkit/tests/data/state-export-tricky.nix ]; }).programs.pin-toolkit.settings."repo-remote-reads".allow;
  trickyRoots = [
    "/home/u/$\${y}"
    "/home/u/\${x}"
    "/home/u/'"
    "/home/u/b\\s"
    "/home/u/p\"q"
    "/home/u/ü/ä"
  ];
  layout = pkgs.callPackage ./layout.nix { };
in
lib.mapAttrs' (n: v: lib.nameValuePair n (layout v)) plugins
// {
  # the overlay builds the same store path (pkgs = the flake's nixpkgs);
  # an unknown plugin is an evaluation error
  pin-toolkit =
    assert lib.assertMsg ((pkgs.extend self.overlays.default).pin-toolkit.drvPath == pkg.drvPath) "overlays.default: different derivation";
    assert lib.assertMsg (!(builtins.tryEval (pkg.override { plugins = [ "no-such-plugin" ]; }).drvPath).success) "unknown plugin accepted";
    assert lib.assertMsg ((pkg.override { plugins = [ "gitlab-ci" "helm" "gitlab-ci" ]; }).drvPath == pkg.drvPath) "duplicate plugins: must be the same derivation";
    assert lib.assertMsg ((pkg.override { plugins = [ "helm" "gitlab-ci" ]; }).drvPath == pkg.drvPath) "plugin order: same derivation";
    pkg;
  hm-module =
    # derivation == compares outPath: the all-plugins finalPackage is the Cachix-cached store path
    assert lib.assertMsg (full.programs.pin-toolkit.finalPackage.outPath == pkg.outPath) "all plugins enabled: finalPackage must be the flake default";
    assert lib.assertMsg ((hmConfig { imports = [ self.homeModules.default ]; }).programs.pin-toolkit.finalPackage.outPath == pkg.outPath) "both module aliases imported: must deduplicate (key)";
    assert lib.assertMsg ((hmConfig { programs.pin-toolkit.enable = lib.mkForce false; }).programs.pin-toolkit.finalPackage.outPath == pkg.outPath) "disabled: finalPackage still readable";
    assert lib.assertMsg (trimmed.programs.pin-toolkit.finalPackage.passthru.plugins == [ "helm" ]) "gitlab-ci disabled: trimmed build";
    assert lib.assertMsg (noPlugins.programs.pin-toolkit.finalPackage.passthru.plugins == [ ]) "every plugin disabled: no-plugin build";
    assert lib.assertMsg (failedAssertions { } == [ ]) "default module config: no failed assertion";
    assert lib.assertMsg (lib.any (lib.hasInfix "enabled but not in programs.pin-toolkit.package") (failedAssertions { programs.pin-toolkit.package = pkg.override { plugins = [ ]; }; })) "enabled plugin not in package: assertion message";
    assert lib.assertMsg (!settingsFail (host { kind = "gitlab"; token-env = "GITLAB_EXAMPLE_TOKEN"; })) "control: a host with a variable name evaluates";
    assert lib.assertMsg (settingsFail (host { kind = "gitlab"; token = "glpat-SECRET"; })) "hosts.*.token (a secret value) must fail evaluation";
    assert lib.assertMsg (settingsFail (host { kind = "gitlab"; token-env = "glpat-SECRET123"; })) "hosts.*.token-env that is not a variable name must fail evaluation";
    assert lib.assertMsg (settingsFail (host { kind = "ftp"; })) "unknown host kind must fail evaluation";
    assert lib.assertMsg (validated pkgs && !validated noExec) "config validated by the binary only when the build platform can run it";
    assert lib.assertMsg (lib.any (lib.hasInfix "has no `.override`") (failedAssertions { programs.pin-toolkit.package = pkgs.runCommand "w" { passthru.plugins = pkg.passthru.plugins; } "mkdir $out"; programs.pin-toolkit.plugins.gitlab-ci.enable = false; })) "package without .override and a disabled plugin: assertion message";
    assert lib.assertMsg (failedAssertions { programs.pin-toolkit.package = pkgs.runCommand "w" { passthru.plugins = pkg.passthru.plugins; } "mkdir $out"; } == [ ]) "package without .override with every plugin enabled: fine";
    assert lib.assertMsg (lib.filter (m: m != "") hmMismatches == [ ]) "HM options differ from the global schema: ${lib.concatStringsSep "; " (lib.filter (m: m != "") hmMismatches)}";
    # the module system rejects what is not in the closed global set (K.T21a)
    assert lib.assertMsg (settingsFail { programs.pin-toolkit.settings.pin.update = true; }) "settings.pin (repo-only table): unknown option";
    assert lib.assertMsg (settingsFail { programs.pin-toolkit.settings.update = { enabled = true; }; }) "the old `update` table (repo-only): unknown option";
    assert lib.assertMsg (!settingsFail { programs.pin-toolkit.settings.concurrency = 1; }) "control: concurrency = 1 evaluates";
    assert lib.assertMsg (settingsFail { programs.pin-toolkit.settings.concurrency = 0; }) "concurrency = 0 must fail evaluation (1..=256)";
    assert lib.assertMsg (!settingsFail { programs.pin-toolkit.settings.limits.response-mib = 4096; }) "control: limits.response-mib = 4096 evaluates";
    assert lib.assertMsg (settingsFail { programs.pin-toolkit.settings.limits.response-mib = 4097; }) "limits.response-mib = 4097 must fail evaluation";
    assert lib.assertMsg (!settingsFail { programs.pin-toolkit.settings.hosts."h.example" = { kind = "oci"; ca-file = "/abs/ca.pem"; }; }) "control: oci host with an absolute ca-file evaluates";
    assert lib.assertMsg (settingsFail { programs.pin-toolkit.settings.hosts."h.example" = { kind = "oci"; ca-file = "rel/ca.pem"; }; }) "relative ca-file must fail evaluation";
    assert lib.assertMsg (settingsFail (host { kind = "gitlab"; token-env = "ghp_0123456789abcdef"; })) "token-env with a secret prefix (a valid name) must fail evaluation";
    assert lib.assertMsg (settingsFail (host { kind = "gitlab"; token-env = lib.concatStrings (lib.genList (_: "a") 65); })) "token-env longer than 64 must fail evaluation";
    assert lib.assertMsg (!settingsFail { programs.pin-toolkit.settings.gitlab-host = "GitLab.Example.com:8443"; }) "control: gitlab-host with upper case and a port evaluates";
    assert lib.assertMsg (settingsFail { programs.pin-toolkit.settings.gitlab-host = "https://gitlab.example.com"; }) "gitlab-host with a scheme must fail evaluation";
    assert lib.assertMsg (settingsFail { programs.pin-toolkit.settings.gitlab-host = "glpat-abc.example.com"; }) "gitlab-host that looks like a secret must fail evaluation";
    assert lib.assertMsg (!settingsFail { programs.pin-toolkit.settings.trusted-registries = [ "registry.example.com/team" ]; }) "control: trusted-registries with a path evaluates";
    assert lib.assertMsg (settingsFail { programs.pin-toolkit.settings.trusted-registries = [ "" ]; }) "an empty trusted-registries entry must fail evaluation";
    assert lib.assertMsg (settingsFail { programs.pin-toolkit.settings.trust-gitlab-registry = "yes"; }) "a non-boolean trust-gitlab-registry must fail evaluation";
    assert lib.assertMsg (settingsFail { programs.pin-toolkit.settings.own-path-api = "yes"; }) "a non-boolean own-path-api must fail evaluation";
    assert lib.assertMsg (!settingsFail (host { kind = "gitlab"; registry = "registry.example.com:5050"; })) "control: a gitlab host with a registry evaluates";
    assert lib.assertMsg (!settingsFail (host { kind = "gitlab"; registry = "[::1]:5000"; })) "control: an IPv6 registry evaluates";
    assert lib.assertMsg (settingsFail (host { kind = "gitlab"; registry = "https://r.example.com"; })) "a registry with a scheme must fail evaluation";
    assert lib.assertMsg (settingsFail (host { kind = "gitlab"; registry = "r.example.com/x"; })) "a registry with a path must fail evaluation";
    assert lib.assertMsg (settingsFail (host { kind = "gitlab"; registry = "u:p@r.example.com"; })) "a registry with userinfo must fail evaluation";
    assert lib.assertMsg (!settingsFail (host { kind = "gitlab"; registry = "docker.io"; })) "control: a public registry evaluates (the build's config check refuses it)";
    assert lib.assertMsg (settingsFail (host { kind = "gitlab"; remote-reads = "yes"; })) "a non-boolean remote-reads must fail evaluation";
    assert lib.assertMsg (!settingsFail (host { kind = "gitlab"; remote-reads = true; })) "control: remote-reads = true evaluates";
    assert lib.assertMsg (settingsFail (host { kind = "gitlab"; remote-read-paths = [ ]; })) "an empty remote-read-paths must fail evaluation";
    assert lib.assertMsg (settingsFail (host { kind = "gitlab"; remote-read-paths = [ "." ]; })) "a `.` remote-read-paths segment must fail evaluation";
    assert lib.assertMsg (settingsFail (host { kind = "gitlab"; remote-read-paths = [ "acme/../x" ]; })) "a `..` remote-read-paths segment must fail evaluation";
    assert lib.assertMsg (!settingsFail (host { kind = "gitlab"; remote-read-paths = [ "acme/" ".config/x" ]; })) "control: remote-read-paths prefixes evaluate";
    # M-R (T33; PT-C33, D266, D271): the typed repo-remote-reads options
    assert lib.assertMsg (!settingsFail { programs.pin-toolkit.settings."repo-remote-reads" = validRead; }) "control: a valid repo-remote-reads table evaluates";
    assert lib.assertMsg (settingsFail (entryWith { reads = [ "own-path-ap" ]; })) "reads = [ own-path-ap ] must fail evaluation";
    assert lib.assertMsg (lib.length twoModules.allow == 2 && twoModules.mode == "ask") "two modules with one allow entry each: two entries, mode ask";
    assert lib.assertMsg (lib.length stateExport.programs.pin-toolkit.settings."repo-remote-reads".allow == 2) "state-export.nix next to a hand-written allow: two entries";
    assert lib.assertMsg (full.programs.pin-toolkit.settings."repo-remote-reads".mode == "ask-once") "full: repo-remote-reads table";
    assert lib.assertMsg (map (e: e.root) trickyAllow == trickyRoots) "state-export-tricky.nix: the roots differ from the TRICKY strings";
    assert lib.assertMsg (settingsFail (entryWith { reads = [ ]; })) "reads = [ ] must fail evaluation";
    assert lib.assertMsg (settingsFail (entryWith { hosts = [ ]; })) "hosts = [ ] must fail evaluation";
    pkgs.runCommand "pin-toolkit-hm-module-check" { } ''
      f=${full.xdg.configFile."pin-toolkit/config.toml".source}
      grep -qx 'version = 1' $f
      mkdir -p xdg/pin-toolkit && cp $f xdg/pin-toolkit/config.toml
      XDG_CONFIG_HOME=$PWD/xdg ${pkg}/bin/pin-toolkit config show > show
      grep -qx 'concurrency = 4' show
      grep -qxF 'trusted-registries = ["registry.example.com/team"]' show
      grep -qx 'trust-gitlab-registry = true' show
      grep -qx 'own-path-api = true' show
      grep -qxF 'hosts."gitlab.example.com".token-env = "GITLAB_EXAMPLE_TOKEN"' show
      grep -qxF 'hosts."gitlab.other.example".kind = "gitlab"' show
      ! grep -qF 'hosts."gitlab.other.example".token-env' show
      grep -qxF 'hosts."gitlab.other.example".registry = "registry.example.com:5050"' show
      grep -qxF 'hosts."gitlab.other.example".remote-reads = true' show
      grep -qxF 'hosts."gitlab.other.example".remote-read-paths = ["acme/", ".config/x"]' show
      grep -qxF 'repo-remote-reads.mode = "ask-once"' show
      grep -qxF 'repo-remote-reads.allow = [{ hosts = ["gitlab.example.com"], reads = ["own-path-api"], root = "/home/u/projects/a" }]' show
      grep -qxF 'repo-remote-reads.deny = [{ root = "/home/u/projects/b" }]' show
      # (d) and (e): these configs build (the build-time config check runs) and keep their roots
      cat ${stateExport.xdg.configFile."pin-toolkit/config.toml".source} > state-export.toml
      grep -qF 'root = "/home/u/projects/app"' state-export.toml
      grep -qF 'root = "/home/u/hand"' state-export.toml
      cat ${noSuchDir.xdg.configFile."pin-toolkit/config.toml".source} > no-such-dir.toml
      grep -qF 'root = "/home/u/no-such-dir"' no-such-dir.toml
      cat ${groups.xdg.configFile."pin-toolkit/config.toml".source} > groups.toml
      grep -qF '"~/projects"' groups.toml
      # a public registry evaluates but fails the build's `config check`
      printf 'version = 1\n[hosts."gitlab.example.com"]\nkind = "gitlab"\nregistry = "docker.io"\n' > public.toml
      ! ${pkg}/bin/pin-toolkit config check --global public.toml 2> err
      grep -qF 'is a public registry (docker.io)' err
      touch $out
    '';
  workflows = pkgs.runCommand "pin-toolkit-workflows-check" {
    nativeBuildInputs = [ pkgs.actionlint pkgs.shellcheck pkgs.yq-go pkgs.zizmor ];
    src = lib.fileset.toSource { root = ../.; fileset = ../.github/workflows; };
  } ''
    cd $src
    # GitHub runs *.yml and *.yaml alike; a new file must not escape the checks
    shopt -s nullglob
    wf=(.github/workflows/*.yml .github/workflows/*.yaml)
    [ ''${#wf[@]} -gt 0 ] || { echo "no workflow files found under .github/workflows"; exit 1; }
    actionlint -no-color "''${wf[@]}"
    # every `uses:` pinned by a full commit SHA with a `# vX` comment (spec §8.3)
    if grep -nE '^\s*(-\s+)?uses:' "''${wf[@]}" | grep -vE 'uses: [^@ ]+@[0-9a-f]{40} # v[0-9]'; then
      echo "unpinned uses: above"; exit 1
    fi
    # least privilege: no workflow-wide grant, every job states its own
    for f in "''${wf[@]}"; do
      yq -e '(.permissions | tag) == "!!map" and (.permissions | length) == 0 and ([.jobs[] | select((.permissions | tag) != "!!map")] | length) == 0' "$f" > /dev/null \
        || { echo "$f: top-level permissions must be {} and every job must declare permissions"; exit 1; }
    done
    # static security audit (template injection, dangerous triggers, flow-style or
    # unpinned uses, artipacked, ...): any finding fails; the audits that need the
    # GitHub API are skipped by --offline (review B-L1)
    zizmor --offline .github/workflows
    touch $out
  '';
  # offline half of the GitLab smoke (DF1): the committed CI glue has the shape
  # the GitLab jobs assume; the network half (pin-toolkit --check, ci/smoke/smoke.sh)
  # stays out of Nix and runs in the task checks and on gitlab.com
  gitlab-ci = pkgs.runCommand "pin-toolkit-gitlab-ci-check" {
    nativeBuildInputs = [ pkgs.shellcheck pkgs.yq-go ];
    src = lib.fileset.toSource { root = ../.; fileset = lib.fileset.unions [ ../.gitlab-ci.yml ../.pin-toolkit.toml ../ci/smoke ]; };
  } ''
    cd $src
    export HOME=$TMPDIR
    yq 'select(document_index == 0)' .gitlab-ci.yml > $TMPDIR/head.yml
    yq 'select(document_index == 1)' .gitlab-ci.yml > $TMPDIR/jobs.yml
    yq -e '.spec.inputs.release-tag.default == "$CI_COMMIT_TAG"' $TMPDIR/head.yml > /dev/null
    yq -e '(.workflow.rules | length) == 3 and ([.workflow.rules[].if | select(test("^\$CI_PIPELINE_SOURCE == \"push\" && "))] | length) == 2 and .workflow.rules[2].if == "$CI_PIPELINE_SOURCE == \"web\""' $TMPDIR/jobs.yml > /dev/null
    yq -e '.release-image.rules[0] | ((.["if"] == "$CI_COMMIT_TAG =~ /^v[0-9]/") and (.when == "delayed") and (.start_in == "45 minutes"))' $TMPDIR/jobs.yml > /dev/null
    yq -e '.default.interruptible == true and .default.timeout == "5m"' $TMPDIR/jobs.yml > /dev/null
    # every branch and tag job runs the released image, digest-pinned by pin-toolkit
    # (the release-image line is the one deliberate exception, see its comment)
    [ "$(grep -cE '^  image: ghcr\.io/grburst/pin-toolkit:[0-9][^@ ]*@sha256:[0-9a-f]{64}$' .gitlab-ci.yml)" = 2 ]
    for j in $(yq '.[] | select(tag == "!!map" and has("script")) | key' $TMPDIR/jobs.yml); do
      yq ".\"$j\".script | join(\"\n\")" $TMPDIR/jobs.yml > $TMPDIR/$j.sh
      shellcheck -s sh $TMPDIR/$j.sh
    done
    shellcheck -s sh ci/smoke/smoke.sh ci/smoke/released/smoke.sh
    # smoke on main runs the released fixture of the image it uses (D430)
    v=$(cat ci/smoke/released/VERSION)
    [ "$(grep -cE "^  image: ghcr\\.io/grburst/pin-toolkit:$v@sha256:" .gitlab-ci.yml)" = 2 ]
    [ "$(yq '.smoke.script | length' $TMPDIR/jobs.yml)" = 1 ]
    yq -e '.smoke.script[0] == "sh ci/smoke/released/smoke.sh smoke-out"' $TMPDIR/jobs.yml > /dev/null
    [ "$(yq '[.release-image.script[] | select(. == "sh ci/smoke/smoke.sh smoke-out")] | length' $TMPDIR/jobs.yml)" = 1 ]
    ${pkg}/bin/pin-toolkit --config .pin-toolkit.toml config show | grep -qxF 'plugins.gitlab-ci.files = [".gitlab-ci.yml", ".gitlab/ci/**/*.yml"]'
    touch $out
  '';
  # leaf checks keep no cargo artifacts: their outputs would be pushed to Cachix
  # (nextest 89 MB, no-default 13 MB) and could evict the package the consumers pull
  clippy = craneLib.cargoClippy (ca // {
    cargoClippyExtraArgs = "--all-targets -- -D warnings";
    doInstallCargoArtifacts = false;
  });
  nextest = craneLib.cargoNextest (ca // {
    cargoNextestExtraArgs = "--no-tests=fail${devAssertions}"; # a filter or source change that runs nothing is red
    env = testEnv;
    doInstallCargoArtifacts = false;
    __darwinAllowLocalNetworking = true;
  });
  nextest-no-default = craneLib.cargoNextest (ca // {
    pnameSuffix = "-nd";
    cargoExtraArgs = "--locked -p pin-toolkit --no-default-features";
    cargoNextestExtraArgs = "--no-tests=fail${devAssertions}";
    env = testEnv;
    doInstallCargoArtifacts = false;
    __darwinAllowLocalNetworking = true;
  });
  feature-matrix = craneLib.mkCargoDerivation (ca // {
    pnameSuffix = "-feature-matrix";
    nativeBuildInputs = [ pkgs.clippy ];
    doInstallCargoArtifacts = false;
    buildPhaseCargoCommand = ''
      for f in "" oci gitlab yaml helm-repo local oci,gitlab,test-support; do
        cargo clippy --profile release --locked -p pin-core --no-default-features ''${f:+--features "$f"} --all-targets -- -D warnings
      done
      for f in "" helm gitlab-ci; do
        cargo clippy --profile release --locked -p pin-toolkit --no-default-features ''${f:+--features "$f"} --all-targets -- -D warnings
      done
    '';
    installPhaseCommand = "mkdir -p $out";
  });
  d38 = craneLib.mkCargoDerivation (ca // {
    pnameSuffix = "-d38";
    doInstallCargoArtifacts = false;
    buildPhaseCargoCommand = ''
      cargo check --profile release --locked -p pin-gitlab-ci -p pin-helm -p pin-toolkit
      for p in pin-gitlab-ci pin-helm pin-toolkit; do
        t=$(cargo tree --locked -p "$p" -e normal,build -f '{p} {f}')
        if grep -q 'pin-core.*test-support' <<< "$t"; then
          echo "D38: a normal dependency of $p enables pin-core/test-support"; exit 1
        fi
      done
    '';
    installPhaseCommand = "mkdir -p $out";
  });
  deny = craneLib.cargoDeny {
    inherit (common.args) pname version;
    src = lib.fileset.toSource {
      root = ../.;
      fileset = lib.fileset.unions [ (lib.fileset.fromSource common.src) ../deny.toml ];
    };
  };
  fmt = craneLib.cargoFmt { inherit (common) src; inherit (common.args) pname version; };
  # mkCargoDerivation, not cargoDoc: cargoDoc hard-codes its install phase and
  # would push the 7.6 MB rendered HTML to Cachix on every main push (review A-L2)
  doc = craneLib.mkCargoDerivation (ca // {
    pnameSuffix = "-doc";
    env.RUSTDOCFLAGS = "-D warnings";
    doInstallCargoArtifacts = false;
    buildPhaseCargoCommand = "cargoWithProfile doc --locked --workspace --all-features --no-deps";
    installPhaseCommand = "mkdir -p $out";
  });
}
// lib.optionalAttrs pkgs.stdenv.hostPlatform.isLinux (
  let
    static = self.packages.${system}.pin-toolkit-static;
    image = self.packages.${system}.container;
    dist = self.packages.${system}.dist;
    arch = { x86_64-linux = "amd64"; aarch64-linux = "arm64"; }.${system};
    # written out, not derived: the check pins the published asset name
    triple = { x86_64-linux = "x86_64-unknown-linux-musl"; aarch64-linux = "aarch64-unknown-linux-musl"; }.${system};
  in
  {
    static = pkgs.runCommand "pin-toolkit-static-check" { nativeBuildInputs = [ pkgs.file ]; } ''
      file -L ${static}/bin/pin-toolkit | tee /dev/stderr | grep -q 'static-pie linked\|statically linked'
      echo ${layout static} > $out
    '';
    dist = pkgs.runCommand "pin-toolkit-dist-check" { } ''
      cd ${dist}
      name=pin-toolkit-v${static.version}-${triple}
      [ "$(ls | tr '\n' ' ')" = "$name.tar.gz $name.tar.gz.sha256 " ]
      sha256sum -c $name.tar.gz.sha256
      want=$( (echo LICENSE; echo README.md; ls ${static}/bin) | sed "s|^|$name/|" | sort)
      got=$(tar -tzf $name.tar.gz | grep -v '/$' | sort)
      [ "$got" = "$want" ] || { echo "tarball: $got"; echo "expected: $want"; exit 1; }
      # the shipped binary is the static one checks.static validated (review A-M2)
      x=$(mktemp -d) && tar -xzf $name.tar.gz -C $x
      cmp $x/$name/pin-toolkit ${static}/bin/pin-toolkit
      touch $out
    '';
    container = pkgs.runCommand "pin-toolkit-container-check" { nativeBuildInputs = [ pkgs.jq pkgs.gnutar pkgs.gzip pkgs.file ]; } ''
      mkdir img && tar -xzf ${image} -C img
      cfg=$(jq -r '.[0].Config' img/manifest.json)
      jq -e '(.config.Entrypoint // null) == null and (.config.Cmd // null) == null' img/$cfg
      jq -e '.config.Env | index("SSL_CERT_FILE=/etc/ssl/certs/ca-bundle.crt") != null' img/$cfg
      jq -e '.architecture == "${arch}" and .os == "linux"' img/$cfg
      mkdir root
      for l in $(jq -r '.[0].Layers[]' img/manifest.json); do tar -xf img/$l -C root; done
      # resolve a path inside the image (absolute symlinks point into its /nix/store)
      resolve() {
        local p=$1 i t
        for i in 1 2 3 4 5 6 7 8; do
          [ -L "root$p" ] || break
          t=$(readlink "root$p")
          case $t in /*) p=$t ;; *) p=$(dirname "$p")/$t ;; esac
        done
        [ -f "root$p" ] && echo "root$p"
      }
      for f in /bin/busybox /bin/sh /bin/grep /bin/pin-toolkit /etc/ssl/certs/ca-bundle.crt; do
        resolve $f > /dev/null || { echo "image lacks $f"; exit 1; }
      done
      # /tmp is sticky and world-writable (the tar header: extracting as a user drops the bit)
      for l in $(jq -r '.[0].Layers[]' img/manifest.json); do tar -tvf img/$l; done \
        | grep -q '^drwxrwxrwt .* \./tmp/$' || { echo "image: /tmp is not drwxrwxrwt"; exit 1; }
      # sh and grep are the image's own busybox, and it is static: a dynamic one
      # runs here (the sandbox has a libc) but not in a bare GitLab job (review A-M2)
      bb=$(resolve /bin/busybox)
      [ "$(resolve /bin/sh)" = "$bb" ] && [ "$(resolve /bin/grep)" = "$bb" ]
      file -L "$bb" | tee /dev/stderr | grep -q 'statically linked\|static-pie linked'
      $bb sh -c 'echo sh ok' | $bb grep -qx 'sh ok' # busybox: the applet comes from argv
      # the shipped binary is the static one checks.static validated
      cmp "$(resolve /bin/pin-toolkit)" ${static}/bin/pin-toolkit
      $(resolve /bin/pin-toolkit) --version | grep -qx 'pin-toolkit ${static.version}'
      size=$(stat -c %s ${image}); echo "image ${image}: $size bytes"
      [ "$size" -lt 10000000 ]
      touch $out
    '';
  }
)
