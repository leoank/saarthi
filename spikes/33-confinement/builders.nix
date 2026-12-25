# EXP-20261225-bey1ps, P7: what a Linux builder of this Mac's says of user namespaces, read in a build and nothing else.
# nix build -f builders.nix --argstr system <system>; `again` makes it a build anew, on whichever builder takes it.
{
  system,
  again ? "0",
}:
let
  pkgs = (import ./tools.nix { inherit system; }).pkgs;
in
pkgs.runCommand "userns-${again}" { preferLocalBuild = false; } ''
  cat /proc/sys/kernel/osrelease > $out
  for f in kernel/apparmor_restrict_unprivileged_userns kernel/unprivileged_userns_clone user/max_user_namespaces; do
    echo "$f $(cat /proc/sys/$f 2>&1)" >> $out
  done
  ${pkgs.bubblewrap}/bin/bwrap --unshare-user --ro-bind / / true >> $out 2>&1 && echo "bwrap runs in a build" >> $out || true
''
