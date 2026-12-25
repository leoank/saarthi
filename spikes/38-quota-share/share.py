# EXP-20261225-q7x22b: does a window rise with the worth of the tokens. Reads a copy of the hub's record; prints numbers alone.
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
R = C.defaultdict(dict)
for t, m, v in d.execute("select time_ms, metric, value from health where node_id=? and metric like 'usage.%'", (A,)): R[t][m[6:]] = v
R = [(t / 1e3 - x.get('age_s', 0), x) for t, x in sorted(R.items())]
def windows(key):
    out = C.defaultdict(list)
    for t, x in R:
        z = x.get(key + '_resets_s')
        if z and key + '_pct' in x: out[round(z / 3600)].append((t, x[key + '_pct']))
    return {k: sorted(set(v)) for k, v in out.items()}
def corr(a, b):
    n = len(a); ma, mb = sum(a) / n, sum(b) / n
    c = sum((x - ma) * (y - mb) for x, y in zip(a, b)); return c / math.sqrt(sum((x - ma) ** 2 for x in a) * sum((y - mb) ** 2 for y in b) or 1)
groups = {'all': set(names.values()), **{k: {k} for k in names.values()}, 'both own logins': {k for k in names.values() if k.startswith('own')}}
for key, span in (('seven_day', 86400), ('five_hour', 1800)):
    W = windows(key); print('\n==', key, 'windows', len(W), 'readings', sum(map(len, W.values())))
    steps = []
    for k, v in sorted(W.items()):
        a = v[0]
        for b in v[1:]:
            if b[0] - a[0] >= span: steps.append((k, a[0], b[0], b[1] - a[1])); a = b
    print('steps of at least', span, 's:', len(steps))
    for g, who in groups.items():
        for what, i in (('worth', 3), ('all tokens', 4), ('output', 5)):
            u = [sum(m[i] for m in msgs if m[1] in who and s[1] < m[0] <= s[2]) for s in steps]
            if sum(u): print(f'  {g:26} {what:11} corr {corr(u, [s[3] for s in steps]):.2f}')
    for k, v in sorted(W.items()):
        if len(v) < 5: continue
        a, b = v[0], v[-1]; rise = b[1] - a[1]
        w = {g: sum(m[3] for m in msgs if m[1] in who and a[0] < m[0] <= b[0]) for g, who in groups.items()}
        if rise >= (3 if key == 'seven_day' else 20): print('  window', k, f'{(b[0] - a[0]) / 3600:5.1f} h, rise {rise:3.0f} | $ a percent:', {g: round(x / rise, 2) for g, x in w.items() if x})
