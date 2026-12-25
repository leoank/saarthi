# EXP-20261225-q7x22b, second: the readings of sessions whose account is known (rate_limit events). Reads a copy of the hub's record; prints numbers alone.
import collections as C, json, math, os, sqlite3, sys
d = sqlite3.connect('file:' + os.path.expanduser(sys.argv[1]) + '?mode=ro', uri=True)
# dollars per million: input, output, cache read, cache write (5 min), as crates/proto/src/prices.rs has them
P = {'fable-5-2': (8, 40, .2, 10), 'fable-5-1': (10, 50, .25, 12.5), 'opus-5-6': (4, 20, .2, 5), 'opus-5-5': (4, 20, .2, 5), 'opus-4-8': (5, 25, .5, 6.25),
     'sonnet-5-6': (2, 10, .1, 2.5), 'sonnet-5-5': (2, 10, .1, 2.5), 'haiku-5-5': (.1, .5, .01, .125), 'haiku-4-5': (1, 5, .1, 1.25)}
price = lambda m: next((p for k, p in P.items() if k in m), (0, 0, 0, 0))
A = d.execute("select node_id from health where metric='usage.seven_day_pct' limit 1").fetchone()[0]
served = dict(d.execute('select request_id, claude_token from answer_accounts'))
own = {(n, s): t for n, s, t in d.execute('select node_id, id, claude_token from sessions')}
seen, msgs, names = set(), [], {}
for n, s, m, t, mo, i, o, r, w, q in d.execute('select node_id,session_id,message_id,time_ms,model,input,output,cache_read,cache_write,request_id from usage_messages order by time_ms'):
    if m in seen: continue
    seen.add(m)
    acc = served.get(q) or own.get((n, s)) or ('own login, this machine' if n == A else 'own login, others')
    names.setdefault(acc, acc if acc.startswith('own') else 'hub account %d' % (sum(k.startswith('hub') for k in names.values()) + 1))
    p = price(mo)
    msgs.append((t / 1e3, names[acc], (n, s), (i * p[0] + o * p[1] + r * p[2] + w * p[3]) / 1e6, i + o + r + w, o, mo))
print('messages once over forks', len(msgs), '| worth by account:', {k: round(sum(x[3] for x in msgs if x[1] == k)) for k in names.values()})

keys = C.Counter()
def walk(x, at=''):
    for k, v in x.items():
        keys[at + k + (':' + type(v).__name__ if not isinstance(v, (dict, bool)) else '')] += 1
        if isinstance(v, dict): walk(v, at + k + '.')
E = C.defaultdict(list)
for n, s, t, p in d.execute("select node_id, session_id, time_ms, payload from events where kind='rate_limit' order by time_ms"):
    v = json.loads(p); walk(v)
    a = names.get(own.get((n, s)) or ('own login, this machine' if n == A else 'own login, others'), 'unknown')
    w = v.get('unifiedWindows') or {}
    for k in ('five_hour', 'seven_day'):
        if w.get(k): E[a, k, round(w[k]['resetsAt'] / 3600)].append((t / 1e3, 100 * w[k]['utilization']))
print('keys', dict(keys))
print('readings by account', C.Counter(a for a, k, _ in E for _ in E[a, k, _]))
def corr(a, b):
    n = len(a); ma, mb = sum(a) / n, sum(b) / n
    c = sum((x - ma) * (y - mb) for x, y in zip(a, b)); return c / math.sqrt(sum((x - ma) ** 2 for x in a) * sum((y - mb) ** 2 for y in b) or 1)
length = {'five_hour': 5 * 3600, 'seven_day': 7 * 86400}
for key in length:
    for a in sorted({x for x, k, _ in E if k == key}):
        at = [(z, *max(E[a, key, z], key=lambda r: r[0])) for x, k, z in sorted(E) if x == a and k == key]
        rows = []
        for z, t, pct in at:                       # from the window's beginning to its last reading
            use = [m for m in msgs if m[1] == a and z * 3600 - length[key] - 1800 < m[0] <= t]
            rows.append((pct, sum(m[3] for m in use), sum(m[4] for m in use), sum(m[5] for m in use), len(E[a, key, z]), len({m[2] for m in use})))
        print(f'\n== {key}, {a}: {len(rows)} windows')
        if len(rows) > 2:
            for what, i in (('worth', 1), ('all tokens', 2), ('output', 3)): print(f'   {what:11} corr with the reading {corr([r[i] for r in rows], [r[0] for r in rows]):.2f}')
        for r in rows[:40]: print(f'   reading {r[0]:5.1f}% | ${r[1]:7.1f} | $ a percent {r[1] / r[0] if r[0] else 0:6.2f} | sessions {r[5]:3} | readings {r[4]}')
