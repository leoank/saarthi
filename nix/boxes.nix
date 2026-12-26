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
          --test boxes --test boxes_net --test boxes_egress --test boxes_linux --test boxes_sweep --test boxed > made.json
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
      # A resolver on the loopback alone, as systemd-resolved is, and a way out as every machine on a network has.
      services.dnsmasq = {
        enable = true;
        settings = {
          # There is nobody else to ask, and a question to nobody is answered after 5 to 25 seconds.
          no-resolv = true;
          local = "/example/";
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
    one.wait_for_unit("default.target", "tester")
    for name in ["boxes", "boxes_net", "boxes_egress", "boxes_linux", "boxes_sweep", "boxed"]:
        with subtest(name):
            test(name)
    with subtest("a machine that allows none"):
        one.succeed("sysctl -w user.max_user_namespaces=0")
        test("boxes_linux", "SAARTHI_NO_BOXES=user.max_user_namespaces", "a_machine_that_cannot")
    assert not failed, f"what failed is told above: {failed}"
  '';
}
