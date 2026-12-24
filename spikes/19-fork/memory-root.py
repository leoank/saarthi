#!/usr/bin/env python3
"""The rule run 1 gives, as code, by git's answers and by the files alone, checked against run 1's
log on the directories it left: memory-root.py <run.log> <its root on this machine>."""
import json, os, subprocess, sys


def by_git(cwd):
    r = subprocess.run(["git", "-C", cwd, "rev-parse", "--path-format=absolute", "--git-dir", "--git-common-dir", "--show-toplevel"], capture_output=True, text=True)
    if r.returncode:
        return os.path.realpath(cwd)
    git_dir, common, top = r.stdout.splitlines()
    return top if git_dir == common else common.removesuffix("/.git")


def by_files(cwd):
    d = at = os.path.realpath(cwd)
    while not os.path.lexists(f"{at}/.git"):
        if at == "/":
            return d
        at = os.path.dirname(at)
    if os.path.isdir(f"{at}/.git"):
        return at
    git_dir = os.path.join(at, open(f"{at}/.git").read().split("gitdir:")[1].strip())
    try:
        common = os.path.join(git_dir, open(f"{git_dir}/commondir").read().strip())
    except FileNotFoundError:  # a submodule: a repository of its own
        return at
    return os.path.realpath(common).removesuffix("/.git")


for l in open(sys.argv[1]):
    r = json.loads(l) if l.startswith("{") else {}
    if r.get("machine") == "rogue":
        cwd, src = f"{sys.argv[2]}/home/src/{r['cwd']}", f"{sys.argv[2]}/home/src/"
        got = [f(cwd).removeprefix(src) for f in (by_git, by_files)]
        print("ok " if got == r["memory_of"] * 2 else "BAD", r["kind"], "| claude:", r["memory_of"], "| git, files:", got)
