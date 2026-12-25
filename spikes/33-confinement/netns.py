#!/usr/bin/env python3
"""netns.py <socket> -- <command> [args...]: a user and a network namespace whose only way out is a TUN, box0, whose
descriptor goes to whoever connects to <socket>, by the protocol of sandhi's helper (its name with the descriptor;
the device stays while the connection does). Then the command, in that namespace. No root: the namespace is ours."""
import fcntl, os, socket, struct, subprocess, sys

path, command = sys.argv[1], sys.argv[sys.argv.index("--") + 1:]
uid, gid = os.getuid(), os.getgid()
os.unshare(os.CLONE_NEWUSER | os.CLONE_NEWNET)
open("/proc/self/setgroups", "w").write("deny")
open("/proc/self/uid_map", "w").write(f"0 {uid} 1")
open("/proc/self/gid_map", "w").write(f"0 {gid} 1")
tun = os.open("/dev/net/tun", os.O_RDWR)
fcntl.ioctl(tun, 0x400454CA, struct.pack("16sH22x", b"box0", 0x0001 | 0x1000))  # TUNSETIFF, IFF_TUN | IFF_NO_PI
for args in ("link set lo up", "addr add 198.18.0.1/32 dev box0", "link set box0 mtu 1500 up", "route add default dev box0"):
    subprocess.run(["ip", *args.split()], check=True)
s = socket.socket(socket.AF_UNIX)
s.bind(path)
s.listen(1)
c, _ = s.accept()
socket.send_fds(c, [b"box0"], [tun])
os.close(tun)
c.set_inheritable(False)
sys.exit(subprocess.run(command).returncode)
