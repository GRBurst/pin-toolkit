# Home Manager module (spec §8.2, O1): enabling a plugin is a build
# decision; configuring is a runtime decision (repo .pin-toolkit.toml).
# `self` = the pin-toolkit flake (default package from its own nixpkgs, so
# the store path matches the Cachix-cached one).
self:
{ config, lib, pkgs, ... }:
let
  cfg = config.programs.pin-toolkit;
  toml = pkgs.formats.toml { };
  allPlugins = import ./plugins.nix lib;
  enabled = lib.filter (p: cfg.plugins.${p}.enable) allPlugins;
  available = cfg.package.passthru.plugins or [ ];
  missing = lib.subtractLists available enabled;
  # Looks like a pasted secret (value::SECRET_PREFIXES, same order; D106): the
  # file is written to the world-readable store before any build-time check
  # (cross builds skip it).
  secretPrefixes = [
    "glpat-" "gldt-" "glptt-" "glrt-" "gloas-"
    "ghp_" "gho_" "ghu_" "ghs_" "ghr_" "github_pat_"
    "dckr_pat_" "dckr_oat_"
  ];
  looksSecret = prefixOf: v: lib.any (p: lib.hasPrefix p (prefixOf v)) secretPrefixes;
  # An environment variable NAME (spec §7.3), never a value: the grammar
  # `[A-Za-z_][A-Za-z0-9_]*`, at most 64 characters and no secret prefix, so a
  # pasted token is refused at evaluation (`ghp_…` is a valid name by grammar
  # alone; the binary's `config check` applies the same rule).
  envName = lib.types.addCheck (lib.types.strMatching "[A-Za-z_][A-Za-z0-9_]*")
    (v: lib.stringLength v <= 64 && !looksSecret lib.id v);
  envOption = nullOpt envName;
  # `name[:port]` (pin_core::run::valid_gitlab_host, upper case allowed: the host
  # is lowercased later), port 1..65535 with leading zeros as `u16` parses them;
  # nix/checks.nix compares it with the schema's `gitlab-host` pattern.
  labelRe = "[A-Za-z0-9]([A-Za-z0-9-]*[A-Za-z0-9])?";
  portRe = "0*([1-9][0-9]{0,3}|[1-5][0-9]{4}|6[0-4][0-9]{3}|65[0-4][0-9]{2}|655[0-2][0-9]|6553[0-5])";
  gitlabHost = lib.types.addCheck (lib.types.strMatching "${labelRe}(\\.${labelRe})*(:${portRe})?")
    (v: !looksSecret lib.toLower v);
  # `host[:port]` with an IPv6 literal allowed (pin_core HostName, D212):
  # the schema's `hosts.<host>.registry` pattern (its `\]` is a plain `]`
  # here: Nix's POSIX regex refuses the escape); no secret prefix.
  registryHost = lib.types.addCheck
    (lib.types.strMatching "(${labelRe}(\\.${labelRe})*|\\[[0-9A-Fa-f:.]+])(:${portRe})?")
    (v: !looksSecret lib.toLower v);
  nullOpt = type: description: lib.mkOption { type = lib.types.nullOr type; default = null; inherit description; };
  # unset (null) keys and empty tables are not written
  # lists are pruned element-wise: a null `origin`, `reads` or `hosts` inside
  # an entry is dropped too (D272)
  prune = a:
    lib.filterAttrs (_: v: v != null && v != { })
      (lib.mapAttrs (_: v: if lib.isAttrs v then prune v
                           else if lib.isList v then map (x: if lib.isAttrs x then prune x else x) v
                           else v) a);
  # F.10 (D270, D271, D272): the switches of pin_core::policy::REMOTE_READ_SWITCHES
  # (checks.nix compares them with the schema's enum)
  remoteReadSwitches = [ "own-path-api" "api-includes" "api-sources" "check-upstream" ];
  remoteReadEntry = lib.types.submodule { options = {
    root = lib.mkOption { type = lib.types.str; description = "Absolute path of the project root (compared after canonicalisation, else lexically)."; };
    origin = nullOpt lib.types.str "The origin `host[:port]/path` (no scheme, user or query); \"\": a project without origin; unset: any origin in a deny entry, a project without origin in an allow entry.";
    reads = nullOpt (lib.types.nonEmptyListOf (lib.types.enum remoteReadSwitches)) "Remote-read switches; unset: every; never empty.";
    hosts = nullOpt (lib.types.nonEmptyListOf gitlabHost) "Hosts `host[:port]`; unset: every allowed host; never empty.";
  }; };
  # [limits] names and registry bounds (pin_core::keys; K.T21b compares them
  # with the committed global schema)
  limitBounds = {
    helper-timeout-secs = [ 1 600 ];
    http-timeout-secs = [ 1 3600 ];
    project-units = [ 100000 100000000 ];
    response-mib = [ 1 4096 ];
    retry-after-max-secs = [ 0 3600 ];
    retry-attempts = [ 1 10 ];
    retry-base-ms = [ 1 60000 ];
    retry-budget-secs = [ 0 3600 ];
    retry-cap-ms = [ 1 600000 ];
    tag-list-mib = [ 1 4096 ];
    tag-list-pages = [ 1 100000 ];
  };
  hostType = lib.types.submodule {
    options = {
      kind = lib.mkOption {
        type = lib.types.enum [ "gitlab" "helm-repo" "oci" ];
        description = "What the host is; decides which of the other keys are required.";
      };
      token-env = envOption "gitlab (optional; none: no token is sent): the NAME of the environment variable holding the PRIVATE-TOKEN.";
      username-env = envOption "helm-repo: the NAME of the environment variable holding the basic-auth user.";
      password-env = envOption "helm-repo: the NAME of the environment variable holding the basic-auth password.";
      registry = nullOpt registryHost "gitlab (optional): its container registry `host[:port]`; a local run's own registry path is it plus the project path (never a public registry: `config check` refuses docker.io and the like).";
      remote-reads = nullOpt lib.types.bool "gitlab (optional): this host may receive remote reads (true) or not (false); unset: only the primary GitLab host may, unless it is a shared SaaS host (gitlab.com).";
      # P §17 (rev. 8.3.1, L5): whole segments, never `.`, `..` or empty;
      # no scheme, leading `/`, `*` or `%` (the binary's PathPrefix rule).
      remote-read-paths = nullOpt (lib.types.nonEmptyListOf (lib.types.strMatching "([A-Za-z0-9_-][A-Za-z0-9._-]*|[.][A-Za-z0-9_-][A-Za-z0-9._-]*|[.][.][A-Za-z0-9._-]+)(/([A-Za-z0-9_-][A-Za-z0-9._-]*|[.][A-Za-z0-9_-][A-Za-z0-9._-]*|[.][.][A-Za-z0-9._-]+))*/?")) "gitlab (optional): project-path prefixes (`acme/`, `tools/ci`) this host's remote reads are narrowed to, on whole path segments; set, they imply remote-reads = true (recommended on gitlab.com).";
      ca-file = nullOpt (lib.types.strMatching "/.*") "oci (required) or gitlab (optional): absolute path of a PEM file of extra CA certificates, trusted for that host name only (a runtime path, not copied into the store).";
    };
  };
  configFile = toml.generate "pin-toolkit-config.toml" ({ version = 1; } // prune cfg.settings);
  # The binary that reads the file validates it: a bad key fails the build
  # (home-manager switch), not every later run (exit 2). A cross-built
  # generation cannot run the host binary: the file is copied unvalidated.
  checkedConfig =
    if pkgs.stdenv.buildPlatform.canExecute pkgs.stdenv.hostPlatform then
      pkgs.runCommand "pin-toolkit-config.toml" { } ''
        ${lib.getExe cfg.finalPackage} config check --global ${configFile}
        cp ${configFile} $out
      ''
    else
      configFile;
in
{
  options.programs.pin-toolkit = {
    enable = lib.mkEnableOption "installing pin-toolkit, the pinning toolkit for CI files, and its global config file (nothing runs by itself)";
    package = lib.mkOption {
      type = lib.types.package;
      default =
        self.packages.${pkgs.stdenv.hostPlatform.system}.default
          or (throw "pin-toolkit: no package for ${pkgs.stdenv.hostPlatform.system}; set programs.pin-toolkit.package");
      defaultText = lib.literalExpression "pin-toolkit.packages.\${system}.default";
      description = "The pin-toolkit package with every plugin (the Cachix-cached store path).";
    };
    plugins = lib.genAttrs allPlugins (p: {
      enable = lib.mkOption {
        type = lib.types.bool;
        default = true;
        description = ''
          Build the ${p} plugin into pin-toolkit. Disabling any plugin makes
          `finalPackage` a feature-trimmed build that is not in the
          pin-toolkit Cachix cache and compiles locally. To stop a built
          plugin from running in a repository, set `[plugins.${p}] run = false`
          in its `.pin-toolkit.toml` instead.
        '';
      };
    });
    settings = lib.mkOption {
      type = lib.types.submodule {
        # the closed global set (spec §7.1); the binary's `config check` runs at
        # build time on top of these types
        options = {
          json = nullOpt lib.types.bool "Print the report as JSON (default false).";
          verbosity = nullOpt (lib.types.enum [ "quiet" "default" "verbose" ]) "Output level: quiet, default or verbose (default default; -v, -q and PIN_TOOLKIT_VERBOSITY override it).";
          summary = nullOpt lib.types.bool "Print the end-of-run summary on stderr (default true).";
          concurrency = nullOpt (lib.types.ints.between 1 256) "Maximum parallel requests, 1..256 (default 4).";
          gitlab-host = nullOpt gitlabHost "The primary GitLab host `name[:port]` (default gitlab.com; ignored in a CI job, where CI_SERVER_HOST names it).";
          walk.gitignore = nullOpt lib.types.bool "Honour .gitignore while walking the repository (default true).";
          strict-resolution = nullOpt lib.types.bool "Strict model resolution, e.g. an include glob that matches no file blocks; false resolves as GitLab does (default true; read by the variable pass, V1d-2b).";
          plugins.gitlab-ci.strict-resolution = nullOpt lib.types.bool "strict-resolution for GitLab CI alone; on the same layer it beats the global key, a higher layer of the global key beats it (unset: the global key).";
          # The binary's `config check` validates each entry (D204).
          trusted-registries = nullOpt (lib.types.listOf lib.types.nonEmptyStr) "Registry prefixes `host[:port][/path]` that are ours: they may receive text from followed files and count as own (none by default; a whole public registry needs a path).";
          own-path-api = nullOpt lib.types.bool "Ask the GitLab projects API for a project's own registry path when no offline step finds it (default false).";
          send-followed-text = nullOpt lib.types.bool "Look up uses whose text comes from followed files even when the registry is not trusted (default false; a trust warning names the hosts).";
          plugins.gitlab-ci.api-includes = nullOpt lib.types.bool "Read included files of other projects through the GitLab Files API (default false).";
          plugins.gitlab-ci.api-sources = nullOpt lib.types.bool "Read included files through the URL entries of [plugins.gitlab-ci.sources] (default false).";
          plugins.gitlab-ci.check-upstream = nullOpt lib.types.bool "Ask GitLab first for included files at a branch that a local copy has (default false).";
          plugins.gitlab-ci.sources = nullOpt (lib.types.attrsOf lib.types.str) "Per project path: the URL of its GitLab source, or a local path.";
          trust-gitlab-registry = nullOpt lib.types.bool "Trust the whole container registry host of a self-managed GitLab's derived own path, never a public one (default false).";
          # D536: the build-time `config check --global` never resolves entries against $HOME.
          trusted-groups = nullOpt (lib.types.listOf lib.types.nonEmptyStr) "Folders below $HOME (`~/x` or absolute) whose .pin-toolkit.toml files outside a repository configure the repositories below them and whose child checkouts serve includes, whoever owns them (none by default).";
          group-config-in-ci = nullOpt lib.types.bool "Apply group configs in CI too; needs a global config named with --global-config (default false).";
          "repo-remote-reads" = {
            mode = nullOpt (lib.types.enum [ "allow" "ask" "ask-once" "deny" ]) "What a repository's own config may switch on (remote reads): allow (default), ask, ask-once or deny.";
            allow = nullOpt (lib.types.listOf remoteReadEntry) "Repositories whose remote-read switches are allowed without a prompt (an entry: root, and optionally origin, reads and hosts).";
            deny = nullOpt (lib.types.listOf remoteReadEntry) "Repositories whose remote-read switches are refused; a deny entry wins over an allow entry.";
          };
          limits = lib.mapAttrs
            (n: b: nullOpt (lib.types.ints.between (lib.elemAt b 0) (lib.elemAt b 1))
              "Resource cap `limits.${n}`, ${toString (lib.elemAt b 0)}..${toString (lib.elemAt b 1)}.")
            limitBounds;
          hosts = lib.mkOption {
            type = lib.types.attrsOf hostType;
            default = { };
            description = "Per-host bindings `[hosts.\"<host>\"]` (spec §7.3): environment-variable names only.";
          };
        };
      };
      default = { };
      example = lib.literalExpression ''
        {
          concurrency = 4;
          hosts."gitlab.example.com" = { kind = "gitlab"; token-env = "GITLAB_EXAMPLE_TOKEN"; };
        }
      '';
      description = ''
        The global configuration file `pin-toolkit/config.toml` (`version = 1`
        is added): `json`, `concurrency`, `gitlab-host`, `walk`, `strict-resolution`,
        `plugins.gitlab-ci.strict-resolution`,
        `trusted-registries`, `trust-gitlab-registry`, `own-path-api`,
        `repo-remote-reads` (`mode`, `allow`, `deny`), `limits` (resource caps)
        and `[hosts]`; the options are typed,
        unknown keys fail evaluation.
        Environment-variable names only, never secret values (the Nix store is
        world-readable). Repository settings belong in `.pin-toolkit.toml`.
      '';
    };
    finalPackage = lib.mkOption {
      type = lib.types.package;
      readOnly = true;
      description = "The package installed: `package`, or a feature-trimmed override of it.";
    };
  };

  config = lib.mkMerge [
    {
      # defined even when disabled (a lazily-failing read), so other modules can
      # refer to it unconditionally like the other `finalPackage` options
      programs.pin-toolkit.finalPackage =
        if lib.naturalSort enabled == lib.naturalSort available then cfg.package
        else cfg.package.override { plugins = enabled; };
    }
    (lib.mkIf cfg.enable {
      assertions = [
        {
          assertion = lib.naturalSort enabled == lib.naturalSort available || cfg.package ? override;
          message = "programs.pin-toolkit.package has no `.override`, so it cannot be trimmed to the enabled plugins (${lib.concatStringsSep ", " enabled}); keep all plugins enabled or use a package built with pin-toolkit's package.nix";
        }
        {
          assertion = missing == [ ];
          message = "programs.pin-toolkit: plugin(s) ${lib.concatStringsSep ", " missing} enabled but not in programs.pin-toolkit.package (its passthru.plugins: ${lib.concatStringsSep ", " available})";
        }
      ];
      home.packages = [ cfg.finalPackage ];
      xdg.configFile."pin-toolkit/config.toml".source = checkedConfig;
    })
  ];
}
