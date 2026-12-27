# The sandboxes on Linux (ADR-0105), which a build has no right to make: a user of a NixOS machine runs the workspace's
# tests of them, where they may not be skipped. `two` is a host that is not this one. At the end the machine allows no
# user namespace, and a sandboxed profile has to be refused with what to do about it.
{
  pkgs,
  lib,
  craneLib,
  common,
  cargoArtifacts,
  pi,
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
          --test boxes --test boxes_net --test boxes_egress --test boxes_linux --test boxes_sweep --test boxes_pi --test boxed > made.json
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
  # Of nobody that anything here trusts.
  cert = pkgs.runCommand "saarthi-boxes-cert" { nativeBuildInputs = [ pkgs.openssl ]; } ''
    mkdir $out
    openssl req -x509 -newkey rsa:2048 -nodes -keyout $out/key -out $out/crt -subj /CN=two.example -days 3650
  '';
  # A name whose owner changes its mind: each question for it is answered with the other host and with this machine in turn.
  rebinds = pkgs.writeText "rebinds.py" ''
    import itertools, socket, sys
    turns = itertools.cycle([sys.argv[1], "127.0.0.1"])
    s = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
    s.bind(("127.0.0.1", 5300))
    while True:
        q, who = s.recvfrom(512)
        end = q.index(0, 12) + 5
        a = q[end - 4 : end - 2] == b"\0\1"
        answer = b"\xc0\x0c\0\1\0\1\0\0\0\0\0\4" + socket.inet_aton(next(turns)) if a else b""
        s.sendto(q[:2] + b"\x85\x80\0\1\0" + bytes([a]) + bytes(4) + q[12:end] + answer, who)
  '';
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
    services.openssh.enable = true;
    services.nginx = {
      enable = true;
      virtualHosts.default = {
        default = true;
        addSSL = true;
        sslCertificate = "${cert}/crt";
        sslCertificateKey = "${cert}/key";
        locations."/".return = "200 two";
        locations."/away".return = "302 http://other.example/";
      };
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
          # There is nobody else to ask, and a question to nobody is answered after 5 to 25 seconds.
          no-resolv = true;
          local = "/example/";
          server = [ "/rebinds.example/127.0.0.1#5300" ];
          cache-size = 0;
          # The last two are this machine.
          address = [
            "/two.example/${nodes.two.networking.primaryIPAddress}"
            "/other.example/${nodes.two.networking.primaryIPAddress}"
            "/lo.example/127.0.0.1"
            "/me.example/${nodes.one.networking.primaryIPAddress}"
          ];
          listen-address = "127.0.0.1";
        };
      };
      systemd.services.rebinds = {
        wantedBy = [ "multi-user.target" ];
        serviceConfig.ExecStart = "${pkgs.python3}/bin/python3 ${rebinds} ${nodes.two.networking.primaryIPAddress}";
      };
      # What a name that leads here would reach.
      services.nginx = {
        enable = true;
        virtualHosts.default = {
          listen = [ { addr = "127.0.0.1"; port = 80; } ];
          locations."/".return = "200 REACHED";
        };
      };
      networking.nameservers = lib.mkForce [ "127.0.0.1" ];
      networking.defaultGateway = nodes.two.networking.primaryIPAddress;
      environment.systemPackages = [
        pkgs.bubblewrap
        pkgs.passt
        pkgs.lsof
        pkgs.git
        pkgs.curl
        pkgs.openssh
        pkgs.python3
        tests
      ];
    };
  testScript = { nodes, ... }: ''
    def test(name, env="SAARTHI_BOXES=1", filter=""):
        code, _ = one.execute(
            f"su -l tester -c 'env {env} SAARTHI_BOXES_HOST=http://two.example/ "
            f"SAARTHI_BOXES_TWO=${nodes.two.networking.primaryIPAddress} SAARTHI_NODE=${tests}/bin/saarthi-node "
            f"SAARTHI_TEST_PI=${lib.getExe pi} SAARTHI_TEST_MODEL=${../spikes/35-pi/model.py} "
            f"${tests}/bin/{name} {filter} --test-threads 1 2>&1' >&2",
            timeout=600,
        )
        if code:
            failed.append(name)

    failed = []
    start_all()
    two.wait_for_open_port(443)
    two.wait_for_open_port(22)
    one.wait_for_unit("dnsmasq.service")
    one.wait_for_unit("rebinds.service")
    one.wait_for_open_port(80)
    one.wait_for_unit("default.target", "tester")
    for name in ["boxes", "boxes_net", "boxes_egress", "boxes_linux", "boxes_sweep", "boxes_pi", "boxed"]:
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
