# The saarthi node daemon as a home-manager module (ADR-0041).
#
# Runs `saarthi-node serve` for the logged-in user: it observes every Claude Code
# session on the machine through the hook endpoint, the transcript and Claude Code's
# session registry, holds one gRPC stream to the hub, and gates permission dialogs. A
# launchd user agent on Darwin, a systemd user service on Linux; it runs as the user
# because it reads that user's `~/.claude`.
#
# The hooks block that points Claude Code at the daemon must live in the user's own
# settings file (SessionStart fires only from there, not from a `--settings` file). With
# `claudeHooks` (on by default) the module adds it to `programs.claude-code.settings`, the
# block `saarthi-node hooks` prints; a block merged into a home-manager-written
# settings.json by hand is lost at the next switch.
#
# `self` is this flake, for the default package.
self:
{
  config,
  lib,
  pkgs,
  ...
}:
let
  cfg = config.services.saarthi-node;
  # saarthi-node from the home profile, for the shell holder (ADR-0078).
  holder = "${config.home.profileDirectory}/bin/saarthi-node";
  toml = pkgs.formats.toml { };
  profilesFile = toml.generate "saarthi-profiles.toml" { profiles = cfg.profiles; };
  servicesFile = toml.generate "saarthi-services.toml" {
    services = lib.mapAttrs (_: lib.filterAttrs (_: v: v != null)) cfg.services;
  };
  args = [
    "${cfg.package}/bin/saarthi-node"
    "serve"
  ]
  ++ lib.optionals (cfg.hub != null) [
    "--hub"
    cfg.hub
    "--token-file"
    cfg.tokenFile
  ]
  ++ lib.optionals (cfg.identityFile != null) [
    "--identity-file"
    cfg.identityFile
  ]
  ++ [
    "--hook-addr"
    cfg.hookAddr
  ]
  ++ lib.optionals (cfg.name != null) [
    "--name"
    cfg.name
  ]
  ++ lib.concatMap (g: [
    "--ignore-cwd"
    g
  ]) cfg.ignoreCwd
  ++ lib.optional cfg.claudeUsage "--claude-usage"
  ++ lib.optional cfg.keepAwake "--keep-awake"
  ++ lib.optional cfg.terminal "--terminal"
  ++ lib.optional (!cfg.promptSuggestions) "--no-prompt-suggestions"
  ++ lib.concatMap (r: [
    "--spawn-root"
    r
  ]) cfg.spawnRoots
  ++ lib.optionals (cfg.claude != null) [
    "--claude"
    cfg.claude
  ]
  ++ lib.optionals cfg.tailnet.enable (
    [ "--tailnet" ]
    ++ lib.optionals (cfg.tailnet.authKeyFile != null) [
      "--tailnet-authkey-file"
      cfg.tailnet.authKeyFile
    ]
    ++ lib.optionals (cfg.tailnet.hostname != null) [
      "--tailnet-hostname"
      cfg.tailnet.hostname
    ]
  )
  ++ lib.optionals (cfg.profiles != { }) [
    "--profiles"
    "${profilesFile}"
  ]
  ++ lib.optionals (cfg.services != { }) [
    "--services"
    "${servicesFile}"
  ]
  ++ cfg.extraArgs;
  # What a sandbox of bubblewrap's is made with. After what is on the PATH, as Ubuntu's AppArmor knows its own bwrap.
  boxed = lib.any (p: (p.backend or "") == "bubblewrap") (lib.attrValues cfg.profiles);
  boxTools = lib.makeBinPath [
    pkgs.bubblewrap
    pkgs.passt
    pkgs.curl
  ];
  cmdline = lib.optionalString boxed ''PATH="$PATH:${boxTools}" '' + lib.escapeShellArgs args;
