#!/usr/bin/env bash
# EXP-20261225-bey1ps, P7: builders.nix on a Linux builder of each kind.
cd "$(dirname "$0")"
for system in aarch64-linux x86_64-linux; do
  echo "== $system"
  cat "$(nix build -f builders.nix --argstr system $system --argstr again "$(date +%s)" --no-link --print-out-paths 2>/tmp/b33.$$)"
  grep -o "on 'ssh[^']*'" /tmp/b33.$$ | tail -1; rm -f /tmp/b33.$$
done
