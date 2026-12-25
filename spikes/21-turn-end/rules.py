#!/usr/bin/env python3
"""The recorded arrivals of run-1.sh (rules.py <scratch dir>...): what the transcript held at each Stop and what
came after, then the rule for a turn's end replayed over them, with the lines read as the node reads them (every
500 ms, at ten phases of that) and each end checked against the turn's last item. Prints counts and times."""
import collections, glob, json, statistics, sys

POLL, WAIT = 0.5, 2.0


def load(path):
    ev = [json.loads(l) for l in open(path)]
    ev = [d for d in ev if d["ev"] != "line" or d["uuid"]]  # the lines the node keeps
    return sorted(ev, key=lambda d: d["t"])


def prompt(d):
    """A line that begins a turn: typed, sent, or a background task's notice; not a command, nor what a compaction writes."""
    return (d["ev"] == "line" and d["main"] and d["type"] == "user" and d["blocks"] == ["string"] and not d["meta"] and not d["summary"]
            and not d["tag"].startswith(("<command", "<local-command")))


def item(d):
    return d["ev"] == "line" and d["main"] and (prompt(d) or d["type"] == "assistant" or d["type"] == "user" and ("tool_result" in d["blocks"] or d["marker"]))


def turns(ev):
    """[(first item, last item, the hooks and results between this prompt and the next)], by the file's order."""
    L = [d for d in ev if d["ev"] == "line" and d["main"]]
    starts = [i for i, d in enumerate(L) if prompt(d)]
    out = []
    for n, i in enumerate(starts):
        mine = L[i: starts[n + 1] if n + 1 < len(starts) else None]
        out.append((L[i], [d for d in mine if item(d)][-1], mine))
    return out


def rule(ev, spawned, phase):
    """The ends of a session's turns as (time, how, the offset in the transcript they are said after)."""
    read = lambda t: (int((t - phase) / POLL) + 1) * POLL + phase  # when the tailer sees a line written at t
    now = [(d["t"], 1, d) for d in ev if d["ev"] in ("hook", "result", "status")]
    # a hook that ends a turn makes the tailer read what the file holds then: a short turn's Stop outruns the poll
    wakes = [(d["t"], d["size"]) for d in ev if d.get("name") in ("Stop", "StopFailure")]
    now += [(min([read(d["t"])] + [t for t, size in wakes if d["end"] <= size]), 0, d) for d in ev if d["ev"] == "line" and d["main"]]
    now += [(d["t"] + WAIT + 0.01, 2, {"ev": "wait"}) for d in ev if d["ev"] == "status" or d.get("name") == "Stop"]
    ends, open_, at, stop, failed, idle = [], False, 0, None, False, None

    def end(t, how):
        nonlocal open_, stop, failed, idle
        if open_:  # with no turn open the hooks' marks stay: they may have outrun the prompt's line
            ends.append((t, how, at))
            open_, stop, failed, idle = False, None, False, None
    for t, _, d in sorted(now, key=lambda x: x[:2]):
        if not spawned and open_ and stop and t > stop + WAIT:
            end(stop + WAIT, "possibly early")
        if not spawned and open_ and idle and not stop and not failed and t > idle + WAIT:
            end(idle + WAIT, "interrupted, by the registry")
        if d["ev"] == "line":
            if d["end"] <= at:
                continue  # read already, when a result came
            if prompt(d):
                end(t, "the next prompt")
                open_ = True
            at = d["end"]
            if not spawned:
                if d["sub"] == "turn_duration":
                    end(t, "turn_duration")
                elif d["marker"]:
                    end(t, "marker")
                elif d["error"] and failed:
                    end(t, "api error")
        elif d["ev"] == "result":  # read to the end of the file, then say it
            open_ = open_ or any(at < x["end"] <= d["size"] and prompt(x) for x in ev if x["ev"] == "line" and x["main"])
            at = max(at, d["size"])
            end(t, "result " + d["sub"] + (", error" if d["error"] else ""))
        elif d["ev"] == "status":
            idle = t if d["status"] == "idle" else None
        elif d.get("name") == "UserPromptSubmit":
            stop, failed, idle = None, False, None
        elif d.get("name") == "Stop":
            stop = t
        elif d.get("name") == "StopFailure":
            failed = True
        elif d.get("name") == "SessionEnd":
            at = max(at, d["size"])
            end(t, "the session's end")
    return ends


total, how, bad, early = collections.Counter(), collections.Counter(), [], 0
held, last_after, closing, trap, lag, poll_has = (collections.defaultdict(list) for _ in range(6))
for path in sorted(p for d in sys.argv[1:] for p in glob.glob(f"{d}/*/log.jsonl")):
    name = path.split("/")[-2]
    kind, spawned, ev = name.split("-")[0], name.startswith("spawned"), load(path)
    T = turns(ev)
    total[kind] += len(T)
    for d in ev:  # at each Stop
        if d["ev"] != "hook" or d["name"] != "Stop":
            continue
        mine = next(t for t in reversed(T) if t[0]["end"] <= d["size"])
        reply = [x for x in mine[2] if x["type"] == "assistant" and x["text"] == d["reply"]]
        held[kind].append(bool(reply) and reply[-1]["end"] <= d["size"])
        after = [x for x in mine[2] if x["end"] > d["size"] and x["uuid"]]
        last_after[kind].append(bool(after))
        td = [x for x in mine[2] if x["sub"] == "turn_duration"]
        closing[kind].append(1000 * (td[0]["t"] - d["t"]) if td else None)
        before = [x for x in ev if x["ev"] == "line" and x["main"] and x["type"] == "assistant" and x["end"] < mine[0]["end"] and x["text"] == d["reply"]]
        trap[kind].append(bool(before) and not held[kind][-1])
    for p in range(10):
        ends = rule(ev, spawned, p * POLL / 10)
        for n, (first, last, mine) in enumerate(T):
            nxt = T[n + 1][0]["end"] if n + 1 < len(T) else 1 << 60
            got = [e for e in ends if first["end"] <= e[2] < nxt]
            ok = len(got) == 1 and got[0][2] >= last["end"]
            if not ok:
                bad.append((name, n, p, got, last["end"]))
            for e in got:
                how[kind, e[1]] += 1
                lag[kind, e[1]].append(1000 * (e[0] - last["t"]))
        for e in ends:
            if not any(f["end"] <= e[2] for f, _, _ in T):
                bad.append((name, "an end before any turn", e))
print("turns:", dict(total), sum(total.values()))
for k in total:
    ms = [x for x in closing[k] if x is not None]
    print(f"{k}: {len(held[k])} Stops; the reply's line in the file already at {sum(held[k])}; a line with a uuid still to come at {sum(last_after[k])}; "
          f"turn_duration after {len(ms)}" + (f", {min(ms):.0f} to {max(ms):.0f} ms after the hook, median {statistics.median(ms):.0f}" if ms else "")
          + f"; an earlier answer with the same text and this one not there yet: {sum(trap[k])}")
print("the rule, over ten phases of the poll: how each turn's end was known, and ms from the last item's writing to the end being said (median, most)")
for (k, h), n in sorted(how.items()):
    print(f"  {k}: {h}: {n / 10:g} turns, {statistics.median(lag[k, h]):.0f}, {max(lag[k, h]):.0f}")
print(f"turns misplaced or ended other than once: {len(bad)} of {10 * sum(total.values())}", *bad[:12], sep="\n  ")