in
{
  options.services.saarthi-node = {
    enable = lib.mkEnableOption "the saarthi node daemon";

    package = lib.mkOption {
      type = lib.types.package;
      default = self.packages.${pkgs.stdenv.hostPlatform.system}.saarthi;
      defaultText = lib.literalExpression "saarthi.packages.\${system}.saarthi";
      description = ''
        The package providing the `saarthi-node` daemon and the `saarthi` client. It is
        also put on the user's PATH, for `saarthi run`, `saarthi ctl`, `saarthi tui` and
        `saarthi-node hooks`.
      '';
    };

    hub = lib.mkOption {
      type = lib.types.nullOr lib.types.str;
      default = null;
      example = "http://hub:7700";
      description = ''
        The hub's node service, `http://host:port`, with `tokenFile`. Null: the machine is who
        its identity says, from `identityFile` or, when that is null too, from `saarthi join`,
        which the node waits for.
      '';
    };

    tokenFile = lib.mkOption {
      type = lib.types.nullOr lib.types.str;
      default = null;
      example = "/run/agenix/saarthiNodeToken";
      description = ''
        File holding this node's pre-shared hub token, with `hub`. On Darwin give a fixed path:
        launchd does not expand the per-user temporary directory agenix defaults to.
      '';
    };

    identityFile = lib.mkOption {
      type = lib.types.nullOr lib.types.str;
      default = null;
      example = "/run/agenix/saarthiIdentity";
      description = ''
        Who this machine is, one secret in place of `hub`, `tokenFile` and the tailnet's key:
        what `saarthi invite machine <name> --identity` prints (ADR-0109). The node reads it
        where it lies, and again when it changes, and `saarthi` on this machine goes by it too.
        A fixed path on Darwin, as for `tokenFile`.
      '';
    };

    name = lib.mkOption {
      type = lib.types.nullOr lib.types.str;
      default = null;
      description = "Name this node registers under. Null: the hostname.";
    };
    tailnet = {
      enable = lib.mkEnableOption ''
        reaching the hub through a tailnet identity of the node's own, embedded tsnet
        (ADR-0048), whatever tailnet the host is on; `hub` then names the hub as on that
        tailnet, such as `http://saarthi-hub:7700`. The state is kept in
        `~/.local/state/saarthi/tailnet`
      '';
      authKeyFile = lib.mkOption {
        type = lib.types.nullOr lib.types.str;
        default = null;
        example = "/run/agenix/saarthiNodeTailnetKey";
        description = ''
          File holding a pre-approved auth key, used for the first join and when the
          tailnet has logged the identity out. Null: the state must exist already.
        '';
      };
      hostname = lib.mkOption {
        type = lib.types.nullOr lib.types.str;
        default = null;
        description = "The node's machine name on the tailnet. Null: `saarthi-<name>`.";
      };
    };

    hookAddr = lib.mkOption {
      type = lib.types.str;
      default = "127.0.0.1:7777";
      description = "Address the hook endpoint listens on; the hooks block points here.";
    };

    ignoreCwd = lib.mkOption {
      type = lib.types.listOf lib.types.str;
      default = [ ];
      example = [ "*/target/live-work-*" ];
      description = ''
        Globs over working directories whose sessions the daemon does not track at all: not
        listed, not tailed, their dialogs not held (ADR-0028).
      '';
    };

    claudeUsage = lib.mkOption {
      type = lib.types.bool;
      default = false;
      description = ''
        Report the account's rate-limit utilisation as health, reading the OAuth access
        token from Claude Code's credential store, read only, and polling Anthropic's usage
        endpoint every five minutes (ADR-0030).
      '';
    };

    promptSuggestions = lib.mkOption {
      type = lib.types.bool;
      default = true;
      description = ''
        Ask the sessions the node starts for a suggested next prompt after each turn, which
        the app and `saarthi tui` offer in the prompt box (EXP-20261209-krtvaq): one more
        request on the session's Claude account per turn.
      '';
    };

    keepAwake = lib.mkOption {
      type = lib.types.bool;
      default = false;
      description = ''
        Keep the machine out of idle sleep while a session is busy (`caffeinate -i` on
        Darwin, a `systemd-inhibit` lock on Linux, which needs a polkit rule for the user;
        ADR-0045), so a turn finishes and the hub link holds when the screen turns off
        (ADR-0031).
      '';
    };

    terminal = lib.mkOption {
      type = lib.types.bool;
      default = false;
      description = ''
        Offer a terminal to the owner's clients (ADR-0054): the app opens the user's login
        shell on this machine, in their home directory, through the hub, and a shell holder
        runs as a service of its own to keep each shell until it exits or is killed
        (ADR-0078). A shell is the whole account, so it is off unless asked for.
      '';
    };

    spawnRoots = lib.mkOption {
      type = lib.types.listOf lib.types.str;
      default = [ ];
      example = lib.literalExpression ''[ "''${config.home.homeDirectory}/workspace" ]'';
      description = ''
        Absolute directories a client may start headless sessions in, each itself or
        anything below it (ADR-0034). Empty: spawning is off. Sessions start through the
        user's login shell, so they get a terminal's PATH.
      '';
    };

    claude = lib.mkOption {
      type = lib.types.nullOr lib.types.str;
      default = null;
      example = "/etc/profiles/per-user/me/bin/claude";
      description = "The `claude` spawned sessions run. Null: `claude` as the login shell finds it.";
    };

    profiles = lib.mkOption {
      type = lib.types.attrsOf toml.type;
      default = { };
      example = lib.literalExpression ''
        {
          sandbox = {
            backend = "seatbelt";
            description = "Confined: the working directory, the nix store and git";
            state_dir = "~/.local/state/saarthi/sandbox";
            token_file = "~/.config/saarthi/sandbox-claude-token";
            path = [ "/etc/profiles/per-user/me/bin" ];
          };
          listed = {
            backend = "seatbelt";
            description = "Confined, with GitHub, crates.io and one API alone";
            state_dir = "~/.local/state/saarthi/listed";
            path = [ "/etc/profiles/per-user/me/bin" ];
            network = "allowlist";
            allow = [ "github" "cargo" "api.example.com:443" ];
          };
          offline = {
            backend = "bubblewrap";
            description = "On Linux, with no network at all";
            state_dir = "~/.local/state/saarthi/offline";
            path = [ "/run/current-system/sw/bin" ];
            network = "none";
          };
        }
      '';
      description = ''
        Launch profiles a spawned session may run under, written to the TOML file
        `--profiles` reads (ADR-0038): each a `host`, `seatbelt` (macOS) or `bubblewrap` (Linux)
        backend, with its state directory, the file holding a token from `claude setup-token`,
        `path`, `readonly`, `readwrite` and `denied` paths, `claude_files` linked from
        `~/.claude`, `env`, `network` (`open`, the default, `none`, or
        `allowlist` with the hosts of `allow`; with `audit` these are told and not held) and `nix` (whether the
        Nix daemon is in reach; by default only with an open network). `~/` is the user's home.
        What each backend holds is in the guide, under "Sandboxed sessions". The programs that
        `bubblewrap` needs come with it. Empty: no profiles.
      '';
    };

    services = lib.mkOption {
      type = lib.types.attrsOf (
        lib.types.submodule {
          options = {
            socket = lib.mkOption {
              type = lib.types.str;
              description = "The unix socket the service answers HTTP on; `~/` is the user's home.";
            };
            start = lib.mkOption {
              type = lib.types.listOf lib.types.str;
              default = [ ];
              description = ''
                The command that starts the service when nothing answers on its socket; empty:
                the node never starts it.
              '';
            };
            idle = lib.mkOption {
              type = lib.types.nullOr lib.types.str;
              default = null;
              example = "10m";
              description = ''
                How long a service the node started may go without requests before the node
                stops it (`90s`, `10m`, `1h`); null: never stopped.
              '';
            };
          };
        }
      );
      default = { };
      example = lib.literalExpression ''
        {
          yajna = {
            socket = "~/.local/state/yajna/serve.sock";
            start = [ "yajna" "serve" "--socket" "~/.local/state/yajna/serve.sock" ];
            idle = "10m";
          };
        }
      '';
      description = ''
        Local HTTP services on unix sockets that the owner's clients reach through the hub
        (ADR-0052), written to the TOML file `--services` reads. Sandboxes are denied their
        sockets. Empty: none.
      '';
    };

    claudeHooks = lib.mkOption {
      type = lib.types.bool;
      default = true;
      description = ''
        Add the hooks block of `saarthi-node hooks` to `programs.claude-code.settings`, so
        every session reports to the daemon and its dialogs can be answered from a client.
        Off: merge that block into `~/.claude/settings.json` yourself.
      '';
    };

    extraArgs = lib.mkOption {
      type = lib.types.listOf lib.types.str;
      default = [ ];
      example = [
        "--hold-secs"
        "60"
      ];
      description = "Extra arguments appended to `saarthi-node serve`.";
    };

    logDir = lib.mkOption {
      type = lib.types.str;
      default = "/tmp";
      description = ''
        Directory of the Darwin logs, `<logDir>/saarthi-node.{out,err}.log`. On Linux the
        output goes to the user journal: `journalctl --user -u saarthi-node`.
      '';
    };
  };

  config = lib.mkIf cfg.enable (
    lib.mkMerge [
      {
        home.packages = [ cfg.package ];
        assertions = [
          {
            assertion = (cfg.hub == null) == (cfg.tokenFile == null);
            message = "services.saarthi-node: `hub` and `tokenFile` go together";
          }
          {
            assertion = cfg.hub == null || cfg.identityFile == null;
            message = "services.saarthi-node: `identityFile` is in place of `hub` and `tokenFile`";
          }
          {
            assertion = cfg.hub != null || !cfg.tailnet.enable;
            message = "services.saarthi-node: `tailnet` goes with `hub`; an identity has the tailnet's key in it";
          }
        ];
      }

      (lib.mkIf (cfg.identityFile != null) {
        home.sessionVariables.SAARTHI_IDENTITY_FILE = cfg.identityFile;
      })

      # Every event the daemon handles, an HTTP hook to its endpoint. The 600 s timeout is
      # the default of `saarthi-node hooks` and the one the daemon gives the sessions it
      # spawns, so Claude Code sees one hook, not two (ADR-0037).
      (lib.mkIf cfg.claudeHooks {
        programs.claude-code.settings.hooks =
          lib.genAttrs
            [
              "SessionStart"
              "UserPromptSubmit"
              "PreToolUse"
              "PermissionRequest"
              "PostToolUse"
              "Notification"
              "Stop"
              "StopFailure"
              "SubagentStop"
              "SessionEnd"
            ]
            (_: [
              {
                hooks = [
                  {
                    type = "http";
                    url = "http://${cfg.hookAddr}/hook";
                    timeout = 600;
                  }
                ];
              }
            ]);
      })

      (lib.mkIf pkgs.stdenv.hostPlatform.isDarwin {
        launchd.agents.saarthi-node = {
          enable = true;
          config = {
            ProgramArguments = [
              "${pkgs.bash}/bin/bash"
              "-c"
              cmdline
            ];
            KeepAlive = true;
            RunAtLoad = true;
            StandardErrorPath = "${cfg.logDir}/saarthi-node.err.log";
            StandardOutPath = "${cfg.logDir}/saarthi-node.out.log";
          };
        };
      })

      # The shell holder (ADR-0078): a service of its own, so the shells it keeps outlive the
      # node's restarts. It runs saarthi from the home profile, not the store, so an upgrade
      # leaves its unit unchanged and home-manager does not restart it, which would end
      # every shell; it takes the new build when it next starts.
      (lib.mkIf (cfg.terminal && pkgs.stdenv.hostPlatform.isDarwin) {
        launchd.agents.saarthi-shells = {
          enable = true;
          config = {
            ProgramArguments = [
              holder
              "shells"
              "serve"
            ];
            KeepAlive = true;
            RunAtLoad = true;
            StandardErrorPath = "${cfg.logDir}/saarthi-shells.err.log";
            StandardOutPath = "${cfg.logDir}/saarthi-shells.out.log";
          };
        };
      })

      (lib.mkIf (cfg.terminal && pkgs.stdenv.hostPlatform.isLinux) {
        systemd.user.services.saarthi-shells = {
          Unit.Description = "saarthi shell holder";
          Service = {
            ExecStart = "${holder} shells serve";
            Restart = "on-failure";
            RestartSec = 5;
          };
          Install.WantedBy = [ "default.target" ];
        };
      })

      (lib.mkIf pkgs.stdenv.hostPlatform.isLinux {
        systemd.user.services.saarthi-node = {
          Unit.Description = "saarthi node daemon";
          Service = {
            ExecStart = "${pkgs.bash}/bin/bash -c ${lib.escapeShellArg cmdline}";
            Restart = "on-failure";
            RestartSec = 5;
          };
          Install.WantedBy = [ "default.target" ];
        };
      })
    ]
  );
}
