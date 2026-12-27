# EXP-20261226-sazn08, the third round, in a machine of its own: nix build --impure -f spikes/45-hook-port/storm.nix --argstr kernel linuxPackages_6_12
{
  flake ? builtins.getFlake (toString ../..),
  kernel ? "linuxPackages",
  n ? "3000",
}:
let
  pkgs = import flake.inputs.nixpkgs { system = "x86_64-linux"; };
  node = "${flake.packages.x86_64-linux.saarthi}/bin/saarthi-node";
  py = "${pkgs.python3}/bin/python3";
in
pkgs.testers.runNixOSTest {
  name = "hook-storm";
  nodes.one = {
    boot.kernelPackages = pkgs.${kernel};
    virtualisation.cores = 4;
    services.journald.rateLimitBurst = 0;
    users.users.tester.isNormalUser = true;
    systemd.services."user@".serviceConfig.LimitNOFILE = 65536;
  };
  testScript = ''
    one.wait_for_unit("multi-user.target")
    print(one.succeed("su -l tester -c '${py} ${./moves.py}'"))
    one.succeed("systemd-run --unit hooks --uid tester --setenv HOME=/home/tester ${node} serve "
                "--state-dir /home/tester/hooks --hook-addr 127.0.0.1:7790 --wrapper-socket /home/tester/w.sock")
    one.wait_for_open_port(7790)
    one.succeed("systemd-run --unit load sh -c 'for i in $(seq 64); do while :; do :; done & done; wait'")
    for how in ["stay", "go"]:
        for beside in [0, 5000]:
            refused = "journalctl -u hooks | grep -c 'refused what' || true"
            before = int(one.succeed(refused))
            print("STORM", one.succeed(f"ulimit -n 65536; ${pkgs.util-linux}/bin/runuser -u tester -- ${py} ${./storm.py} 7790 ${n} 32 {how} {beside}"))
            one.succeed("sleep 4")
            print("STORM refused by the node:", int(one.succeed(refused)) - before)
  '';
}
