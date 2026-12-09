"""The run's small helpers, one per subcommand.

  helpers.py hooks <port> <out.jsonl>          a listener writing each hook's input
  helpers.py settings <port>                   a settings file posting every hook to it
  helpers.py keys <projects dir>               key names mentioning a suggestion, counted
  helpers.py transcripts <projects dir> <dir>  the line types of the sessions run in <dir>
"""

import collections
import json
import os
import sys
from http.server import BaseHTTPRequestHandler, HTTPServer


def hooks(port, out_path):
    out = open(out_path, "a")

    class Handler(BaseHTTPRequestHandler):
        def do_POST(self):
            body = self.rfile.read(int(self.headers.get("content-length", 0)))
            try:
                v = json.loads(body)
            except ValueError:
                v = {"raw": body[:2000].decode(errors="replace")}
            out.write(json.dumps(v) + "\n")
            out.flush()
            self.send_response(200)
            self.send_header("content-type", "application/json")
            self.end_headers()
            self.wfile.write(b"{}")

        def log_message(self, *a):
            pass

    HTTPServer(("127.0.0.1", int(port)), Handler).serve_forever()


def settings(port):
    url = f"http://127.0.0.1:{port}/hook"
    events = ["SessionStart", "UserPromptSubmit", "PreToolUse", "PostToolUse", "Notification", "Stop",
              "SubagentStop", "SessionEnd", "PreCompact"]
    print(json.dumps({"hooks": {e: [{"hooks": [{"type": "http", "url": url, "timeout": 10}]}] for e in events}}))


def keys(root):
    found = collections.Counter()
    lines = 0

    def walk(v, path):
        if isinstance(v, dict):
            for k, x in v.items():
                p = f"{path}.{k}"
                if "suggest" in k.lower():
                    found[p] += 1
                walk(x, p)
        elif isinstance(v, list):
            for x in v[:50]:
                walk(x, path + "[]")

    for d, _, files in os.walk(root):
        for f in files:
            if not f.endswith(".jsonl"):
                continue
            with open(os.path.join(d, f), errors="replace") as fh:
                for line in fh:
                    lines += 1
                    try:
                        v = json.loads(line)
                    except ValueError:
                        continue
                    walk(v, v.get("type", "?") if isinstance(v, dict) else "?")
    print(f"transcript lines read: {lines}")
    print(f"keys mentioning a suggestion: {len(found)}")
    for k, n in found.most_common():
        print(f"{n}\t{k}")


def transcripts(root, work):
    slug = "".join(c if c.isalnum() else "-" for c in os.path.realpath(work))
    for d in os.listdir(root):
        if not d.endswith(slug[-40:]):
            continue
        for f in sorted(os.listdir(os.path.join(root, d))):
            if not f.endswith(".jsonl"):
                continue
            types = collections.Counter()
            keys_ = collections.Counter()
            for line in open(os.path.join(root, d, f), errors="replace"):
                try:
                    v = json.loads(line)
                except ValueError:
                    continue
                types[v.get("type", "?")] += 1
                for k in v:
                    if "suggest" in k.lower():
                        keys_[k] += 1
            print(f, dict(types), dict(keys_))


def record(root, work):
    """The sessions run in <work>: each line's type, its tool calls (name and input keys),
    the keys of a tool result's toolUseResult, the permissionMode it carries, and any line
    mentioning a task notification or a background shell."""
    slug = "".join(c if c.isalnum() else "-" for c in os.path.realpath(work))
    for d in os.listdir(root):
        if not d.endswith(slug[-40:]):
            continue
        for f in sorted(os.listdir(os.path.join(root, d))):
            if not f.endswith(".jsonl"):
                continue
            print("==", f)
            for line in open(os.path.join(root, d, f), errors="replace"):
                try:
                    v = json.loads(line)
                except ValueError:
                    continue
                t = v.get("type", "?")
                bits = []
                if "permissionMode" in v:
                    bits.append(f"permissionMode={v['permissionMode']}")
                msg = v.get("message") if isinstance(v.get("message"), dict) else {}
                for b in msg.get("content", []) if isinstance(msg.get("content"), list) else []:
                    if b.get("type") == "tool_use":
                        bits.append(f"tool_use {b.get('name')} {sorted((b.get('input') or {}).keys())} bg={b.get('input', {}).get('run_in_background')}")
                    if b.get("type") == "tool_result":
                        c = b.get("content")
                        bits.append("tool_result " + (c if isinstance(c, str) else json.dumps(c))[:200].replace("\n", " "))
                r = v.get("toolUseResult")
                if isinstance(r, dict):
                    bits.append(f"toolUseResult keys {sorted(r.keys())}")
                low = line.lower()
                for word in ("task-notification", "backgroundtaskid", "shell_id", "bash_id", "background"):
                    if word in low:
                        bits.append(f"mentions {word}")
                if t not in ("attachment", "api-request-blob", "api-request", "api-request-route", "api-request-shape", "atis-latch", "file-history-snapshot"):
                    print(t, "; ".join(bits))


if __name__ == "__main__":
    cmd, *args = sys.argv[1:]
    {"hooks": hooks, "settings": settings, "keys": keys, "transcripts": transcripts, "record": record}[cmd](*args)
