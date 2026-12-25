# EXP-20261225-cyez13: try.py on aarch64 in a machine of our own, qemu on this Mac, as a build on the aarch64 builders shares
# their machine's network. It runs the tries, says on its console what they said, and ends:
#   nix build -f spikes/34-release/vm.nix --argstr out <folder> && result/bin/run-try34-vm | grep -a '^try: ' > said
{
  out,
  system ? "aarch64-linux",
  host ? builtins.currentSystem,
  tries ? [ "c list" "d list" "c tailnet" "d tailnet" "c rate" "d rate" "c rate" "d rate" ],
  flake ? builtins.getFlake "git+file://${toString ../..}",
}:
let
  pkgs = flake.inputs.nixpkgs.legacyPackages.${system};
  inherit (pkgs) lib;
  portable = import ./portable.nix { inherit system flake; };
  images = import ./images.nix { inherit pkgs; };
  each = { list = builtins.attrNames images; tailnet = [ "debian-stable" "alpine" ]; rate = [ "ubuntu-2004" ]; };
  one = t: let c = lib.head (lib.splitString " " t); what = lib.last (lib.splitString " " t); in ''
    echo "== candidate ${c}, ${what}, kernel $(uname -r)"
    mkdir -p /work && cd /work && rm -rf ./*
    OUTER_NET=$(readlink /proc/self/ns/net) unshare --net bash ${./net.sh} ${lib.optionalString (what == "tailnet") "bash ${./headscale.sh} /work/hs"} \
      python3 -u ${./try.py} ${portable.${c}}/bin ${what} ${toString (map (i: "${i}=${images.${i}}") each.${what})} || echo "try.py stopped"
  '';
in
(import "${flake.inputs.nixpkgs}/nixos/lib/eval-config.nix" {
  system = null;
  modules = [
    "${flake.inputs.nixpkgs}/nixos/modules/virtualisation/qemu-vm.nix"
    {
      nixpkgs.pkgs = pkgs;
      system.stateVersion = "26.05";
      networking.hostName = "try34";
      documentation.enable = false;
      systemd.services.try = {
        wantedBy = [ "multi-user.target" ];
        path = with pkgs; [ gnused python3 bubblewrap openssl headscale util-linux iproute2 bash kmod ];
        serviceConfig.Type = "oneshot";
        environment.HOME = "/root";
        script = ''
          { modprobe dummy || true
            ${lib.concatMapStringsSep "\n" one tries}
          } 2>&1 | sed -u "s/^/try: /" > /dev/console
          systemctl poweroff --no-block
        '';
      };
      virtualisation = {
        host.pkgs = import flake.inputs.nixpkgs { system = host; };
        graphics = false;
        cores = 4;
        memorySize = 4096;
        diskSize = 8192;
        diskImage = "${out}/disk.qcow2";
      };
    }
  ];
}).config.system.build.vm
