import json,sys
t0=None
for l in open(sys.argv[1]+"/log.jsonl"):
    d=json.loads(l); t0=t0 or d["t"]; t=d["t"]-t0
    if d["ev"]=="line" and d["type"] in ("mode","permission-mode","atis-latch","api-request-route","api-request","api-request-shape","api-request-blob","last-prompt","ai-title","tools-used","file-history-snapshot","file-history-delta"): continue
    if d["ev"]=="line" and d["type"]=="attachment" and d["sub"] in ("total_tokens_reminder","hook_success","environment","model","deferred_tools_delta","agent_listing_delta","skill_listing","session_context","date","remote_session_change","auto_mode"): continue
    print(f"{t:7.2f}", d["ev"], *[f"{k}={d[k]}" for k in ("what","name","status","size","end","main","type","sub","blocks","stop","marker","meta","tag","summary","error","ms","origin","op","reply","text","background") if d.get(k) not in (None,"",False,[],0) and not (k=="main")], "" if d.get("main",True) else "SUBAGENT")
