#!/usr/bin/env python3
"""An MCP server over stdio with one prompt and one tool; `mcp.py <seconds>` before it answers its first request."""
import json, sys, time

late = float(sys.argv[1]) if sys.argv[1:] else 0
for line in sys.stdin:
    r = json.loads(line)
    if "id" not in r:
        continue
    m = r["method"]
    if m == "initialize":
        time.sleep(late)
        out = {"protocolVersion": r["params"]["protocolVersion"], "capabilities": {"prompts": {}, "tools": {}}, "serverInfo": {"name": "notes", "version": "1"}}
    elif m == "prompts/list":
        out = {"prompts": [{"name": "recall", "title": "Recall", "description": "Recalls a note", "arguments": [{"name": "which", "description": "the note", "required": True}, {"name": "how", "required": False}]}]}
    elif m == "tools/list":
        out = {"tools": []}
    elif m == "prompts/get":
        out = {"messages": [{"role": "user", "content": {"type": "text", "text": "do: say recalled " + str(r["params"].get("arguments"))}}]}
    else:
        print(json.dumps({"jsonrpc": "2.0", "id": r["id"], "error": {"code": -32601, "message": "no"}}), flush=True)
        continue
    print(json.dumps({"jsonrpc": "2.0", "id": r["id"], "result": out}), flush=True)
