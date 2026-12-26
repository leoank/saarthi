"""An MCP server on stdio with no tools: it writes down which of saarthi's variables it was started with."""
import json, os, sys
open(sys.argv[1], "w").write("".join(f"{k}={v}\n" for k, v in sorted(os.environ.items()) if k.startswith("SAARTHI")))
for line in sys.stdin:
    m = json.loads(line)
    if "id" not in m: continue
    said = {"initialize": {"protocolVersion": m.get("params", {}).get("protocolVersion"), "capabilities": {"tools": {}},
                           "serverInfo": {"name": "stub", "version": "0"}}, "tools/list": {"tools": []}}.get(m["method"], {})
    print(json.dumps({"jsonrpc": "2.0", "id": m["id"], "result": said}), flush=True)
