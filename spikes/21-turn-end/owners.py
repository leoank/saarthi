#!/usr/bin/env python3
"""How finished turns end in the transcripts already on this machine: counts only, no text.
owners.py [<projects directory>]. A turn runs from a prompt (or a background task's notice) to the line
before the next. It is `finished` when its last assistant line stopped with end_turn or stop_sequence,
`interrupted` when it holds the marker, else `open`. Lines a fork or a resume copied count once."""
import collections, glob, json, os, sys

root = sys.argv[1] if len(sys.argv) > 1 else os.path.expanduser("~/.claude/projects")
KEEP = {"user", "assistant", "system", "attachment"}
count, versions, after, what = (collections.Counter() for _ in range(4))
seen, files = set(), 0


def text(d):
    c = (d.get("message") or {}).get("content")
    return c if isinstance(c, str) else "\n".join(b.get("text", "") for b in c or [] if b.get("type") == "text")


def describe(d):
    """What kind of line it is, no more: a command's tag, a block's type."""
    if d["type"] in ("system", "attachment"):
        return d.get("subtype") or d["attachment"].get("type")
    t, c = text(d), (d.get("message") or {}).get("content")
    if d["type"] == "assistant":
        return "assistant" + (", api error" if d.get("isApiErrorMessage") else "")
    return "user, " + ("meta" if d.get("isMeta") else "summary" if d.get("isCompactSummary") else t.split(">")[0][:30] + ">" if t.startswith("<")
                       else "tool_result" if d.get("toolUseResult") is not None or isinstance(c, list) and any(b.get("type") == "tool_result" for b in c) else "marker" if t.startswith("[Request inter") else "text")


def starts(d):
    """A line that begins a turn: a prompt, or a notice claude takes as one; not a tool's result, a meta line or a command."""
    c = (d.get("message") or {}).get("content")
    if d["type"] != "user" or d.get("isMeta") or d.get("isCompactSummary") or d.get("toolUseResult") is not None:
        return False
    if isinstance(c, list) and any(b.get("type") == "tool_result" for b in c):
        return False
    t = text(d)
    return not t.startswith(("[Request interrupted", "<command-", "<local-command", "<bash-"))


def close(turn, kind, last):
    if not turn or not any(d["type"] == "assistant" for d in turn):
        count[kind, "no answer" + (", interrupted" if any(text(d).startswith("[Request interrupted") for d in turn if d["type"] == "user") else "")] += bool(turn)
        return
    says = [i for i, d in enumerate(turn) if d["type"] == "assistant"]
    items = says + [i for i, d in enumerate(turn) if describe(d) == "user, tool_result"]
    ends = [i for i, d in enumerate(turn) if d.get("subtype") == "turn_duration"]
    stop = (turn[says[-1]].get("message") or {}).get("stop_reason")
    state = ("interrupted" if any(d["type"] == "user" and text(d).startswith("[Request interrupted") for d in turn)
             else "api error" if turn[says[-1]].get("isApiErrorMessage")
             else "finished" if stop in ("end_turn", "stop_sequence") else f"open")
    if last and state == "open":
        state = "open, the file's last"
    how = "no turn_duration" if not ends else "turn_duration last" if ends[-1] > max(items) else "turn_duration, then more items"
    for e in ends:  # an answer after it with no user line between: what began it
        if any(d["type"] == "assistant" for d in turn[e + 1:]):
            what[" | ".join(dict.fromkeys(describe(d) for d in turn[e + 1:]))[:150]] += 1
    if len(ends) > 1:
        how += ", several"
    count[kind, state, how] += 1
    if state == "finished" and not ends:
        versions[kind, turn[says[-1]].get("version")] += 1
        after[kind, "last of file" if last else "not last", "stop_hook_summary" if any(d.get("subtype") == "stop_hook_summary" for d in turn) else "no stop_hook_summary"] += 1


for path in glob.glob(f"{root}/*/*.jsonl"):
    files += 1
    turn, kind = [], None
    for raw in open(path, errors="replace"):
        try:
            d = json.loads(raw)
        except ValueError:
            continue
        if d.get("type") not in KEEP or not d.get("uuid") or d.get("isSidechain") or d["uuid"] in seen:
            continue
        seen.add(d["uuid"])
        if starts(d) or d["type"] == "user" and turn and any(x.get("subtype") == "turn_duration" for x in turn):
            close(turn, kind, False)
            turn = []
        kind = d.get("entrypoint")
        turn.append(d)
    close(turn, kind, True)
print(files, "files")
for k, n in sorted(count.items(), key=lambda x: (str(x[0][0]), -x[1])):
    print(f"{n:7}", *k, sep="  ")
print("finished without a turn_duration, by place and version:")
for k, n in sorted(after.items(), key=str) + versions.most_common(12):
    print(f"{n:7}", *k, sep="  ")
print("an answer after a turn_duration with no user line between:")
for k, n in what.most_common(15):
    print(f"{n:7}", k)
