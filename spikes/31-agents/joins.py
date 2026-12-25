#!/usr/bin/env python3
"""EXP-20261225-8eskt4, run 1, the last part: what joins an agent to its calls, a notification to a report, and a prompt
typed during a turn to a line. Counts alone."""
import collections,glob,json,os,re
C=collections.Counter
R=os.environ.get("PROJECTS",os.path.expanduser("~/.claude/projects"))
v=C();f=C();sf=C();res=C();gap=C();same=C();lat=[];nt=C();trig=C();perm=C();summ=C();us=C()
def tx(c): return c if isinstance(c,str) else "\n".join(b.get('text','') for b in c if isinstance(b,dict)) if isinstance(c,list) else ''
for p in glob.glob(R+'/*/*.jsonl'):
    subs={re.sub('^agent-','',os.path.basename(x)[:-6]):x for x in glob.glob(p[:-6]+'/subagents/**/*.jsonl',recursive=True)}
    calls={}; notif=collections.defaultdict(list); hand=collections.defaultdict(list)
    for raw in open(p,errors='replace'):
        try:d=json.loads(raw)
        except ValueError: continue
        m=(d.get('message') or {}).get('content')
        for b in m if isinstance(m,list) else []:
            if not isinstance(b,dict): continue
            if b.get('type')=='tool_use' and b['name']=='Agent': calls[b['id']]=d
            if b.get('type')=='tool_result' and b.get('tool_use_id') in calls:
                t=tx(b.get('content'))
                res[(d.get('version'),'dict' if isinstance(d.get('toolUseResult'),dict) else type(d.get('toolUseResult')).__name__, 'names an agentId' if re.search(r'agentId: \w+',t) else 'no id in text', 'error' if b.get('is_error') else '', ','.join(k for k in d if k not in('message','uuid','parentUuid','timestamp','cwd','sessionId','gitBranch','version','type','userType','entrypoint','isSidechain')))]+=1
        a=d.get('attachment') or {}
        t=tx(m) if d.get('type')=='user' else tx(a.get('prompt')) if a.get('type')=='queued_command' else ''
        if '<task-notification>' in t[:300]:
            i=re.search('<task-id>([^<]+)',t); u=re.search('<tool-use-id>([^<]+)',t); r=re.search('<result>(.*)</result>',t,re.S)
            if i and i.group(1) in subs:
                nt[('has tool-use-id' if u else 'no tool-use-id','of a call here' if u and u.group(1) in calls else 'of none','status '+str(re.findall('<status>([^<]+)',t)))]+=1
                s=re.findall('<summary>([^<]*)',t)
                summ[re.sub(r'"[^"]*"','"…"',s[0])[:60] if s else 'none']+=1
                for tag in re.findall('<usage>(.*?)</usage>',t,re.S): us[','.join(re.findall('<([a-z_]+)>',tag))]+=1
                notif[i.group(1)].append((r.group(1).strip() if r else None))
        o=d.get('origin') or a.get('origin') or {}
        if isinstance(o,dict) and o.get('kind')=='peer':
            hand[o.get('senderTaskId')].append((o.get('body') or '').strip())
    for a,r in notif.items():
        for x in r: gap[('result text' if x else 'no result', 'same as a report' if x and x in hand.get(a,[]) else 'not a report' , 'the agent sent reports' if hand.get(a) else 'no report')]+=1
    for a,x in subs.items():
        L=[json.loads(l) for l in open(x)]
        sf[','.join(k for k in sorted(set().union(*[set(d) for d in L[:3]])) )]+=1
        v[L[0].get('version')]+=1
        d0=L[0]; u=d0.get('sourceToolUseID') or d0.get('toolUseId')
        trig[tuple(k for k in L[0] if 'ool' in k or 'arent' in k or 'gent' in k)]+=1
for n,c in(('agents by version',v),('Agent result lines',res),('notifications of agents',nt),('summary',summ),('usage',us),('notification result against report',gap),('first lines fields',sf),('first line pointers',trig)):
    print('\n==',n); [print(f'{x:5}',k) for k,x in c.most_common(25)]

def tx(c): return c if isinstance(c,str) else "\n".join(b.get('text','') for b in c if isinstance(b,dict)) if isinstance(c,list) else ''
types=C(); cmp=C(); order=C(); att=C(); hashty=C(); sender=C(); wait=C(); bgkinds=C(); human=C(); after=C(); fin=C()
for p in glob.glob(R+'/*/*.jsonl'):
    subs={re.sub('^agent-','',os.path.basename(x)[:-6]):x for x in glob.glob(p[:-6]+'/subagents/**/*.jsonl',recursive=True)}
    L=[]
    for raw in open(p,errors='replace'):
        try:L.append(json.loads(raw))
        except ValueError: pass
    uuids={d.get('uuid') for d in L}
    last=None; hb={}; seen=[]
    for i,d in enumerate(L):
        types[d.get('type')]+=1
        if d.get('hash') is not None or 'hash' in d: hashty[(d.get('type'),','.join(sorted(d)))]+=1
        a=d.get('attachment') or {}
        if d.get('type')=='attachment': att[a.get('type')]+=1
        o=d.get('origin') or a.get('origin') or {}
        o=o if isinstance(o,dict) else {}
        m=(d.get('message') or {}).get('content')
        t=tx(m) if d.get('type')=='user' else tx(a.get('prompt')) if a.get('type')=='queued_command' else ''
        if o.get('kind')=='peer': seen.append((o.get('senderTaskId'),(o.get('handbackReportText') or o.get('body') or ''),i)); sender[('body==report' if o.get('body')==o.get('handbackReportText') else 'body differs' if o.get('handbackReportText') else 'no report text', 'report text in line' if (o.get('handbackReportText') or '~')[:200] in t else 'body in line' if (o.get('body') or '~')[:200] in t else 'neither')]+=1
        if '<task-notification>' in t[:300]:
            k=re.search('<task-id>([^<]+)',t); r=re.search('<result>(.*)</result>',t,re.S)
            if k and k.group(1) in subs:
                near=[x for x in seen if x[0]==k.group(1)]
                x=r.group(1).strip() if r else None
                rep=near[-1][1].strip() if near else None
                c='no result' if x is None else 'no report before' if rep is None else 'equal' if x==rep else 'report contains it' if x and x in rep else 'result contains report' if rep and rep in x else 'different'
                cmp[(c, 'short' if x and len(x)<300 else 'long' if x else '', 'waiting' if 'is waiting on' in t else '')]+=1
        if a.get('type')=='queued_command' and o.get('kind')=='human':
            nxt=next((e for e in L[i+1:] if e.get('type') in('assistant','user')),{})
            human[(d.get('version'), 'isMeta' if a.get('isMeta') else '', 'images' if isinstance(a.get('prompt'),list) else 'text', 'then '+str(nxt.get('type')), 'uuid kept' if d.get('uuid') else '')]+=1
for n,c in(('line types',types),('hash lines',hashty),('attachments',att),('peer body',sender),('notification against the report before',cmp),('typed while it works',human)):
    print('\n==',n); [print(f'{x:6}',k) for k,x in c.most_common(45)]
