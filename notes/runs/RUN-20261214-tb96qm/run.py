#!/usr/bin/env python3
"""RUN-20261214-tb96qm (EXP-20261214-rkr6pb): the statistics migration on real lines. Loads
this machine's Claude Code transcripts of the last 30 days into an `events` table as the
node sends them (uuid lines of the kept kinds, a subagent's under its parent session), runs
the migration's tables and triggers over them, counts what the triggers kept against an
independent count (first line per message and session), then empties the tables, runs the
migration's backfill, and says whether it gives the same rows and how long it took.
Usage: run.py crates/hub/migrations/0026_usage_stats.sql"""
import json, os, sqlite3, sys, time, collections
mig = open(sys.argv[1]).read()
cfg = os.path.expanduser('~/.claude/projects')
since = time.time() - 30*86400
db = sqlite3.connect(':memory:')
db.execute("CREATE TABLE events (node_id TEXT, seq INTEGER, session_id TEXT, time_ms INTEGER, source TEXT, kind TEXT, payload TEXT, line_id TEXT)")
# the migration's tables and triggers, without the label rules (they need nothing else)
db.executescript(mig[:mig.find('-- What the hub already holds')])
KEPT = {'user', 'assistant', 'system', 'attachment'}
seq = 0; n_lines = 0
expect = collections.Counter(); seen = set()
for root, _, files in os.walk(cfg):
    if os.sep + 'memory' in root: continue
    for f in files:
        if not f.endswith('.jsonl'): continue
        p = os.path.join(root, f)
        if os.path.getmtime(p) < since: continue
        # the node sends a subagent's lines under its parent session's id
        sid = root.split('/')[-2] if root.endswith('/subagents') else f[:-6]
        for l in open(p, errors='replace'):
            try: d = json.loads(l)
            except ValueError: continue
            if d.get('type') not in KEPT or 'uuid' not in d: continue
            seq += 1; n_lines += 1
            db.execute("INSERT INTO events VALUES ('n', ?, ?, 0, 'EVENT_SOURCE_TRANSCRIPT', ?, ?, ?)", (seq, sid, d['type'], l.strip(), d['uuid']))
            m = d.get('message', {})
            if d['type'] == 'assistant' and 'usage' in m and m.get('id') and not str(m.get('model','')).startswith('<'):
                k = (sid, m['id'])
                if k not in seen:
                    seen.add(k); u = m['usage']
                    expect['messages'] += 1; expect['output'] += 0
                    for a, b in [('input','input_tokens'),('cache_read','cache_read_input_tokens'),('cache_write','cache_creation_input_tokens')]:
                        expect[a] += u.get(b) or 0
got = dict(zip(['messages','input','cache_read','cache_write','output','tool_uses','sidechain'],
    db.execute("SELECT count(*), sum(input), sum(cache_read), sum(cache_write), sum(output), sum(tool_uses), sum(sidechain) FROM usage_messages").fetchone()))
prompts = db.execute("SELECT count(*) FROM session_prompts").fetchone()[0]
bad_t = db.execute("SELECT count(*) FROM usage_messages WHERE time_ms < 1700000000000").fetchone()[0]
print('lines', n_lines, 'triggers:', got, 'prompts', prompts, 'messages with no timestamp', bad_t)
print('expected (first line per message):', dict(expect))
live = db.execute("SELECT * FROM usage_messages ORDER BY session_id, message_id").fetchall()
lp = db.execute("SELECT * FROM session_prompts ORDER BY session_id, line_id").fetchall()
db.executescript("DELETE FROM usage_messages; DELETE FROM session_prompts;")
t0 = time.time()
db.executescript(mig[mig.find('-- What the hub already holds'):mig.find('-- Labels given by directory')])
print('backfill took %.1fs; same rows as the triggers:' % (time.time()-t0),
      db.execute("SELECT * FROM usage_messages ORDER BY session_id, message_id").fetchall() == live,
      db.execute("SELECT * FROM session_prompts ORDER BY session_id, line_id").fetchall() == lp)
