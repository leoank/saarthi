#!/usr/bin/env python3
"""EXP stats: what a session's transcript gives for per-project statistics, read from this
machine's Claude Code transcripts (the lines the hub also records). For each main transcript
(not a subagent's) it computes, by project directory: sessions, tokens (input, cache read,
cache creation, output) counted once per API message, by model; turns (a person's prompt to
the next prompt), each turn's wall time, its API messages, tool calls and tokens; and the
wall time of sessions. It also counts how often an assistant message repeats its usage over
several lines, how much sidechain (subagent) usage there is, and which lines name the
account. Prints a summary and one ===RESULT=== line. No message text leaves this machine;
the summary names project directories by a hash.
Usage: stats-run.py <claude config dir> <out dir> [--days N]"""
import collections, hashlib, json, os, sys, time
from datetime import datetime

cfg, out = sys.argv[1], sys.argv[2]
days = int(sys.argv[sys.argv.index('--days') + 1]) if '--days' in sys.argv else 30
since = time.time() - days * 86400
os.makedirs(out, exist_ok=True)  # live/ beside the script, gitignored

def ts(s):
    return datetime.fromisoformat(s.replace('Z', '+00:00')).timestamp()

def h(s):
    return hashlib.sha256(s.encode()).hexdigest()[:8]

proj = collections.defaultdict(lambda: collections.Counter())
models = collections.defaultdict(collections.Counter)
turns = []
dup_lines = dup_msgs = side_msgs = main_msgs = 0
owner_lines = route_lines = sessions_seen = 0
no_cwd = 0
turn_gap_idle = []
for root, _, files in os.walk(os.path.join(cfg, 'projects')):
    if os.sep + 'memory' in root:
        continue
    sub = '/subagents' in root
    for f in files:
        if not f.endswith('.jsonl'):
            continue
        p = os.path.join(root, f)
        if os.path.getmtime(p) < since:
            continue
        msgs = {}
        cwd = None
        prompts = []
        first = last = None
        try:
            lines = open(p, errors='replace').read().splitlines()
        except OSError:
            continue
        if not sub:
            sessions_seen += 1
        for l in lines:
            try:
                d = json.loads(l)
            except ValueError:
                continue
            t = d.get('type')
            if t == 'session-owner':
                owner_lines += 1
            if t == 'api-request-route':
                route_lines += 1
            if d.get('cwd') and not cwd:
                cwd = d['cwd']
            if 'timestamp' in d and t in ('user', 'assistant'):
                x = ts(d['timestamp'])
                first = x if first is None else min(first, x)
                last = x if last is None else max(last, x)
            if t == 'user' and not d.get('isSidechain') and isinstance(d.get('message', {}).get('content'), str) \
                    and not d['message']['content'].startswith('<'):
                prompts.append(ts(d['timestamp']))
            if t == 'assistant':
                m = d.get('message', {})
                mid = m.get('id')
                if not mid or 'usage' not in m:
                    continue
                if mid in msgs:
                    dup_lines += 1
                    msgs[mid]['blocks'] += 1
                    msgs[mid]['tools'] += sum(1 for c in m.get('content', []) if c.get('type') == 'tool_use')
                    continue
                u = m['usage']
                msgs[mid] = dict(t=ts(d['timestamp']), model=m.get('model'), side=sub or bool(d.get('isSidechain')),
                                 i=u.get('input_tokens') or 0, cr=u.get('cache_read_input_tokens') or 0,
                                 cc=u.get('cache_creation_input_tokens') or 0, o=u.get('output_tokens') or 0,
                                 blocks=1, effort=d.get('effort'),
                                 tools=sum(1 for c in m.get('content', []) if c.get('type') == 'tool_use'))
        if not cwd:
            no_cwd += 1
            continue
        key = h(cwd)
        dup_msgs += sum(1 for m in msgs.values() if m['blocks'] > 1)
        pc = proj[key]
        if sub:
            for m in msgs.values():
                side_msgs += 1
                for k in ('i', 'cr', 'cc', 'o'):
                    pc['side_' + k] += m[k]
                    models[m['model']][k] += m[k]
            continue
        pc['sessions'] += 1
        if first is not None:
            pc['wall_s'] += last - first
        for m in msgs.values():
            if m['side']:
                side_msgs += 1
            else:
                main_msgs += 1
            for k in ('i', 'cr', 'cc', 'o'):
                pc[k] += m[k]
                models[m['model']][k] += m[k]
            pc['msgs'] += 1
        # turns: from each prompt to the next prompt (or the session's last message)
        bounds = sorted(prompts) + [float('inf')]
        for a, b in zip(bounds, bounds[1:]):
            inside = [m for m in msgs.values() if a <= m['t'] < b]
            if not inside:
                continue
            end = max(m['t'] for m in inside)
            turns.append(dict(project=key, secs=end - a, msgs=len(inside), tools=sum(m['tools'] for m in inside),
                              out=sum(m['o'] for m in inside), cr=sum(m['cr'] for m in inside),
                              models=sorted({m['model'] for m in inside}), effort=sorted({str(m['effort']) for m in inside})))

