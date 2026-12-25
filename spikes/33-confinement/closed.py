"""A box with closed egress in the machine of vm.nix, by either of EXP-20261225-bey2j1's arms."""
import atexit, json, os, subprocess, tempfile, threading, time

from programs import HOSTS

HERE = os.path.dirname(os.path.abspath(__file__))
started = []
atexit.register(lambda: [p.kill() for p in started])


def enter(way, p, command, root, hosts=HOSTS):
    """The command that runs `command` under the policy `p` with only `hosts` in reach; what it needs outside is started."""
    at = tempfile.mkdtemp(dir=root)
    p = p | {"hosts": f"{at}/hosts"}
    open(p["hosts"], "w").write("127.0.0.1 localhost\n")
    if way == "forwarder":
        started.append(subprocess.Popen(["python3", f"{HERE}/proxy.py", f"{at}/proxy.sock", f"{root}/log.jsonl", "--unix", *hosts]))
        while not os.path.exists(f"{at}/proxy.sock"):
            time.sleep(0.01)
        json.dump(p | {"network": f"{at}/proxy.sock"}, open(f"{at}/policy.json", "w"))
        return [f"{HERE}/bwrap.py", f"{at}/policy.json", "--", *command]
    json.dump(p | {"network": "given", "resolv.conf": f"{at}/resolv.conf"}, open(f"{at}/policy.json", "w"))
    helper = f"{at}/helper.sock"

    def serve():
        while not os.path.exists(helper):
            time.sleep(0.01)
        time.sleep(0.05)
        t = subprocess.Popen(["tun", f"{at}/sandhi", helper, *hosts], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True)
        started.append(t)
        enter.tun = t
        open(f"{at}/made", "w").write(f"nameserver {t.stdout.readline().strip()}\n")
        os.rename(f"{at}/made", f"{at}/resolv.conf")

    threading.Thread(target=serve, daemon=True).start()
    wait = f"until [ -s {at}/resolv.conf ]; do sleep 0.01; done; exec \"$@\""
    return [f"{HERE}/netns.py", helper, "--", "/bin/sh", "-c", wait, "sh", f"{HERE}/bwrap.py", f"{at}/policy.json", "--", *command]
