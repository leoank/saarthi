# EXP-20261225-n6fpkk: `one` has the boxes, and a resolver on its loopback as systemd-resolved is; `two` is a host that is not it.
# nix build --impure -f spikes/38-containment/pasta.nix -L
{ system ? "x86_64-linux" }:
let
  flake = builtins.getFlake "git+file://${toString ../..}";
  pkgs = import flake.inputs.nixpkgs { inherit system; };
in
pkgs.testers.runNixOSTest {
  name = "pasta";
  nodes.two = {
    networking.firewall.enable = false;
    systemd.services.web = {
      wantedBy = [ "multi-user.target" ];
      script = "cd ${pkgs.writeTextDir "said" "two answers\n"}; exec ${pkgs.python3}/bin/python3 -m http.server 80";
    };
  };
  nodes.one =
    { nodes, lib, ... }:
    {
      users.users.tester = {
        isNormalUser = true;
        uid = 1000;
      };
      services.dnsmasq = {
        enable = true;
        settings.address = "/by.name/${nodes.two.networking.primaryIPAddress}";
        settings.listen-address = "127.0.0.1";
      };
      # As every machine on a network has one; without, the resolver's address of the box has no way out.
      networking.defaultGateway = nodes.two.networking.primaryIPAddress;
      networking.nameservers = lib.mkForce [ "127.0.0.1" ];
      environment.etc.two.text = nodes.two.networking.primaryIPAddress;
      environment.systemPackages = with pkgs; [ bubblewrap passt curl python3 iproute2 procps ];
    };
  testScript = ''
    start_all()
    two.wait_for_open_port(80)
    one.wait_for_unit("dnsmasq.service")
    print(one.succeed("cat /etc/resolv.conf; bwrap --version; pasta --version | head -1"))
    print(one.succeed("su -l tester -c 'python3 ${./pasta.py} all' 2>&1"))
    one.succeed("sysctl -w user.max_user_namespaces=0")
    print(one.succeed("su -l tester -c 'python3 ${./pasta.py} refused' 2>&1"))
  '';
}
