#!/usr/bin/env python3
"""The direct way: bwrap.py <policy.json> -- <command> [args...], with the policy that `box` reads.

`network` is `none` (a namespace with its loopback alone), `open` (the host's, loopback and all), `given` (the
namespace this is started in, as netns.py makes it), or a socket's path: `none`, with that socket carried to
127.0.0.1:3128 inside and the proxy variables set."""
import json, os, sys

SYSTEM = ["/bin", "/sbin", "/lib", "/lib64", "/usr", "/etc"]


def arguments(p, command):
    net, env = p["network"], dict(p["env"])
    a = ["--unshare-user", "--uid", "1000", "--gid", "100", "--unshare-pid", "--unshare-ipc", "--unshare-uts", "--unshare-cgroup-try",
         "--die-with-parent", "--new-session", "--clearenv", "--proc", "/proc", "--dev", "/dev", "--tmpfs", "/tmp"]
    if net not in ("open", "given"):
        a += ["--unshare-net"]
    for path in SYSTEM:
        a += ["--ro-bind-try", path, path]
    # A deeper path after the one it is in, so the nearest rule holds.
    rules = [("--ro-bind", x) for x in p["readonly"]] + [("--bind", x) for x in p["readwrite"]] + [("hide", x) for x in p.get("denied", [])]
    for how, path in sorted(rules, key=lambda r: r[1].count("/")):
        if how != "hide":
            a += [how, path, path]
        elif os.path.isdir(path):
            a += ["--tmpfs", path]
        elif os.path.exists(path):
            a += ["--ro-bind", "/dev/null", path]
    if net.startswith("/"):
        a += ["--bind", net, "/tmp/proxy.sock"]
        url = "http://127.0.0.1:3128"
        env |= {k: url for v in ("http_proxy", "https_proxy", "all_proxy") for k in (v, v.upper())}
        command = ["/bin/sh", "-c", "socat TCP-LISTEN:3128,bind=127.0.0.1,fork,reuseaddr,nodelay UNIX-CONNECT:/tmp/proxy.sock & "
                   "until socat -u OPEN:/dev/null TCP:127.0.0.1:3128 2>/dev/null; do sleep 0.02; done; exec \"$@\"", "sh", *command]
    for file in ("resolv.conf", "hosts"):  # the namespace's own, in place of the machine's
        if file in p:  # on NixOS a link into the store, and nothing is mounted on a link
            a += ["--ro-bind", p[file], os.path.realpath(f"/etc/{file}")]
    for k, v in env.items():
        a += ["--setenv", k, v]
    return [*a, "--chdir", p["cwd"], "--", *command]


if __name__ == "__main__":
    at = sys.argv.index("--")
    os.execvp("bwrap", ["bwrap", *arguments(json.load(open(sys.argv[1])), sys.argv[at + 1:])])
