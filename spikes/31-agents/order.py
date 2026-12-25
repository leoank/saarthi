#!/usr/bin/env python3
"""One session of run 2 in order: when, from where (hook, stream, registry), what. order.py <its directory>"""
import json,sys,os
root=sys.argv[1]
t0=None
for l in open(root+'/log.jsonl'):
    d=json.loads(l); t0=t0 or d['t']; b=d['body']; ev=d['ev']; s=''
    if ev=='hook':
        n=b['hook_event_name']
        if n in('PreToolUse','PostToolUse'): s=f"{n} {b.get('tool_name')} agent={str(b.get('agent_id'))[:6]}"
        else: s=n+' '+json.dumps({k:v for k,v in b.items() if k not in('session_id','transcript_path','cwd','hook_event_name','prompt_id','permission_mode','effort')})[:700]
    elif ev=='stream':
        ty=b.get('type')
        if ty in('assistant','user'):
            c=(b.get('message') or {}).get('content'); 
            s=f"{ty} parent={str(b.get('parent_tool_use_id'))[-6:]} "+('+'.join(x['type']+(':'+x.get('name','') if x['type']=='tool_use' else '') for x in c) if isinstance(c,list) else 'string '+c[:60]) + (' '+json.dumps(b.get('origin')) if b.get('origin') else '')
        elif ty=='system' and b.get('subtype')=='init': s='init'
        elif ty=='system' and b.get('subtype') in ('hook_started','hook_response'): continue
        else: s=ty+' '+json.dumps({k:(v if not isinstance(v,(str,dict)) or len(str(v))<160 else str(v)[:160]+'…') for k,v in b.items() if k not in('type','uuid','session_id','modelUsage','usage','permission_denials')})[:600]
    else: s=ev+' '+json.dumps(b)[:200]
    print(f"{d['t']-t0:6.1f} {ev[:3]} {s}")
