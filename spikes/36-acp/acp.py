"""A client of the Agent Client Protocol, v1 over stdio, and the two agents as they are started here: with a scratch home, a dummy key
and the stand-in model for an API."""
import itertools, json, os, sys, time

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "../35-pi"))
from agent import HOME, ROOT, WORK, Lines, built, model

ids = itertools.count(1)
n, asked = model("model", "--key", "dummy")
CAPS = {"fs": {"readTextFile": False, "writeTextFile": False}, "terminal": False, "elicitation": {"form": {}, "url": {}}, "subagents": {}, "plan": {},
        "session": {"notices": {}, "compaction": {}}}


def gemini(trusted=True):
    os.makedirs(f"{HOME}/.gemini", exist_ok=True)
    json.dump({"security": {"auth": {"selectedType": "gemini-api-key"}}, "privacy": {"usageStatisticsEnabled": False}, "general": {"enableAutoUpdate": False}, "telemetry": {"enabled": False}},
              open(f"{HOME}/.gemini/settings.json", "w"))
    return [f"{built('gemini-cli')}/bin/gemini", "--acp"], {"GEMINI_API_KEY": "dummy", "GOOGLE_GEMINI_BASE_URL": f"http://127.0.0.1:{n}", "NO_BROWSER": "1", **({"GEMINI_CLI_TRUST_WORKSPACE": "true"} if trusted else {})}


def codex(mode="workspace-write"):
    # Left to itself the mode is `agent`, in which a model of Codex's and not the person is asked.
    os.makedirs(f"{HOME}/.codex", exist_ok=True)
    open(f"{HOME}/.codex/config.toml", "w").write(f"""model = "gpt-5.5"
model_provider = "saarthi"
check_for_update_on_startup = false
[analytics]
enabled = false
[model_providers.saarthi]
name = "saarthi"
base_url = "http://127.0.0.1:{n}/v1"
env_key = "SAARTHI_KEY"
wire_api = "responses"
""")
    return [f"{built('codex-acp')}/bin/codex-acp"], {"SAARTHI_KEY": "dummy", "NO_BROWSER": "1", **({"INITIAL_AGENT_MODE": mode} if mode else {})}


AGENTS = {"gemini": gemini, "codex": codex}


class Acp(Lines):
    def __init__(self, agent, name, **more):
        cmd, env = AGENTS[agent](**more)
        super().__init__(f"{agent}-{name}", cmd, env)
        self.session = None

    def send(self, method, params):
        """A request; what waits for its answer is given back."""
        me = f"c{next(ids)}"
        at = len(self.seen)
        self.say({"jsonrpc": "2.0", "id": me, "method": method, "params": params})

        def wait(secs=30):
            r, to = self.until(lambda v: v.get("id") == me and "method" not in v, secs, at)
            return r or {"error": {"message": "no answer"}}
        wait.at = at
        return wait

    def ask(self, method, secs=30, **params):
        return self.send(method, params)(secs)

    def tell(self, method, **params):
        self.say({"jsonrpc": "2.0", "method": method, "params": params})

    def answer(self, request, result):
        self.say({"jsonrpc": "2.0", "id": request["id"], "result": result})

    def hello(self, version=1, caps=CAPS):
        me = {"name": "saarthi", "version": "0"}
        return self.ask("initialize", protocolVersion=version, **({"clientCapabilities": caps, "clientInfo": me} if version == 1 else {"capabilities": caps, "info": me}))

    def new(self, **more):
        r = self.ask("session/new", 60, cwd=WORK, mcpServers=[], **more) if "mcpServers" not in more else self.ask("session/new", 60, cwd=WORK, **more)
        self.session = (r.get("result") or {}).get("sessionId")
        return r

    def prompt(self, text):
        return self.send("session/prompt", {"sessionId": self.session, "prompt": [{"type": "text", "text": text}]})

    def request(self, at, method="session/request_permission", secs=20):
        r, _ = self.until(lambda v: v.get("method") == method, secs, at)
        return r


    def quiet(self, secs=1.5):
        """Waits until nothing more is said."""
        k = -1
        while k != len(self.seen):
            k = len(self.seen)
            time.sleep(secs)


def updates(events):
    return [v["params"]["update"] for v in events if v.get("method") == "session/update"]


def kinds(events):
    out = []
    for v in events:
        if v.get("method") == "session/update":
            u = v["params"]["update"]
            k = u["sessionUpdate"] + (":" + u["status"] if u.get("status") else "")
        else:
            k = v.get("method") or ("answer" if "result" in v else "error" if "error" in v else v.get("type", "?"))
        if not out or out[-1] != k:
            out.append(k)
    return out


def said(events):
    return "".join(u["content"].get("text", "") for u in updates(events) if u["sessionUpdate"] == "agent_message_chunk")
