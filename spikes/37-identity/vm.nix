# A small Linux machine of our own for EXP-20261225-fwr5m5: qemu on this Mac, a user, `sudo`, `bwrap`, python and the unit
# manager of the user. spikes/33-confinement/vm.nix without what phase F's experiments brought along.
{
  key,
  dir,
  port,
}:
let
  flake = builtins.getFlake "git+file://${toString ../..}";
  inherit (flake.inputs) nixpkgs;
in
(import "${nixpkgs}/nixos/lib/eval-config.nix" {
  system = "aarch64-linux";
  modules = [
    "${nixpkgs}/nixos/modules/virtualisation/qemu-vm.nix"
    (
      { lib, pkgs, ... }:
      {
        system.stateVersion = "26.05";
        networking.hostName = "id37";
        documentation.enable = false;
        services.openssh.enable = true;
        services.openssh.settings.PasswordAuthentication = false;
        security.sudo.wheelNeedsPassword = false;
        users.users.tester = {
          isNormalUser = true;
          uid = 1000;
          linger = true;
          extraGroups = [ "wheel" ];
          openssh.authorizedKeys.keys = [ key ];
        };
        environment.systemPackages = [ pkgs.bubblewrap pkgs.python3 pkgs.procps ];
        virtualisation = {
          host.pkgs = nixpkgs.legacyPackages.${builtins.currentSystem};
          graphics = false;
          cores = 2;
          memorySize = 1024;
          diskImage = "${dir}/disk.qcow2";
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
