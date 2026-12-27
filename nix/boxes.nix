# The sandboxes on Linux (ADR-0105), which a build has no right to make: a user of a NixOS machine runs the workspace's
# tests of them, where they may not be skipped. `two` is a host that is not this one. At the end the machine allows no
# user namespace, and a sandboxed profile has to be refused with what to do about it.
{
  pkgs,
  lib,
  craneLib,
  common,
  cargoArtifacts,
}:
let
  tests = craneLib.mkCargoDerivation (
    common
    // {
      pname = "saarthi-boxes";
      inherit cargoArtifacts;
      doInstallCargoArtifacts = false;
      CARGO_PROFILE = "dev";
      nativeBuildInputs = common.nativeBuildInputs ++ [ pkgs.jq ];
      buildPhaseCargoCommand = ''
        cargo test --locked --no-run --message-format json-render-diagnostics -p saarthi-node -p saarthi-core \
          --test boxes --test boxes_net --test boxes_linux --test boxes_sweep --test boxed > made.json
      '';
      installPhase = ''
        mkdir -p $out/bin
        jq -r 'select(.executable != null) | "\(.target.name) \(.executable)"' made.json | while read -r name file; do
          cp "$file" "$out/bin/$name"
        done
        # A tenth of the size to copy to the machine.
        $STRIP -s $out/bin/*
      '';
    }
  );
  # A hook of session $1, and the status that it is answered with.
  posts = pkgs.writeShellScript "posts" ''
    ${pkgs.curl}/bin/curl -s -o /dev/null -w '%{http_code}' http://127.0.0.1:7790/hook \
      -d "{\"hook_event_name\":\"UserPromptSubmit\",\"session_id\":\"$1\"}"
  '';
  goes = pkgs.writeShellScript "goes" ''
    for i in $(seq 200); do
      ${pkgs.bash}/bin/bash -c '
        body="{\"hook_event_name\":\"SessionEnd\",\"session_id\":\"s-$0\"}"
        exec 3<>/dev/tcp/127.0.0.1/7790
        printf "POST /hook HTTP/1.1\r\nHost: h\r\nContent-Length: ''${#body}\r\n\r\n$body" >&3
      ' "$1-$i"
    done
  '';
in
pkgs.testers.runNixOSTest {
  name = "saarthi-boxes";
  nodes.two = {
    networking.firewall.enable = false;
    services.nginx = {
      enable = true;
      virtualHosts.default.locations."/".return = "200 two";
    };
  };
  nodes.one =
    { nodes, ... }:
    {
      users.users.tester = {
        isNormalUser = true;
        # A service manager of its own, for a box to ask.
        linger = true;
      };
      users.users.stranger.isNormalUser = true;
      # A resolver on the loopback alone, as systemd-resolved is, and a way out as every machine on a network has.
      services.dnsmasq = {
        enable = true;
        settings = {
          address = "/two.example/${nodes.two.networking.primaryIPAddress}";
          listen-address = "127.0.0.1";
        };
      };
      networking.nameservers = lib.mkForce [ "127.0.0.1" ];
      networking.defaultGateway = nodes.two.networking.primaryIPAddress;
      environment.systemPackages = [
        pkgs.bubblewrap
        pkgs.passt
        pkgs.lsof
        pkgs.git
        pkgs.python3
        tests
      ];
    };
  testScript = ''
    def test(name, env="SAARTHI_BOXES=1", filter=""):
        code, _ = one.execute(
            f"su -l tester -c 'env {env} SAARTHI_BOXES_HOST=http://two.example/ SAARTHI_NODE=${tests}/bin/saarthi-node "
            f"${tests}/bin/{name} {filter} --test-threads 1 2>&1' >&2",
            timeout=600,
        )
        if code:
            failed.append(name)

    failed = []
    start_all()
    two.wait_for_open_port(80)
    one.wait_for_unit("dnsmasq.service")
    one.wait_for_unit("default.target", "tester")
    for name in ["boxes", "boxes_net", "boxes_linux", "boxes_sweep", "boxed"]:
        with subtest(name):
            test(name)
    with subtest("another user at the hook port"):
        one.succeed("systemd-run --unit hooks --uid tester --setenv HOME=/home/tester ${tests}/bin/saarthi-node serve "
                    "--state-dir /home/tester/hooks --hook-addr 127.0.0.1:7790 --wrapper-socket /home/tester/w.sock")
        one.wait_for_open_port(7790)
        def post(who, id):
            return one.succeed(f"su -l {who} -c '${posts} {id}'").strip()
        said = [post("stranger", "s-stranger"), post("root", "s-root"), post("tester", "s-tester")]
        one.wait_until_succeeds("journalctl -u hooks | grep s-tester")
        heard = one.succeed("journalctl -u hooks")
        if said != ["403", "403", "200"] or "s-stranger" in heard or "s-root" in heard:
            failed.append(f"the hook port: {said}")
        # Two hundred that post and are gone without their answer, by themselves and beside a load.
        for load in ["", "for i in $(seq 8); do timeout 60 sh -c 'while :; do :; done' & done;"]:
            kind = "loaded" if load else "idle"
            one.succeed(f"({load} su -l tester -c '${goes} {kind}') >&2")
            one.wait_until_succeeds(f"[ $(journalctl -u hooks | grep -o 's-{kind}-[0-9]*' | sort -u | wc -l) = 200 ]", timeout=60)
        one.succeed("systemctl stop hooks")
    with subtest("a machine that allows none"):
        one.succeed("sysctl -w user.max_user_namespaces=0")
        test("boxes_linux", "SAARTHI_NO_BOXES=user.max_user_namespaces", "a_machine_that_cannot")
    assert not failed, f"what failed is told above: {failed}"
  '';
}