def pct(xs, q):
    xs = sorted(xs)
    return xs[min(len(xs) - 1, int(q * len(xs)))] if xs else 0

with open(os.path.join(out, 'summary.txt'), 'w') as s:
    def say(*a):
        print(*a); print(*a, file=s)
    say(f'transcripts read: {sessions_seen} (last {days} days), without a cwd: {no_cwd}')
    say(f'assistant API messages: main {main_msgs}, sidechain {side_msgs}; messages spread over >1 line: {dup_msgs} '
        f'({dup_lines} repeated lines carrying the same usage)')
    say(f'lines naming an account: session-owner {owner_lines}, api-request-route {route_lines}')
    say('by project (hashed): sessions, wall hours, messages, input, cache read, cache create, output')
    for k, c in sorted(proj.items(), key=lambda kv: -kv[1]['o'])[:12]:
        say(f"  {k} {c['sessions']:4d} {c['wall_s']/3600:7.1f}h {c['msgs']:6d} {c['i']:9d} {c['cr']:12d} {c['cc']:10d} {c['o']:9d}")
    tot = lambda pre: sum(c[pre + k] for c in proj.values() for k in ('i', 'cc', 'o'))
    say(f"subagent share of input+cache-create+output tokens: {tot('side_') / max(1, tot('') + tot('side_')):.1%}; "
        f"of output: {sum(c['side_o'] for c in proj.values()) / max(1, sum(c['o'] + c['side_o'] for c in proj.values())):.1%}")
    worst = max(proj.values(), key=lambda c: c['side_o'] / max(1, c['o'] + c['side_o']))
    say(f"largest subagent share of a project's output: {worst['side_o'] / max(1, worst['o'] + worst['side_o']):.1%}")
    act = sum(t['secs'] for t in turns) / 3600
    wall = sum(c['wall_s'] for c in proj.values()) / 3600
    say(f'active hours (sum of turns) {act:.1f} against wall hours (first to last message) {wall:.1f}')
    say('by model: input, cache read, cache create, output')
    for k, c in models.items():
        say(f"  {k}: {c['i']} {c['cr']} {c['cc']} {c['o']}")
    secs = [t['secs'] for t in turns]
    say(f'turns: {len(turns)}; seconds p50 {pct(secs,.5):.0f} p90 {pct(secs,.9):.0f} max {max(secs or [0]):.0f}; '
        f'messages p50 {pct([t["msgs"] for t in turns],.5)} p90 {pct([t["msgs"] for t in turns],.9)}; '
        f'tool calls p90 {pct([t["tools"] for t in turns],.9)}; output tokens p90 {pct([t["out"] for t in turns],.9)}')
    long = [t for t in turns if t['secs'] > 3600]
    say(f'turns over an hour: {len(long)} (a prompt answered after a long idle wait inflates these)')
print('===RESULT=== ' + json.dumps(dict(transcripts=sessions_seen, turns=len(turns), dup_msgs=dup_msgs,
                                       side_msgs=side_msgs, owner_lines=owner_lines)))
