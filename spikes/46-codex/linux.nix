# EXP-20261227-47majk on Linux: `nix build -f spikes/46-codex/linux.nix --print-out-paths` runs it as a user of a machine of its own, as
# nix/boxes.nix does, and gives what it wrote.
# `--arg scope 0 --argstr sections e` for a kernel that lets one program read another's memory.
{
  scope ? 1,
  sections ? "",
  script ? "app.py",
}:
let
  pkgs = import (builtins.fetchTarball {
    url = "https://github.com/NixOS/nixpkgs/archive/8d8a7d3b8f6298758e3b752511ebc62f16a9f433.tar.gz";
    sha256 = "1mz5xmdcacss0a6bcsd6ldww45z30laaydbjgm3khrgk0bn1pzni";
  }) { system = "x86_64-linux"; };
  repo = pkgs.lib.fileset.toSource {
    root = ../..;
    fileset = pkgs.lib.fileset.unions [ ./app.py ./trust.py ./codex.py ../35-pi/agent.py ../35-pi/model.py ../../crates/node/src/containment/base.sb ];
  };
in
pkgs.testers.runNixOSTest {
  name = "codex-boxes";
  nodes.one = {
    users.users.tester.isNormalUser = true;
    documentation.enable = false;
    boot.kernel.sysctl."kernel.yama.ptrace_scope" = pkgs.lib.mkForce scope;
    virtualisation.memorySize = 4096;
    virtualisation.cores = 2;
    environment.systemPackages = with pkgs; [ bubblewrap python3 curl git ];
  };
  testScript = ''
    one.wait_for_unit("multi-user.target")
    one.succeed("su -l tester -c 'mkdir out && cd ${repo}/spikes/46-codex && PYTHONDONTWRITEBYTECODE=1 CODEX=${pkgs.codex}/bin/codex YAJNA_RUN_DIR=$HOME/out python3 ${script} ${sections} > $HOME/out/codex.log 2>&1 || true'")
    print(one.succeed("cat /home/tester/out/codex.log"))
    one.copy_from_machine("/home/tester/out", "")
  '';
}
