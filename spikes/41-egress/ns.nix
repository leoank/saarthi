# EXP-20261226-7bbc2e: `one` has the boxes; `two` is the internet, with a certificate of an authority that `one` knows.
{ system ? "x86_64-linux" }:
let
  flake = builtins.getFlake "git+file://${toString ../..}";
  pkgs = import flake.inputs.nixpkgs { inherit system; };
  certs = pkgs.runCommand "certs" { nativeBuildInputs = [ pkgs.openssl ]; } ''
    mkdir $out; cd $out
    openssl req -x509 -newkey rsa:2048 -nodes -keyout ca.key -out ca.crt -subj /CN=ca -days 3650 -addext keyUsage=critical,keyCertSign
    openssl req -newkey rsa:2048 -nodes -keyout key -out csr -subj /CN=listed.example
    echo "subjectAltName=DNS:listed.example" > ext
    openssl x509 -req -in csr -CA ca.crt -CAkey ca.key -CAcreateserial -days 3650 -extfile ext -out crt
  '';
in
pkgs.testers.runNixOSTest {
  name = "ns";
  nodes.two = {
    networking.firewall.enable = false;
    services.openssh.enable = true;
    services.nginx = {
      enable = true;
      virtualHosts."listed.example" = {
        onlySSL = true;
        sslCertificate = "${certs}/crt";
        sslCertificateKey = "${certs}/key";
        locations."/".return = "200 'two by https\\n'";
      };
      virtualHosts.plain = {
        default = true;
        listen = [ { addr = "0.0.0.0"; port = 80; } { addr = "0.0.0.0"; port = 81; } ];
        locations."/".return = "200 'two by http\\n'";
      };
    };
  };
  nodes.one = { nodes, ... }: {
    users.users.tester = {
      isNormalUser = true;
      uid = 1000;
    };
    security.pki.certificateFiles = [ "${certs}/ca.crt" ];
    environment.variables.NODE_EXTRA_CA_CERTS = "${certs}/ca.crt";
    environment.etc.two.text = nodes.two.networking.primaryIPAddress;
    environment.systemPackages = with pkgs; [ bubblewrap passt curl python3 iproute2 openssh git nodejs util-linux ];
  };
  testScript = ''
    start_all()
    two.wait_for_open_port(443)
    one.wait_for_unit("multi-user.target")
    print(one.succeed("su -l tester -c 'python3 ${./ns.py}' 2>&1"))
  '';
}
