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
  busy = pkgs.writeShellScript "busy" "for i in {1..64}; do while :; do :; done & done; wait";
in
pkgs.testers.runNixOSTest {
  name = "hook-storm";
  nodes.one = {
    boot.kernelPackages = pkgs.${kernel};
    virtualisation.cores = 4;
    virtualisation.memorySize = 2048;
    networking.firewall.enable = false;
    services.journald.rateLimitBurst = 0;
    users.users.tester.isNormalUser = true;
  };
  testScript = ''
    one.wait_for_unit("multi-user.target")
    print(one.succeed("su -l tester -c '${py} ${./moves.py}'"))
    one.succeed("systemd-run --unit hooks --uid tester --setenv HOME=/home/tester -p StandardOutput=file:/home/said -p StandardError=file:/home/log "
                "${node} serve --state-dir /home/tester/hooks --hook-addr 127.0.0.1:7790 --wrapper-socket /home/tester/w.sock")
    one.wait_for_open_port(7790)
    one.succeed("systemd-run --unit load ${busy}")
    one.wait_until_succeeds("[ $(cut -d. -f1 /proc/loadavg) -ge 30 ]")
    count = lambda what, where: int(one.succeed(f"(grep -o '{what}' {where} || true) | sort -u | wc -l") if where == "/home/said" else one.succeed(f"grep -c '{what}' {where} || true"))
    for turn, (how, beside) in enumerate([("stay", 0), ("stay", 3000), ("go", 0), ("go", 3000)]):
        refused, lost = count("refused what", "/home/log"), count("lost a hook", "/home/log")
        print("STORM", one.succeed(f"ulimit -n 65536; ${pkgs.util-linux}/bin/setpriv --reuid tester --clear-groups ${py} ${./storm.py} 7790 ${n} 32 {how}{turn} {beside}"))
        # Until the node has nothing of it open any more, nor waiting to be taken, and what it says stands still.
        one.wait_until_succeeds("ss -Htn state connected '( sport = :7790 )' > /tmp/open && [ ! -s /tmp/open ]", timeout=600)
        one.wait_until_succeeds("a=$(wc -c < /home/said); sleep 5; [ $a = $(wc -c < /home/said) ]", timeout=600)
        heard = count(f"\"{how}{turn}-[0-9]*\"", "/home/said")
        print("STORM load", one.succeed("cat /proc/loadavg").strip(), "heard", heard, "refused", count("refused what", "/home/log") - refused, "lost", count("lost a hook", "/home/log") - lost)
  '';
}
