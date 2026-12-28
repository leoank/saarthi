# The saarthi hub as a NixOS module (ADR-0041).
#
# The hub records every node's sessions, events and health over one gRPC stream per node,
# and relays a client's decisions back. Nodes and clients (the app, `saarthi ctl`) connect
# to it, each by a secret of its own: it joins by an invite (ADR-0109), the first made on this
# machine by `saarthi-hub invite`, or has a token from a file or the admin page (ADR-0082).
# Keep the files, and the key that accounts added there are sealed under, in a secrets manager
# (agenix, sops-nix) readable by the service user. The SQLite database under `dataDir` is
# the hub's record: put it on storage that survives reprovisioning.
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
  cfg = config.services.saarthi-hub;
  portOf = address: lib.toInt (lib.last (lib.splitString ":" address));
  port = portOf cfg.listen;
  admin = cfg.admin;
in
{
  # Its name until 0.29.
  imports = [
    (lib.mkRenamedOptionModule
      [ "services" "saarthi-hub" "claudeTokensFile" ]
      [ "services" "saarthi-hub" "accountsFile" ]
    )
  ];

  options.services.saarthi-hub = {
    enable = lib.mkEnableOption "the saarthi hub";

    package = lib.mkOption {
      type = lib.types.package;
      default = self.packages.${pkgs.stdenv.hostPlatform.system}.saarthi-hub;
      defaultText = lib.literalExpression "saarthi.packages.\${system}.saarthi-hub";
      description = "The saarthi-hub package to run.";
    };

    listen = lib.mkOption {
      type = lib.types.str;
      default = "0.0.0.0:7700";
      example = "100.64.0.1:7700";
      description = ''
        Address nodes and clients connect to. Keep the port off the public internet: leave
        `openFirewall` false and reach it over a private network such as a tailnet, or
        bind that network's address.
      '';
    };

    dataDir = lib.mkOption {
      type = lib.types.str;
      default = "/var/lib/saarthi-hub";
      example = "/srv/saarthi";
      description = "Directory of the SQLite database, `hub.db`, created on first start.";
    };

    tailnets = lib.mkOption {
      type = lib.types.attrsOf (
        lib.types.submodule {
          options.authKeyFile = lib.mkOption {
            type = lib.types.nullOr lib.types.path;
            default = null;
            example = "/run/agenix/saarthiHubTailnetKey";
            description = ''
              File holding a pre-approved auth key, readable by the service user; used
              for the first join and when the tailnet has logged the identity out.
              Null: the state must exist already.
            '';
          };
        }
      );
      default = { };
      example = lib.literalExpression ''{ home.authKeyFile = "/run/agenix/saarthiHubTailnetKey"; }'';
      description = ''
        Tailnets the hub also serves on through identities of its own, embedded tsnet
        (ADR-0048), by a name of your choosing. Each keeps its state in
        `<dataDir>/tailnet/<name>`; nodes and clients on that tailnet reach the hub as
        `http://<tailnetHostname>:<tailnetPort>`. `listen` keeps serving the host's own
        network beside them.
      '';
    };

    tailnetHostname = lib.mkOption {
      type = lib.types.str;
      default = "saarthi-hub";
      description = "The hub's machine name on every tailnet in `tailnets`.";
    };

    tailnetPort = lib.mkOption {
      type = lib.types.port;
      default = 7700;
      description = "The port the hub serves on each tailnet in `tailnets`.";
    };

    nodeTokensFile = lib.mkOption {
      type = lib.types.nullOr lib.types.path;
      default = null;
      description = ''
        File of `<node name> <token>` lines, readable by the service user. Null: machines
        join by invites alone.
      '';
    };

    clientTokensFile = lib.mkOption {
      type = lib.types.nullOr lib.types.path;
      default = null;
      description = ''
        File of `<client name> <token>` lines, readable by the service user. Null: clients
        join by invites alone. The first is made on this machine:
        `sudo -u saarthi-hub saarthi-hub invite client`.
      '';
    };

    address = lib.mkOption {
      type = lib.types.nullOr lib.types.str;
      default = null;
      example = "http://saarthi-hub:7700";
      description = ''
        Where nodes and clients reach this hub, as its invites say it. Null: its name on the
        tailnet it serves on, or `listen` when that is an address of one machine. With neither,
        as when `listen` is as it comes, no invite can be made that does not say it.
      '';
    };

    inviteAuthKeyFile = lib.mkOption {
      type = lib.types.nullOr lib.types.path;
      default = null;
      example = "/run/agenix/saarthiInviteTailnetKey";
      description = ''
        File with a tailnet's auth key that an invite carries when whoever makes it asks for
        that, readable by the service user. The key outlives the invite, so give one whose
        tag reaches the hub's port and nothing else.
      '';
    };

    owner = lib.mkOption {
      type = lib.types.nullOr (lib.types.strMatching "[A-Za-z0-9_-]+");
      default = null;
      example = "maya";
      description = ''
        What the hub's first person is called, who is its admin. Null: as they are called
        already, `owner` on a new hub. Another name is written into all that is theirs at
        the next start.
      '';
    };

    policiesFile = lib.mkOption {
      type = lib.types.nullOr lib.types.path;
      default = null;
      example = "/etc/saarthi/policies.cedar";
      description = ''
        Cedar policies the hub decides by (ADR-0081), in place of its built-in defaults:
        read at start and again whenever the file changes. Policies stored from a client
        (`saarthi ctl set-policy`) apply on top of these.
      '';
    };

    accountsFile = lib.mkOption {
      type = lib.types.nullOr lib.types.path;
      default = null;
      example = "/run/agenix/saarthiAccounts";
      description = ''
        File of `<name> <token>` lines, or `<name> <server> <key>` for one of `modelServers`:
        `claude setup-token` tokens that spawned sessions
        may run under, chosen per session or by a node's default (ADR-0039). Readable by the
        service user; read at start, so a changed file takes a restart. Null: sessions run
        under each node's own login.
      '';
    };

    modelServers = lib.mkOption {
      inherit (pkgs.formats.toml { }) type;
      default = { };
      example = lib.literalExpression ''
        {
          qwen = {
            address = "http://127.0.0.1:8767/v1";
            models.qwen4-35b-a3b = {
              context = 1048576;
              output = 32768;
              efforts = { off = "none"; low = "low"; high = "high"; };
            };
          };
        }
      '';
      description = ''
        Servers of your own that speak OpenAI's completions, as vLLM does (ADR-0108), each a
        provider of accounts for sessions of Pi: where one is, as this machine reaches it, and
        its models. This is world-readable in the store and holds no key: that is the account's,
        in `accountsFile` or added on the admin page, and is sent to this address alone.
      '';
    };

    secretsKeyFile = lib.mkOption {
      type = lib.types.nullOr lib.types.path;
      default = null;
      example = "/run/agenix/saarthiHubSecretsKey";
      description = ''
        File holding the 32-byte key (64 hex digits, `openssl rand -hex 32`) that Claude
        tokens added from the admin page are encrypted under (ADR-0082). Readable by the
        service user. Null: the page adds no accounts, and those added before are left
        out. Losing it loses them, not those in `accountsFile`.
      '';
    };

    admin = {
      listen = lib.mkOption {
        type = lib.types.nullOr lib.types.str;
        default = null;
        example = "0.0.0.0:7701";
        description = ''
          Where the hub serves its admin page (ADR-0082): people signed in with passkeys
          watch who uses the hub and manage people, tokens, Claude accounts and policies.
          Null: no admin page. Needs `admin.origin`.
        '';
      };
      origin = lib.mkOption {
        type = lib.types.nullOr lib.types.str;
        default = null;
        example = "https://hub.example.ts.net:7701";
        description = ''
          The admin page's address as the browser opens it, `https://<name>[:port]`, or
          `http://localhost[:port]` to try it on the hub's own machine. Passkeys are tied to
          the name: keep it once people have registered theirs. An HTTPS origin needs
          `admin.certFile` and `admin.keyFile`.
        '';
      };
      certFile = lib.mkOption {
        type = lib.types.nullOr lib.types.path;
        default = null;
        example = "/var/lib/saarthi-hub/admin.crt";
        description = ''
          The admin page's certificate chain, PEM, for `admin.origin`'s name and trusted by
          the browsers that open it (from the tailnet, `tailscale cert`, or a CA of your
          own). Readable by the service user; the hub reads it again every hour, so a
          renewal needs no restart.
        '';
      };
      keyFile = lib.mkOption {
        type = lib.types.nullOr lib.types.path;
        default = null;
        example = "/var/lib/saarthi-hub/admin.key";
        description = "The certificate's private key, PEM, readable by the service user.";
      };
      openFirewall = lib.mkOption {
        type = lib.types.bool;
        default = false;
        description = ''
          Open `admin.listen`'s port in the host firewall. Prefer opening it on the private
          network's interface only, as `networking.firewall.interfaces.tailscale0`.
        '';
      };
    };

    usageProbeNode = lib.mkOption {
      type = lib.types.nullOr lib.types.str;
      default = null;
      example = "ghost001";
      description = ''
        The node that runs usage probes: one throwaway Haiku turn under each account
        about every `usageProbeMinutes`, so every account's usage stays fresh (ADR-0043).
        It must allow headless sessions (`spawnRoots`). Null: an account's usage comes only
        from the sessions that run under its token.
      '';
    };

    usageProbeMinutes = lib.mkOption {
      type = lib.types.ints.positive;
      default = 30;
      description = "Minutes between an account's usage probes, each wait drawn within 15% of it.";
    };

    ntfy = lib.mkOption {
      type = lib.types.nullOr lib.types.str;
      default = null;
      example = "http://127.0.0.1:2586/saarthi";
      description = ''
        An ntfy topic URL the hub posts to when a session waits on a person or finishes a
        turn. Registered UnifiedPush endpoints are notified regardless. Null: no topic.
      '';
    };

    retainDays = lib.mkOption {
      type = lib.types.nullOr lib.types.ints.positive;
      default = null;
      example = 365;
      description = ''
        Drop the transcripts of sessions that ended more than this many days ago, keeping
        their titles, first prompts and totals (ADR-0065). Null keeps everything.
      '';
    };

    noNotify = lib.mkOption {
      type = lib.types.listOf (
        lib.types.enum [
          "permission"
          "question"
          "turn"
          "ended"
          "usage"
          "sharing"
          "token"
        ]
      );
      default = [ ];
      description = "Notification kinds not to send (ADR-0029, ADR-0032); `token` is the reminder that an account's token expires, `sharing` that an account is shared with somebody.";
    };

    extraArgs = lib.mkOption {
      type = lib.types.listOf lib.types.str;
      default = [ ];
      description = "Extra arguments appended to `saarthi-hub`.";
    };

    user = lib.mkOption {
      type = lib.types.str;
      default = "saarthi-hub";
      description = "System user the hub runs as; it owns the data directory.";
    };

    group = lib.mkOption {
      type = lib.types.str;
      default = "saarthi-hub";
      description = "Primary group of the service user.";
    };

    openFirewall = lib.mkOption {
      type = lib.types.bool;
      default = false;
      description = "Open `listen`'s port in the host firewall.";
    };
  };

  config = lib.mkIf cfg.enable {
    assertions = [
      {
        assertion = admin.listen == null || admin.origin != null;
        message = "services.saarthi-hub.admin.listen needs admin.origin, the address the browser opens.";
      }
      {
        assertion = (admin.certFile == null) == (admin.keyFile == null);
        message = "services.saarthi-hub.admin.certFile and admin.keyFile come together.";
      }
      {
        assertion = admin.origin == null || !(lib.hasPrefix "https://" admin.origin) || admin.certFile != null;
        message = "services.saarthi-hub.admin.origin is HTTPS: give the page its certificate with admin.certFile and admin.keyFile.";
      }
    ];

    # `saarthi-hub invite`, by which the first client joins.
    environment.systemPackages = [ cfg.package ];

    users.users.${cfg.user} = {
      isSystemUser = true;
      group = cfg.group;
      home = cfg.dataDir;
      description = "saarthi hub service user";
    };
    users.groups.${cfg.group} = { };

    systemd.tmpfiles.rules = [ "d ${cfg.dataDir} 0750 ${cfg.user} ${cfg.group} - -" ];

    systemd.services.saarthi-hub = {
      description = "saarthi hub: records nodes' sessions, events and health, relays decisions";
      wantedBy = [ "multi-user.target" ];
      after = [ "network-online.target" ];
      wants = [ "network-online.target" ];
      # Restarted once the rest of a switch is done, and not stopped before it: it would be away for as long as that takes.
      stopIfChanged = false;
      serviceConfig = {
        ExecStart = lib.escapeShellArgs (
          [
            (lib.getExe cfg.package)
            "--listen"
            cfg.listen
            "--db"
            "${cfg.dataDir}/hub.db"
          ]
          ++ lib.optionals (cfg.nodeTokensFile != null) [
            "--node-tokens"
            (toString cfg.nodeTokensFile)
          ]
          ++ lib.optionals (cfg.clientTokensFile != null) [
            "--client-tokens"
            (toString cfg.clientTokensFile)
          ]
          ++ lib.optionals (cfg.address != null) [
            "--address"
            cfg.address
          ]
          ++ lib.optionals (cfg.inviteAuthKeyFile != null) [
            "--invite-authkey-file"
            (toString cfg.inviteAuthKeyFile)
          ]
          ++ lib.optionals (cfg.owner != null) [
            "--owner"
            cfg.owner
          ]
          ++ lib.optionals (cfg.policiesFile != null) [
            "--policies"
            (toString cfg.policiesFile)
          ]
          ++ lib.optionals (cfg.accountsFile != null) [
            "--accounts"
            (toString cfg.accountsFile)
          ]
          ++ lib.optionals (cfg.modelServers != { }) [
            "--model-servers"
            "${(pkgs.formats.toml { }).generate "saarthi-model-servers.toml" cfg.modelServers}"
          ]
          ++ lib.optionals (cfg.secretsKeyFile != null) [
            "--secrets-key-file"
            (toString cfg.secretsKeyFile)
          ]
          ++ lib.optionals (admin.listen != null) [
            "--admin-listen"
            admin.listen
          ]
          ++ lib.optionals (admin.origin != null) [
            "--admin-origin"
            admin.origin
          ]
          ++ lib.optionals (admin.certFile != null) [
            "--admin-cert"
            (toString admin.certFile)
            "--admin-key"
            (toString admin.keyFile)
          ]
          ++ lib.optionals (cfg.usageProbeNode != null) [
            "--usage-probe-node"
            cfg.usageProbeNode
            "--usage-probe-minutes"
            (toString cfg.usageProbeMinutes)
          ]
          ++ lib.optionals (cfg.ntfy != null) [
            "--ntfy"
            cfg.ntfy
          ]
          ++ lib.concatMap (k: [
            "--no-notify"
            k
          ]) cfg.noNotify
          ++ lib.optionals (cfg.retainDays != null) [
            "--retain-days"
            (toString cfg.retainDays)
          ]
          ++ lib.optionals (cfg.tailnets != { }) [
            "--tailnet-hostname"
            cfg.tailnetHostname
            "--tailnet-port"
            (toString cfg.tailnetPort)
          ]
          ++ lib.concatLists (
            lib.mapAttrsToList (name: t: [
              "--tailnet"
              (if t.authKeyFile == null then name else "${name}=${toString t.authKeyFile}")
            ]) cfg.tailnets
          )
          ++ cfg.extraArgs
        );
        User = cfg.user;
        Group = cfg.group;
        Restart = "on-failure";
        RestartSec = 5;
        # The hub needs a TCP listener, its data directory and the token files, and resolves
        # api.anthropic.com for the Claude API requests it relays (ADR-0051), through nscd's
        # unix socket on NixOS; an embedded tailnet also hands connections over unix socket
        # pairs and watches the host's interfaces over netlink.
        NoNewPrivileges = true;
        ProtectSystem = "strict";
        ProtectHome = true;
        ReadWritePaths = [ cfg.dataDir ];
        PrivateTmp = true;
        PrivateDevices = true;
        ProtectKernelTunables = true;
        ProtectKernelModules = true;
        ProtectControlGroups = true;
        RestrictAddressFamilies = [
          "AF_INET"
          "AF_INET6"
          "AF_UNIX"
        ]
        ++ lib.optionals (cfg.tailnets != { }) [ "AF_NETLINK" ];
        RestrictNamespaces = true;
        LockPersonality = true;
      };
    };

    networking.firewall.allowedTCPPorts =
      lib.optional cfg.openFirewall port
      ++ lib.optional (admin.openFirewall && admin.listen != null) (portOf admin.listen);
  };
}
