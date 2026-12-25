# EXP-20261225-q7x22b, fourth: tokens that did not come from the cache; a project's share by four weights, and what a learnt price of a percent foretells. Reads a copy of the hub's record; prints numbers alone.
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
    msgs.append((t / 1e3, names[acc], (n, s), (i * p[0] + o * p[1] + r * p[2] + w * p[3]) / 1e6, i + o + w, o, mo, r))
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
def corr(a, b):
    n = len(a); ma, mb = sum(a) / n, sum(b) / n
    c = sum((x - ma) * (y - mb) for x, y in zip(a, b)); return c / math.sqrt(sum((x - ma) ** 2 for x in a) * sum((y - mb) ** 2 for y in b) or 1)

cwd = {(n, s): c for n, s, c in d.execute('select node_id, id, cwd from sessions')}
folder = lambda k: '/'.join(cwd.get(k, '?').rstrip('/').split('/')[:7])          # worktrees of one repository together, mostly
kinds = {'worth': lambda m: m[3], 'fresh': lambda m: m[4], 'output': lambda m: m[5]}
length = {'five_hour': 5 * 3600, 'seven_day': 7 * 86400}
a = 'hub account 1'; worst = C.defaultdict(list)
for key in length:
    at = [(z, *max(E[a, key, z], key=lambda r: r[0])) for x, k, z in sorted(E) if x == a and k == key]
    print('==', key); rows = []
    for z, t, pct in at:
        use = [m for m in msgs if m[1] == a and z * 3600 - length[key] - 1800 < m[0] <= t]
        T = {k: sum(f(m) for m in use) or 1 for k, f in kinds.items()}
        by = C.defaultdict(lambda: C.Counter())
        for m in use:
            for k, f in kinds.items(): by[folder(m[2])][k] += f(m) / T[k] * pct
        top = sorted(by.values(), key=lambda c: -c['worth'])[:4]
        if pct >= 15: print(f'  reading {pct:3.0f}%, projects {len(by)}: points by worth/fresh/output', ' | '.join('%.0f/%.0f/%.0f' % (c['worth'], c['fresh'], c['output']) for c in top))
        for c in by.values():
            if c['worth'] >= 5: worst[key].append((c['worth'], c['output'], c['fresh']))
        rows.append((pct, sum(m[3] for m in use), C.Counter(m[6] for m in use).most_common(1)[0][0].replace('claude-', '') if use else '-'))
    w = worst[key]; print('  projects with 5 points or more:', len(w), '| by fresh against by worth, points off: mean %.1f, most %.1f' % (sum(abs(x[0] - x[2]) for x in w) / len(w), max(abs(x[0] - x[2]) for x in w)))
    big = [r for r in rows if r[0] >= 15]                                       # leave one out: a price of a percent learnt on the others
    off = [abs(r[1] / (sum(x[1] for x in big if x is not r) / sum(x[0] for x in big if x is not r)) - r[0]) / r[0] for r in big]
    print('  foretold with a price learnt on the other windows, off by:', ['%d%%' % (100 * o) for o in off]); print('  main model, $ a percent:', [(r[2], round(r[1] / r[0], 2)) for r in big])
st = []
for (x, k, z), v in E.items():
    if x != a or k != 'five_hour': continue
    v = sorted(v); b = v[0]
    for c in v[1:]:
        if c[1] - b[1] >= 3:
            u = [m for m in msgs if m[1] == a and b[0] < m[0] <= c[0]]
            st.append((c[1] - b[1], sum(m[3] for m in u), sum(m[4] for m in u), sum(m[7] for m in u), sum(m[5] for m in u))); b = c
for n, i in (('worth', 1), ('fresh', 2), ('from the cache', 3), ('output', 4)): print('steps', len(st), f'{n:15} corr %.2f' % corr([s[i] for s in st], [s[0] for s in st]))
for key in length:
    at = [(z, *max(E[a, key, z], key=lambda r: r[0])) for x, k, z in sorted(E) if x == a and k == key]
    for z, t, pct in at:
        if pct >= 15:
            u = [m for m in msgs if m[1] == a and z * 3600 - length[key] - 1800 < m[0] <= t]; print(f'  {key} {pct:3.0f}%: fresh {sum(m[4] for m in u) / 1e6:6.1f} M, cache {sum(m[7] for m in u) / 1e6:7.0f} M, fresh M a percent {sum(m[4] for m in u) / 1e6 / pct:.2f}')
u = [m for m in msgs if m[1] == a]; print('of worth, share of cache reads: %.0f%%' % (100 * sum(m[7] * price(m[6])[2] for m in u) / 1e6 / sum(m[3] for m in u)))
