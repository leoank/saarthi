# The change from 0.30.3 to 0.31 on NixOS, in virtual machines, by both releases' own modules and packages (EXP-20261227-cyfak7).
# `ghost001` has the hub and a node, as rebelfleet has them: the hub a system service with /srv/saarthi, the node a user service
# of home-manager's within NixOS. `oppy` has a node of a home that home-manager switches by itself. `run.sh` builds the parts.
#
# Two things are not the owner's: the hub sends to `api` below in place of Anthropic, whose address it has built in, and there is
# no tailnet.
{
  old, # a flake of 0.30.3
  new, # and this one
}:
let
  system = "x86_64-linux";
  # The releases that rebelfleet has (its flake.lock of 2026-12-27).
  nixpkgs = builtins.getFlake "github:NixOS/nixpkgs/1fbe61b5b2777efca71359c92e61e1a638760997?narHash=sha256-vJFigjmXHH8iHNqF5rExgZeRZktXNgyxaGLo%2BjFnY28%3D";
  hm = builtins.getFlake "github:nix-community/home-manager/9119e111003c5f7bacaf5c51e554f93d8c32f1f1?narHash=sha256-vJwVuPSAgaguvZVio39P/dAYZvXuGq5iHJxAwUh1TF8%3D";
  pkgs = nixpkgs.legacyPackages.${system};
  inherit (pkgs) lib;
  flakes = {
    old = builtins.getFlake old;
    new = builtins.getFlake new;
  };
  programs = lib.mapAttrs (_: f: f.packages.${system}.saarthi) flakes;
  hubs = lib.mapAttrs (
    _: f:
    f.packages.${system}.saarthi-hub.overrideAttrs (o: {
      postPatch = (o.postPatch or "") + ''
        substituteInPlace crates/hub/src/claude_api.rs --replace-fail '"https://api.anthropic.com"' '"http://127.0.0.1:8080"'
      '';
    })
  ) flakes;

  script =
    name: file:
    pkgs.runCommand name { buildInputs = [ pkgs.python3 ]; meta.mainProgram = name; } ''
      install -Dm755 ${file} $out/bin/${name}
      patchShebangs $out/bin/${name}
    '';
  claude = script "claude" ../44-to-0.31/claude;
  look = script "look" ./look.py;
  api = script "api" ./api.py;
  cert = pkgs.runCommand "cert" { nativeBuildInputs = [ pkgs.openssl ]; } ''
    mkdir $out
    openssl req -x509 -newkey rsa:2048 -nodes -keyout $out/key -out $out/crt -subj /CN=ghost001 -addext subjectAltName=DNS:ghost001 -days 3650
  '';

  # A module of one release, which a configuration for the other takes out by its key: both declare the same options.
  of = which: kind: module: {
    key = "saarthi-${kind}-${which}";
    imports = [ module ];
  };
  hubModule = which: of which "hub" flakes.${which}.nixosModules.saarthi-hub;
  nodeModule = which: of which "node" flakes.${which}.homeModules.saarthi-node;

  # rebelfleet's `modules/users/ank/services/saarthi.nix`, but for the tailnet.
  home =
    name: hubAt:
    { config, ... }:
    {
      home.stateVersion = "26.11";
      programs.claude-code = {
        enable = true;
        package = claude;
      };
      services.saarthi-node = {
        enable = true;
        hub = hubAt;
        inherit name;
        tokenFile = "/run/agenix/node-token";
        terminal = true;
        ignoreCwd = [ "*/target/live-work-*" ];
        spawnRoots = [ "${config.home.homeDirectory}/workspace" ];
        claudeHooks = true;
      };
      xdg.configFile."saarthi/ctl.toml".text = ''
        hub = "${hubAt}"
        direct = true
        token_file = "/run/agenix/client-token"
      '';
    };
  # What its pull request 9 adds with 0.31: a sandbox on the Linux machines.
  sandbox = {
    services.saarthi-node.profiles.sandbox = {
      backend = "bubblewrap";
      description = "Confined";
      state_dir = "~/.local/state/saarthi/sandbox";
      path = [
        "~/.nix-profile/bin"
        "/etc/profiles/per-user/ank/bin"
        "/run/current-system/sw/bin"
      ];
      readonly = [ "~/.config/git" ];
      claude_files = [ "CLAUDE.md" ];
      env.GIT_CONFIG_GLOBAL = "~/.config/git/config";
      network = "allowlist";
      allow = [ "github" ];
      audit = true;
    };
  };

  secret = owner: text: {
    f = {
      user = owner;
      mode = "0400";
      argument = text;
    };
  };
  machine =
    { pkgs, ... }:
    {
      virtualisation = {
        memorySize = 2048;
        cores = 2;
        diskSize = 4096;
        writableStore = true;
      };
      system.stateVersion = "26.11";
      nix.settings.substituters = lib.mkForce [ ];
      nix.settings.experimental-features = [
        "nix-command"
        "flakes"
      ];
      networking.firewall.enable = false;
      users.users.ank = {
        isNormalUser = true;
        linger = true;
        uid = 1000;
      };
      # Another person on the machine, who is to read nothing of it.
      users.users.stranger.isNormalUser = true;
      environment.systemPackages = [
        look
        pkgs.git
        pkgs.grpcurl
        pkgs.python3
        pkgs.sqlite
        pkgs.tmux
      ];
      systemd.tmpfiles.settings.first = {
        "/home/ank/workspace".d = {
          user = "ank";
          group = "users";
          mode = "0755";
        };
      };
    };

  ghost =
    { config, ... }:
    {
      imports = [
        machine
        hm.nixosModules.home-manager
        (hubModule "old")
      ];
      services.saarthi-hub = {
        enable = true;
        package = lib.mkDefault hubs.old;
        dataDir = "/srv/saarthi";
        listen = "0.0.0.0:7700";
        nodeTokensFile = "/run/agenix/saarthiNodeTokens";
        clientTokensFile = "/run/agenix/saarthiClientTokens";
        accountsFile = "/run/agenix/saarthiClaudeTokens";
        secretsKeyFile = "/run/agenix/saarthiSecretsKey";
        ntfy = "http://127.0.0.1:2586/saarthi";
        admin = {
          listen = "0.0.0.0:7701";
          origin = "https://ghost001:7701";
          certFile = "/srv/saarthi/admin.crt";
          keyFile = "/srv/saarthi/admin.key";
        };
      };
      systemd.services.saarthi-hub.serviceConfig.ExecStartPre = [
        "+${pkgs.writeShellScript "cert" ''
          install -m 0644 -o saarthi-hub -g saarthi-hub ${cert}/crt /srv/saarthi/admin.crt
          install -m 0600 -o saarthi-hub -g saarthi-hub ${cert}/key /srv/saarthi/admin.key
        ''}"
      ];
      services.ntfy-sh = {
        enable = true;
        settings = {
          base-url = "http://ghost001:2586";
          listen-http = ":2586";
          auth-default-access = "read-write";
        };
      };
      systemd.services.api = {
        wantedBy = [ "multi-user.target" ];
        serviceConfig.ExecStart = lib.getExe api;
      };
      # How long the hub does not answer is seen by whoever asks all the time.
      systemd.services.away = {
        wantedBy = [ "multi-user.target" ];
        serviceConfig.ExecStart = "${lib.getExe look} away";
      };
      systemd.tmpfiles.settings.first = {
        "/run/agenix/saarthiNodeTokens" = secret "saarthi-hub" "ghost001 t-ghost001\noppy t-oppy\n";
        "/run/agenix/saarthiClientTokens" = secret "saarthi-hub" "phone t-phone\nghost001-ctl t-ctl\n";
        "/run/agenix/saarthiClaudeTokens" = secret "saarthi-hub" "work sk-work\n";
        "/run/agenix/saarthiSecretsKey" = secret "saarthi-hub" (lib.concatStrings (lib.replicate 64 "7"));
        "/run/agenix/node-token" = secret "ank" "t-ghost001";
        "/run/agenix/client-token" = secret "ank" "t-ctl";
      };
      home-manager = {
        useGlobalPkgs = true;
        useUserPackages = true;
        users.ank.imports = [
          (nodeModule "old")
          (home "ghost001" "http://127.0.0.1:7700")
        ];
      };
      # What each deploy brings: the hub, the node, both, and the owner's name.
      specialisation = {
        hubNew.configuration = newHub;
        nodeNew.configuration = newNode;
        bothNew.configuration.imports = [
          newHub
          newNode
        ];
        named.configuration.imports = [
          newHub
          newNode
          { services.saarthi-hub.owner = "ank"; }
        ];
        unnamed.configuration.imports = [
          newHub
          newNode
          { services.saarthi-hub.owner = "owner"; }
        ];
      };
    };
  newHub = {
    disabledModules = [ { key = "saarthi-hub-old"; } ];
    imports = [ (hubModule "new") ];
    services.saarthi-hub.package = hubs.new;
  };
  newNode = {
    home-manager.users.ank = {
      disabledModules = [ { key = "saarthi-node-old"; } ];
      imports = [
        (nodeModule "new")
        sandbox
      ];
    };
  };

  # A home that `home-manager switch` puts in place, as on the lab's servers.
  alone =
    which: extra:
    (hm.lib.homeManagerConfiguration {
      inherit pkgs;
      modules = [
        (nodeModule which)
        (home "oppy" "http://ghost001:7700")
        {
          home.username = "ank";
          home.homeDirectory = "/home/ank";
        }
        extra
      ];
    }).activationPackage;
  oppyOld = alone "old" { };
  oppyNew = alone "new" sandbox;

  part =
    name:
    pkgs.testers.runNixOSTest {
      name = "saarthi-to-0.31-${name}";
      nodes.ghost001 = ghost;
      nodes.oppy = {
        imports = [ machine ];
        virtualisation.additionalPaths = [
          oppyOld
          oppyNew
        ];
        systemd.tmpfiles.settings.first = {
          "/run/agenix/node-token" = secret "ank" "t-oppy";
          "/run/agenix/client-token" = secret "ank" "t-ctl";
        };
      };
      globalTimeout = 3000;
      # The driver's own check of the script has no types for what is read from JSON.
      skipTypeCheck = true;
      skipLint = true;
      testScript =
        { nodes, ... }:
        ''
          GHOST = "${nodes.ghost001.system.build.toplevel}"
          OPPY = {"old": "${oppyOld}", "new": "${oppyNew}"}
          PROGRAMS = {"old": "${programs.old}/bin", "new": "${programs.new}/bin"}
          SQLITE = "${pkgs.sqlite}"
          PROTO = "${../../crates/proto/proto}"
        ''
        + builtins.readFile ./steps.py
        + builtins.readFile ./${name}.py
        + "\nthe_end()\n";
    };
in
{
  hub-first = part "hub-first";
  nodes-first = part "nodes-first";
  together = part "together";
}
