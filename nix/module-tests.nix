# Evaluation tests of the hub and node modules, run as `checks.modules`. The hub is
# evaluated in a real NixOS system; the node against stubs of the four home-manager
# options it sets, so the flake needs no home-manager input. Both platforms of the node
# are evaluated wherever the check runs. A failing test fails evaluation and names itself.
{
  pkgs,
  lib,
  nixpkgs,
  self,
}:
let
  fake = name: pkgs.writeShellScriptBin name "exit 0";

  # ---- hub ----
  hub =
    extra:
    (nixpkgs.lib.nixosSystem {
      system = "x86_64-linux";
      modules = [
        self.nixosModules.saarthi-hub
        {
          system.stateVersion = "26.05";
          boot.loader.grub.enable = false;
          fileSystems."/" = {
            device = "none";
            fsType = "tmpfs";
          };
          services.saarthi-hub = {
            enable = true;
            package = fake "saarthi-hub";
            nodeTokensFile = "/run/agenix/n";
            clientTokensFile = "/run/agenix/c";
          }
          // extra;
        }
      ];
    }).config;
  hubBase = hub { };
  hubFull = hub {
    ntfy = "http://127.0.0.1:2586/saarthi";
    claudeTokensFile = "/run/agenix/k"; # its name until 0.29
    usageProbeNode = "ghost001";
    noNotify = [ "turn" ];
    retainDays = 365;
    dataDir = "/srv/saarthi";
    openFirewall = true;
    extraArgs = [ "--x" ];
  };
  hubInvites = hub {
    nodeTokensFile = null;
    clientTokensFile = null;
    address = "http://hub:7700";
    owner = "maya";
    inviteAuthKeyFile = "/run/agenix/i";
  };
  hubTailnet = hub {
    tailnets = {
      home.authKeyFile = "/run/agenix/h";
      work = { };
    };
  };
  hubAdmin = hub {
    policiesFile = "/etc/saarthi/policies.cedar";
    modelServers.qwen = {
      address = "http://127.0.0.1:8767/v1";
      models.m = {
        context = 1;
        output = 1;
      };
    };
    secretsKeyFile = "/run/agenix/s";
    admin = {
      listen = "0.0.0.0:7701";
      origin = "https://hub.example.ts.net:7701";
      certFile = "/var/lib/saarthi-hub/admin.crt";
      keyFile = "/var/lib/saarthi-hub/admin.key";
      openFirewall = true;
    };
  };
  exec = c: c.systemd.services.saarthi-hub.serviceConfig.ExecStart;
  # The messages of the assertions a configuration fails.
  failed = c: map (a: a.message) (lib.filter (a: !a.assertion) c.assertions);

  hubTests = {
    test-hub-by-invites-alone = {
      expr =
        let
          e = exec hubInvites;
        in
        {
          tokens = lib.hasInfix "-tokens" e;
          address = lib.hasInfix "--address http://hub:7700" e;
          key = lib.hasInfix "--invite-authkey-file /run/agenix/i" e;
          # The first client is invited by it, from a shell on the hub's machine.
          atHand = lib.any (p: p.name == "saarthi-hub") hubInvites.environment.systemPackages;
          owner = lib.hasInfix "--owner maya" e;
          none = lib.hasInfix "--address" (exec hubBase) || lib.hasInfix "--owner" (exec hubBase);
        };
      expected = {
        tokens = false;
        address = true;
        key = true;
        atHand = true;
        owner = true;
        none = false;
      };
    };
    test-hub-defaults = {
      expr =
        let
          s = hubBase.systemd.services.saarthi-hub;
          e = exec hubBase;
        in
        {
          wantedBy = s.wantedBy;
          user = s.serviceConfig.User;
          db = lib.hasInfix "--db /var/lib/saarthi-hub/hub.db" e;
          tokens = lib.hasInfix "--node-tokens /run/agenix/n --client-tokens /run/agenix/c" e;
          noNtfy = !(lib.hasInfix "--ntfy" e);
          noAccounts = !(lib.hasInfix "--accounts" e);
          noProbes = !(lib.hasInfix "--usage-probe" e);
          systemUser = hubBase.users.users.saarthi-hub.isSystemUser;
          rw = s.serviceConfig.ReadWritePaths;
          firewallClosed = !(builtins.elem 7700 hubBase.networking.firewall.allowedTCPPorts);
          # Away for its own restart, and not for a whole switch.
          stops = s.stopIfChanged;
          noTailnet = !(lib.hasInfix "--tailnet" e);
          families = s.serviceConfig.RestrictAddressFamilies;
        };
      expected = {
        wantedBy = [ "multi-user.target" ];
        user = "saarthi-hub";
        db = true;
        tokens = true;
        noNtfy = true;
        noAccounts = true;
        noProbes = true;
        systemUser = true;
        rw = [ "/var/lib/saarthi-hub" ];
        firewallClosed = true;
        stops = false;
        noTailnet = true;
        families = [
          "AF_INET"
          "AF_INET6"
          "AF_UNIX"
        ];
      };
    };
    test-hub-tailnets = {
      expr = {
        flags = lib.hasSuffix "--tailnet-hostname saarthi-hub --tailnet-port 7700 --tailnet 'home=/run/agenix/h' --tailnet work" (exec hubTailnet);
        families = hubTailnet.systemd.services.saarthi-hub.serviceConfig.RestrictAddressFamilies;
      };
      expected = {
        flags = true;
        families = [
          "AF_INET"
          "AF_INET6"
          "AF_UNIX"
          "AF_NETLINK"
        ];
      };
    };
    test-hub-admin = {
      expr =
        let
          e = exec hubAdmin;
        in
        {
          flags = lib.hasInfix "saarthi-model-servers.toml" e && lib.hasInfix "--policies /etc/saarthi/policies.cedar" e
            && lib.hasInfix "--secrets-key-file /run/agenix/s --admin-listen 0.0.0.0:7701 --admin-origin https://hub.example.ts.net:7701 --admin-cert /var/lib/saarthi-hub/admin.crt --admin-key /var/lib/saarthi-hub/admin.key" e;
          ports = hubAdmin.networking.firewall.allowedTCPPorts;
          ok = failed hubAdmin;
          none = !(lib.hasInfix "--admin" (exec hubBase)) && !(lib.hasInfix "--secrets-key-file" (exec hubBase));
        };
      expected = {
        flags = true;
        ports = [ 7701 ];
        ok = [ ];
        none = true;
      };
    };
    test-hub-admin-checks = {
      expr = {
        noOrigin = failed (hub { admin.listen = "0.0.0.0:7701"; });
        halfTls = failed (hub {
          admin = {
            listen = "127.0.0.1:7701";
            origin = "http://localhost:7701";
            certFile = "/c";
          };
        });
        httpsNoCert = failed (hub {
          admin = {
            listen = "0.0.0.0:7701";
            origin = "https://hub.example.ts.net:7701";
          };
        });
        localhost = failed (hub {
          admin = {
            listen = "127.0.0.1:7701";
            origin = "http://localhost:7701";
          };
        });
      };
      expected = {
        noOrigin = [ "services.saarthi-hub.admin.listen needs admin.origin, the address the browser opens." ];
        halfTls = [ "services.saarthi-hub.admin.certFile and admin.keyFile come together." ];
        httpsNoCert = [ "services.saarthi-hub.admin.origin is HTTPS: give the page its certificate with admin.certFile and admin.keyFile." ];
        localhost = [ ];
      };
    };
    test-hub-options = {
      expr =
        let
          e = exec hubFull;
        in
        {
          tail = lib.hasSuffix "--accounts /run/agenix/k --usage-probe-node ghost001 --usage-probe-minutes 30 --ntfy http://127.0.0.1:2586/saarthi --no-notify turn --retain-days 365 --x" e;
          db = lib.hasInfix "--db /srv/saarthi/hub.db" e;
          port = builtins.elem 7700 hubFull.networking.firewall.allowedTCPPorts;
        };
      expected = {
        tail = true;
        db = true;
        port = true;
      };
    };
  };

  # ---- node ----
  stubHm =
    { lib, ... }:
    let
      anything = lib.mkOption {
        type = lib.types.attrsOf lib.types.anything;
        default = { };
      };
    in
    {
      options = {
        home.packages = lib.mkOption {
          type = lib.types.listOf lib.types.package;
          default = [ ];
        };
        home.sessionVariables = anything;
        assertions = lib.mkOption {
          type = lib.types.listOf lib.types.raw;
          default = [ ];
        };
        home.homeDirectory = lib.mkOption {
          type = lib.types.str;
          default = "/home/u";
        };
        home.activation = anything;
        home.profileDirectory = lib.mkOption {
          type = lib.types.str;
          default = "/home/u/.nix-profile";
        };
        programs.claude-code.settings = anything;
        launchd.agents = anything;
        systemd.user.services = anything;
      };
    };
  node =
    system: extra:
    let
      p = import nixpkgs { inherit system; };
      # The package's two binaries: the client and the node daemon.
      pkg = p.symlinkJoin {
        name = "saarthi";
        paths = [
          (p.writeShellScriptBin "saarthi" "exit 0")
          (p.writeShellScriptBin "saarthi-node" "exit 0")
        ];
      };
    in
    {
      bin = "${pkg}/bin/saarthi-node";
      inherit pkg;
      config =
        (lib.evalModules {
          modules = [
            stubHm
            self.homeModules.saarthi-node
            {
              _module.args.pkgs = p;
              services.saarthi-node = {
                enable = true;
                package = pkg;
                hub = "http://hub:7700";
                tokenFile = "/run/agenix/t";
              }
              // extra;
            }
          ];
        }).config;
    };
  line =
    n:
    let
      c = n.config;
    in
    if c.launchd.agents ? saarthi-node then
      lib.last c.launchd.agents.saarthi-node.config.ProgramArguments
    else
      c.systemd.user.services.saarthi-node.Service.ExecStart;
  cmd = bin: "${bin} serve --hub http://hub:7700 --token-file /run/agenix/t --hook-addr 127.0.0.1:7777";
  full = {
    name = "rogue";
    ignoreCwd = [ "*/target/live-work-*" ];
    claudeUsage = true;
    keepAwake = true;
    terminal = true;
    spawnRoots = [
      "/home/u/a"
      "/home/u/b"
    ];
    claude = "/opt/claude";
    pi = "/opt/pi";
    codex = "/opt/codex";
    profiles.sandbox.backend = "seatbelt";
    services.notes = {
      socket = "~/notes.sock";
      idle = "10m";
    };
    tailnet = {
      enable = true;
      authKeyFile = "/run/agenix/tk";
    };
    extraArgs = [
      "--hold-secs"
      "60"
    ];
  };

  nodeTests = lib.concatMapAttrs (
    tag: system:
    let
      base = node system { };
      rich = node system full;
      isDarwin = lib.hasSuffix "darwin" system;
      l = line rich;
    in
    {
      "test-node-${tag}-service" = {
        expr =
          if isDarwin then
            let
              a = base.config.launchd.agents.saarthi-node;
            in
            {
              on = a.enable;
              cmd = line base == cmd base.bin;
              keep = a.config.KeepAlive;
              # Not where every user reads them, and made for this one alone.
              log = a.config.StandardErrorPath;
              made = lib.hasInfix "mkdir -p -m 700 /home/u/Library/Logs/saarthi" base.config.home.activation.saarthiLogs.data;
              linux = base.config.systemd.user.services ? saarthi-node;
            }
          else
            let
              s = base.config.systemd.user.services.saarthi-node;
            in
            {
              on = s.Service.Restart == "on-failure";
              cmd = lib.hasSuffix (lib.escapeShellArg (cmd base.bin)) s.Service.ExecStart;
              keep = s.Install.WantedBy == [ "default.target" ];
              darwin = base.config.launchd.agents ? saarthi-node;
            };
        expected = {
          on = true;
          cmd = true;
          keep = true;
        }
        // (
          if isDarwin then
            {
              linux = false;
              log = "/home/u/Library/Logs/saarthi/saarthi-node.err.log";
              made = true;
            }
          else
            { darwin = false; }
        );
      };
      "test-node-${tag}-flags" = {
        expr = {
          off = builtins.any (f: lib.hasInfix f (line base)) [
            "--spawn-root"
            "--claude "
            "--pi "
            "--codex "
            "--profiles"
            "--services"
            "--tailnet"
            "--terminal"
          ];
          name = lib.hasInfix "--name rogue" l;
          tailnet = lib.hasInfix "--claude /opt/claude --pi /opt/pi --codex /opt/codex --tailnet --tailnet-authkey-file /run/agenix/tk --profiles" l;
          ignore = lib.hasInfix "--ignore-cwd" l && lib.hasInfix "live-work-" l;
          usage = lib.hasInfix "--claude-usage --keep-awake --terminal --spawn-root /home/u/a --spawn-root /home/u/b --claude /opt/claude" l;
          profiles =
            builtins.match ".*--profiles /nix/store/[a-z0-9]+-saarthi-profiles\\.toml --services /nix/store/[a-z0-9]+-saarthi-services\\.toml --hold-secs 60.*" l != null;
          onPath = rich.config.home.packages == [ rich.pkg ];
        };
        expected = {
          off = false;
          name = true;
          tailnet = true;
          ignore = true;
          usage = true;
          profiles = true;
          onPath = true;
        };
      };
    }
  ) {
    darwin = "aarch64-darwin";
    linux = "x86_64-linux";
  };

  # Who the machine is: by a token, by one secret, or by `saarthi join` (ADR-0109).
  nodeIdentity =
    let
      of = extra: node "x86_64-linux" extra;
      alone = {
        hub = null;
        tokenFile = null;
      };
      secret = alone // {
        identityFile = "/run/agenix/id";
      };
      wrong = extra: map (a: a.message) (lib.filter (a: !a.assertion) (of extra).config.assertions);
      serves = extra: lib.hasInfix "serve ${extra}" (line (of (if lib.hasPrefix "--id" extra then secret else alone)));
      vars = extra: (of extra).config.home.sessionVariables;
    in
    {
      test-node-identity = {
        expr = {
          joined = serves "--hook-addr";
          file = serves "--identity-file /run/agenix/id --hook-addr";
          env = [
            (vars secret)
            (vars { })
          ];
          right = wrong { } ++ wrong alone ++ wrong secret;
          wrong = map (e: lib.length (wrong e)) [
            { hub = null; }
            { identityFile = "/run/agenix/id"; }
            (secret // { tailnet.enable = true; })
          ];
        };
        expected = {
          joined = true;
          file = true;
          env = [
            { SAARTHI_IDENTITY_FILE = "/run/agenix/id"; }
            { }
          ];
          right = [ ];
          wrong = [
            1
            1
            1
          ];
        };
      };
    };

  # The shell holder runs as a service of its own with a terminal (ADR-0078), from the home
  # profile, and not at all without one.
  nodeShells = lib.mapAttrs' (
    tag: system:
    let
      on = (node system { terminal = true; }).config;
      off = (node system { }).config;
      darwin = tag == "darwin";
      cmd =
        if darwin then
          lib.concatStringsSep " " on.launchd.agents.saarthi-shells.config.ProgramArguments
        else
          on.systemd.user.services.saarthi-shells.Service.ExecStart;
    in
    lib.nameValuePair "test-node-${tag}-shells" {
      expr = {
        inherit cmd;
        off = if darwin then off.launchd.agents ? saarthi-shells else off.systemd.user.services ? saarthi-shells;
      };
      expected = {
        cmd = "/home/u/.nix-profile/bin/saarthi-node shells serve";
        off = false;
      };
    }
  ) {
    darwin = "aarch64-darwin";
    linux = "x86_64-linux";
  };

  # What a sandbox on Linux is made with comes along only where a profile asks for one.
  nodeBoxes =
    let
      of = profiles: line (node "x86_64-linux" { inherit profiles; });
      has = l: map (p: lib.hasInfix "-${p}-" l) [ "bubblewrap" "passt" "curl" ];
    in
    {
      test-node-boxes = {
        expr = {
          boxed = has (of { box.backend = "bubblewrap"; });
          host = has (of { plain.backend = "host"; });
        };
        expected = {
          boxed = [ true true true ];
          host = [ false false false ];
        };
      };
    };

  # The options of a profile are the fields that the node reads, and what it would refuse at a start is refused before.
  nodeProfiles =
    let
      of = system: profiles: (node system { inherit profiles; }).config;
      why = system: p: map (a: lib.last (lib.splitString "one: " a.message)) (
        lib.filter (a: !a.assertion) (of system { one = p; }).assertions
      );
      rust = builtins.readFile ../crates/node/src/containment/mod.rs;
      body = lib.head (lib.splitString "\n}" (lib.last (lib.splitString "pub struct Profile {" rust)));
      field = line: builtins.match "    pub ([a-z_]+): .*" line;
      fields = map lib.head (lib.filter (f: f != null) (map field (lib.splitString "\n" body)));
      sandbox = {
        backend = "bubblewrap";
        state_dir = "~/box";
      };
      linux = why "x86_64-linux";
    in
    {
      test-node-profile-options = {
        expr = lib.attrNames (removeAttrs (of "x86_64-linux" { one = sandbox; }).services.saarthi-node.profiles.one [ "_module" ]);
        expected = lib.sort (a: b: a < b) (lib.remove "name" fields);
      };
      test-node-profiles-that-could-not-run = {
        expr = {
          right = linux sandbox ++ linux { backend = "host"; env.A = "b"; } ++ linux (sandbox // { network = "allowlist"; audit = true; });
          mac = why "aarch64-darwin" (sandbox // { backend = "seatbelt"; });
          system = linux (sandbox // { backend = "seatbelt"; }) ++ why "aarch64-darwin" sandbox;
          state = linux { backend = "bubblewrap"; };
          host = linux { backend = "host"; network = "none"; };
          list = linux (sandbox // { allow = [ "github" ]; });
          two = lib.length (lib.filter (a: !a.assertion) (of "x86_64-linux" { a = sandbox; b = sandbox; }).assertions);
        };
        expected = {
          right = [ ];
          mac = [ ];
          system = [
            "seatbelt is macOS's: on Linux it is bubblewrap"
            "bubblewrap is Linux's: on macOS it is seatbelt"
          ];
          state = [ "a sandbox needs state_dir" ];
          host = [ "network and nix need a sandbox" ];
          list = [ "allow and audit belong to network = \"allowlist\"" ];
          two = 2;
        };
      };
    };
  # What is written of a profile, on the machine that this runs on.
  written = line (node pkgs.stdenv.hostPlatform.system {
    profiles.one = {
      backend = "host";
      path = [ "~/bin" ];
      env.INDEX = "https://pypi.example/simple/";
    };
  });

  nodeHooks =
    let
      h = (node "x86_64-linux" { }).config.programs.claude-code.settings.hooks;
      off = (node "x86_64-linux" { claudeHooks = false; }).config.programs.claude-code.settings;
    in
    {
      test-node-hooks = {
        expr = {
          events = builtins.attrNames h;
          stop = h.Stop;
          off = off ? hooks;
        };
        expected = {
          events = [
            "Notification"
            "PermissionRequest"
            "PostToolUse"
            "PreToolUse"
            "SessionEnd"
            "SessionStart"
            "Stop"
            "StopFailure"
            "SubagentStop"
            "UserPromptSubmit"
          ];
          stop = [
            {
              hooks = [
                {
                  type = "http";
                  url = "http://127.0.0.1:7777/hook";
                  timeout = 600;
                }
              ];
            }
          ];
          off = false;
        };
      };
    };

  failures = lib.runTests (hubTests // nodeTests // nodeShells // nodeIdentity // nodeBoxes // nodeProfiles // nodeHooks);
in
if failures == [ ] then
  pkgs.runCommand "saarthi-modules" { inherit written; } ''
    file=$(grep -o '/nix/store/[^ ]*-saarthi-profiles.toml' <<< "$written")
    printf '%s\n' '[profiles.one]' 'backend = "host"' 'path = ["~/bin"]' "" '[profiles.one.env]' \
      'INDEX = "https://pypi.example/simple/"' | diff - "$file"
    touch $out
  ''
else
  throw "module tests failed: ${builtins.toJSON failures}"
