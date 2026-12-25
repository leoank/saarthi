# A NixOS machine of our own for the Linux half of phase F's experiments, in place of a fleet's: qemu on this Mac,
# a user whose home has stand-in keys, Nix with a root daemon as on the fleet. Its ssh port is on loopback, under a key
# that vm.sh makes. nix build -f vm.nix; the store is the Mac's, read-only, with a layer of the machine's own.
{
  key,
  dir,
  port ? 22033,
  system ? "aarch64-linux",
  host ? builtins.currentSystem,
}:
let
  tools = import ./tools.nix { inherit system; };
  inherit (tools) pkgs;
  flake = builtins.getFlake "git+file://${toString ../..}";
in
(import "${flake.inputs.nixpkgs}/nixos/lib/eval-config.nix" {
  system = null;
  modules = [
    "${flake.inputs.nixpkgs}/nixos/modules/virtualisation/qemu-vm.nix"
    (
      { lib, ... }:
      {
        nixpkgs.pkgs = pkgs;
        system.stateVersion = "26.05";
        networking.hostName = "box33";
        documentation.enable = false;
        networking.hosts."127.0.0.1" = [ "speed.box33" ];
        services.openssh = {
          enable = true;
          settings.PasswordAuthentication = false;
        };
        security.sudo.wheelNeedsPassword = false;
        users.users.tester = {
          isNormalUser = true;
          uid = 1000;
          extraGroups = [ "wheel" ];
          openssh.authorizedKeys.keys = [ key ];
        };
        nix.settings = {
          experimental-features = [
            "nix-command"
            "flakes"
          ];
          sandbox = true;
        };
        nix.registry.nixpkgs.flake = flake.inputs.nixpkgs;
        # What a node's profile would bring: each tool, and both backends' needs.
        environment.systemPackages = with pkgs; [
          tools.box
          tools.tun
          bubblewrap
          slirp4netns
          passt
          iptables
          claude-code
          git
          curl
          cargo
          rustc
          gcc
          nodejs
          uv
          python3
          socat
          iperf3
          jq
        ];
        virtualisation = {
          host.pkgs = import flake.inputs.nixpkgs { system = host; };
          graphics = false;
          cores = 4;
          memorySize = 4096;
          diskSize = 8192;
          diskImage = "${dir}/disk.qcow2";
          writableStoreUseTmpfs = false;
          forwardPorts = [
            {
              from = "host";
              host.address = "127.0.0.1";
              host.port = port;
              guest.port = 22;
            }
          ];
        };
      }
    )
  ];
}).config.system.build.vm
