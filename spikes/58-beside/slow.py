#!/usr/bin/env python3
"""EXP-20261229-7p3mmd: what of the time to the list is the program's and what is its surroundings'."""
from world import *

OFF = {"disableAllHooks": True, "apiKeyHelper": "", "env": {f"CLAUDE_CODE_{k}": "0" for k in ("ENABLE_TELEMETRY", "USE_BEDROCK", "USE_VERTEX", "USE_FOUNDRY")}}
FLAGS = ["--no-session-persistence", "--strict-mcp-config", "--settings", json.dumps(OFF)]
ENV = {"CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC": "1", "CLAUDE_CODE_OAUTH_TOKEN": "none"}
w = World("slow")


def times(what, env={}):
    note(what, sorted(second(w, *FLAGS, env={**ENV, **env}, ends="term")["took"] for _ in range(6)), "load", round(os.getloadavg()[0]))


times("the first ones")
times("as it was")
times("no proxy", {"HTTPS_PROXY": None, "HTTP_PROXY": None, "NO_PROXY": None})
person = json.load(open(f"{w.config}/settings.json"))
put(f"{w.config}/settings.json", {**person, "enabledPlugins": {}})
times("no plugin")
put(f"{w.config}/settings.json", {})
put(f"{w.work}/.claude/settings.json", {})
times("no settings of anybody's")
os.unlink(f"{w.work}/.mcp.json")
subprocess.run(["/usr/bin/git", "-C", w.work, "config", "--unset", "core.fsmonitor"], check=True)
times("no fsmonitor")
os.rename(f"{w.work}/.git", f"{w.root}/git")
times("no repository")
os.rename(f"{w.root}/git", f"{w.work}/.git")
t = time.time()
confined(["/usr/bin/git", "--version"], {}, w.work, stdout=subprocess.DEVNULL).wait()
note("Apple's git by itself, confined", round(time.time() - t, 2))
if os.environ.get("GIT"):
    times("a repository, and a git that is not Apple's", {"PATH": os.path.dirname(os.environ["GIT"]) + ":/usr/bin:/bin"})
    for i in range(3000):
        put(f"{w.work}/src/d{i % 50}/f{i}.txt", "x\n")
    subprocess.run(["/usr/bin/git", "-C", w.work, "add", "."], check=True)
    times("the same with 3,000 files", {"PATH": os.path.dirname(os.environ["GIT"]) + ":/usr/bin:/bin"})
    w = World("slow100", skills=100)
    times("a new configuration with 100 skills, and that git", {"PATH": os.path.dirname(os.environ["GIT"]) + ":/usr/bin:/bin"})
