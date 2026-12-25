"""Pi in RPC mode, as the node would start it: every command with an id of its own."""
import itertools, json, os

from agent import HOME, ROOT, Lines, built

PI = built("pi")
DOCS = f"{PI}/lib/node_modules/pi-monorepo/docs"
AGENT = f"{HOME}/.pi/agent"
os.makedirs(f"{AGENT}/extensions", exist_ok=True)
ids = itertools.count(1)


def models(base, key="saarthi-proxied"):
    """Pi's own two providers sent to `base`, models as they are."""
    json.dump({"providers": {"anthropic": {"baseUrl": base, "apiKey": key}, "openai": {"baseUrl": f"{base}/v1", "apiKey": key}}}, open(f"{AGENT}/models.json", "w"))


class Pi(Lines):
    def __init__(self, name, *more, env={}, model="anthropic/claude-sonnet-5", program=(), **kw):
        super().__init__(name, [*program, f"{PI}/bin/pi", "--mode", "rpc", "--model", model, *more], {"PI_OFFLINE": "1", **env}, **kw)

    def ask(self, kind, secs=30, **more):
        """A command and its response."""
        me = f"c{next(ids)}"
        self.say({"id": me, "type": kind, **more})
        r, _ = self.until(lambda v: v.get("type") == "response" and v.get("id") == me, secs)
        return r or {"success": None, "error": "no answer"}

    def turn(self, text, secs=60, **more):
        """A prompt and all that is said up to the end of its turn."""
        at = len(self.seen)
        r = self.ask("prompt", message=text, **more)
        if not r["success"]:
            return [r]
        _, to = self.until(lambda v: v.get("type") == "agent_settled", secs, at)
        return self.seen[at:to]


def kinds(events):
    """The types in order, the deltas left out and repeats folded."""
    out = []
    for v in events:
        k = v["type"]
        if k in ("message_start", "message_end"):
            k += ":" + v["message"]["role"]
        elif k == "message_update":
            k = "update:" + v["assistantMessageEvent"]["type"]
        elif k == "response":
            k += ":" + v["command"]
        elif k == "extension_ui_request":
            k = "ui:" + v["method"]
        if not out or out[-1] != k:
            out.append(k)
    return out


def reply(events):
    said = [v["message"] for v in events if v["type"] == "message_end" and v["message"]["role"] == "assistant"]
    return "".join(c.get("text", "") for c in said[-1]["content"]) if said else None


def results(events):
    return [(v["isError"], "".join(c.get("text", "") for c in v["result"]["content"])) for v in events if v["type"] == "tool_execution_end"]
