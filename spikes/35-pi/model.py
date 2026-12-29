#!/usr/bin/env python3
"""A stand-in for a model's API on loopback: Anthropic's messages, OpenAI's chat completions and responses, and Gemini's
streamGenerateContent, all streamed. It thinks nothing: it does what the last prompt with a `do:` in it says, one step an answer,
so what an agent does with the answers is the agent's own.

    model.py <port> <log.jsonl> [--key <the only credential it takes>]

    do: say hello ;; tool bash {"command": "ls"} && tool read {"path": "a"} ;; slow 5 going on ;; echo
    a step may begin with `fail <status> <times> |` (so many answers of that status first), `think <text> |` or `big <tokens> |`
    (what the answer says the prompt was). `echo` says what the last tools returned; so does whatever comes after the last step."""
import http.server, json, os, re, sys, threading, time

args = sys.argv[1:]
KEY = args.pop(args.index("--key") + 1) if "--key" in args else None
port, log = int(args[0]), open(args[1], "a", buffering=1)
failed, lock, count = {}, threading.Lock(), [0]


def text(content):
    if isinstance(content, str):
        return content
    return "\n".join(c.get("text") or c.get("output") or "" for c in content or [] if isinstance(c, dict))


def turns(path, b):
    """The conversation in one shape: (`user`|`assistant`|`tool`, text)."""
    out = []
    if path.endswith("/messages"):
        for m in b["messages"]:
            c = m["content"] if isinstance(m["content"], list) else [{"type": "text", "text": m["content"]}]
            results = [x for x in c if x["type"] == "tool_result"]
            out += [("tool", ("error: " if x.get("is_error") else "") + text(x.get("content"))) for x in results]
            said = text([x for x in c if x["type"] == "text"])
            if m["role"] == "assistant" or said:
                out.append((m["role"], said))
    elif path.endswith("/completions"):
        out = [(m["role"], text(m.get("content"))) for m in b["messages"]]
    elif path.endswith("/responses"):
        for m in [{"role": "user", "content": b["input"]}] if isinstance(b["input"], str) else b["input"]:
            kind = m.get("type", "message")
            if kind in ("function_call", "custom_tool_call", "local_shell_call"):
                if not out or out[-1][0] != "assistant":
                    out.append(("assistant", ""))
            elif kind.endswith("_output"):
                out.append(("tool", text(m["output"])))
            elif kind == "message":
                out.append((m["role"], text(m["content"])))
    else:
        for m in b["contents"]:
            results = [p["functionResponse"] for p in m["parts"] if "functionResponse" in p]
            out += [("tool", json.dumps(r["response"])) for r in results]
            if not results:
                out.append(({"model": "assistant"}.get(m.get("role"), "user"), text(m["parts"])))
    return out


def plan(said):
    """What to answer: (failures first, [think], [say], [(tool, input)], seconds, input tokens)."""
    at = max((i for i, (who, t) in enumerate(said) if who == "user" and "do:" in t), default=None)
    results = []
    for who, t in reversed(said):
        if who != "tool":
            break
        results.insert(0, t)
    back = "the tools said: " + " | ".join(r.strip()[:400] for r in results) if results else "nothing to do"
    step = "echo"
    if at is not None:
        steps = [s.strip() for s in re.sub(r"\s*</?[a-z_-]+>\s*$", "", said[at][1].split("do:", 1)[1].strip()).split(";;")]
        n = sum(who == "assistant" for who, _ in said[at:])
        step = steps[n] if n < len(steps) else "echo"
    if "Additional focus: SLOWLY" in said[-1][1]:  # `/compact SLOWLY` of Pi's
        return {"fail": None, "think": "", "say": "a summary", "tools": [], "secs": 5, "input": 100, "step": "a summary"}
    key, r = f"{at} {step}", {"fail": None, "think": "", "say": "", "tools": [], "secs": 0, "input": 100 * len(said), "step": step}
    while m := re.match(r"(fail|think|big) ([^|]*)\|\s*(.*)", step, re.S):
        what, arg, step = m.groups()
        if what == "fail":
            code, times = arg.split()
            with lock:
                failed[key] = failed.get(key, 0) + 1
                if failed[key] <= int(times):
                    r["fail"] = int(code)
        elif what == "think":
            r["think"] = arg.strip()
        else:
            r["input"] = int(arg)
    if step.startswith("tool "):
        for t in step.split(" && "):
            _, name, given = t.split(" ", 2)
            r["tools"].append((name, json.loads(given)))
    elif step.startswith("slow "):
        _, secs, r["say"] = step.split(" ", 2)
        r["secs"] = float(secs)
    else:
        r["say"] = back if step == "echo" else step.removeprefix("say ")
    return r


class H(http.server.BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def log_message(self, *_):
        pass

    def credential(self):
        for h in ("x-api-key", "x-goog-api-key", "authorization"):
            if v := self.headers.get(h):
                return h, v
        return None, ""

    def give(self, code, body, **headers):
        data = json.dumps(body).encode()
        self.send_response(code)
        for k, v in {"content-type": "application/json", "content-length": str(len(data)), "request-id": f"req_{count[0]}", **headers}.items():
            self.send_header(k.replace("_", "-"), v)
        self.end_headers()
        self.wfile.write(data)

    def do_GET(self):
        log.write(json.dumps({"get": self.path, "credential": self.credential()}) + "\n")
        if "/wham/" in self.path:  # Codex's backend: this workspace has nothing to say
            return self.give(200, {})
        self.give(200, {"object": "list", "data": [{"id": "stand-in", "object": "model"}]})

    def do_POST(self):
        raw = self.rfile.read(int(self.headers.get("content-length") or 0)) if "chunked" not in self.headers.get("transfer-encoding", "") else self.chunks()
        path = self.path.split("?")[0]
        count[0] += 1
        entry = {"n": count[0], "t": round(time.time(), 2), "path": self.path, "credential": self.credential(), "agent": self.headers.get("user-agent", ""),
                 "headers": sorted(k.lower() for k in self.headers)}
        try:
            b = json.loads(raw)
            if "session_id" in self.headers or "session-id" in self.headers:
                entry["session"] = self.headers.get("session_id") or self.headers.get("session-id")
            if KEY and KEY not in self.credential()[1]:
                log.write(json.dumps(entry | {"answer": 401}) + "\n")
                return self.give(401, {"type": "error", "error": {"type": "authentication_error", "message": "invalid x-api-key"}})
            said = turns(path, b)
            r = plan(said)
        except Exception as e:
            log.write(json.dumps(entry | {"answer": 404, "why": repr(e), "body": raw[:300].decode(errors="replace")}) + "\n")
            return self.give(404, {"error": {"message": f"the stand-in does not know this: {e!r}", "type": "not_found_error"}})
        tools = [t.get("name") or t.get("function", {}).get("name") or t.get("type") or [d["name"] for d in t.get("functionDeclarations", [])] for t in b.get("tools") or []]
        entry |= {"model": b.get("model"), "step": r["step"], "tools": tools, "said": [(w, t[-160:]) for w, t in said][-6:],
                  "thinking": b.get("thinking") or b.get("reasoning") or b.get("reasoning_effort") or b.get("output_config")}
        if r["fail"]:
            log.write(json.dumps(entry | {"answer": r["fail"]}) + "\n")
            kind = {429: "rate_limit_error", 529: "overloaded_error", 400: "invalid_request_error"}.get(r["fail"], "api_error")
            more = {"retry_after": "1", "anthropic_ratelimit_unified_5h_utilization": "1.0", "anthropic_ratelimit_unified_5h_reset": str(int(time.time()) + 900)} if r["fail"] == 429 else {}
            return self.give(r["fail"], {"type": "error", "error": {"type": kind, "message": f"stand-in says {r['fail']}", "code": kind}}, **more)
        out = max(1, len(r["say"]) // 4 + 10 * len(r["tools"]))
        if path.endswith(":countTokens"):
            return self.give(200, {"totalTokens": r["input"]})
        if path.endswith(":generateContent"):  # Gemini CLI's own side questions, which want no stream
            log.write(json.dumps(entry | {"answer": 200, "aside": True}) + "\n")
            return self.give(200, {"candidates": [{"index": 0, "content": {"role": "model", "parts": [{"text": "{}"}]}, "finishReason": "STOP"}], "usageMetadata": {"promptTokenCount": 1, "candidatesTokenCount": 1, "totalTokenCount": 2}})
        self.send_response(200)
        for k, v in {"content-type": "text/event-stream", "request-id": f"req_{count[0]}", "x-request-id": f"req_{count[0]}", "connection": "close",
                     "anthropic-ratelimit-unified-5h-utilization": "0.25", "anthropic-ratelimit-unified-5h-reset": str(int(time.time()) + 900)}.items():
            self.send_header(k, v)
        self.end_headers()
        self.close_connection = True
        n = count[0]
        try:
            talk = {"/messages": self.messages, "/completions": self.completions, "/responses": self.openai}.get("/" + path.rsplit("/", 1)[-1], self.gemini)
            talk(n, b.get("model") or path.rsplit("/", 1)[-1].split(":")[0], r, out)
            entry |= {"answer": 200, "usage": [r["input"], out]}
        except (BrokenPipeError, ConnectionResetError):
            entry |= {"answer": "hung up on"}
        log.write(json.dumps(entry) + "\n")

    def chunks(self):
        out = b""
        while size := int(self.rfile.readline(), 16):
            out += self.rfile.read(size)
            self.rfile.readline()
        self.rfile.readline()
        return out

    def pieces(self, r):
        words = re.findall(r"\S+\s*", r["say"]) or [""]
        n = max(len(words), int(r["secs"] * 5))
        for i in range(n):
            if r["secs"]:
                time.sleep(r["secs"] / n)
            yield words[i] if i < len(words) else f"{i} "

    def sse(self, data, event=None):
        self.wfile.write(((f"event: {event}\n" if event else "") + f"data: {data if isinstance(data, str) else json.dumps(data)}\n\n").encode())
        self.wfile.flush()

    def messages(self, n, model, r, out):
        def e(kind, **d):
            self.sse({"type": kind, **d}, kind)
        use = {"input_tokens": r["input"], "cache_read_input_tokens": 7, "cache_creation_input_tokens": 3, "output_tokens": 1}
        e("message_start", message={"id": f"msg_{n}", "type": "message", "role": "assistant", "model": model, "content": [], "stop_reason": None, "stop_sequence": None, "usage": use})
        i = 0
        if r["think"]:
            e("content_block_start", index=i, content_block={"type": "thinking", "thinking": "", "signature": ""})
            e("content_block_delta", index=i, delta={"type": "thinking_delta", "thinking": r["think"]})
            e("content_block_delta", index=i, delta={"type": "signature_delta", "signature": "c2lnbmVk"})
            e("content_block_stop", index=i)
            i += 1
        if r["say"]:
            e("content_block_start", index=i, content_block={"type": "text", "text": ""})
            for w in self.pieces(r):
                e("content_block_delta", index=i, delta={"type": "text_delta", "text": w})
            e("content_block_stop", index=i)
            i += 1
        for k, (name, given) in enumerate(r["tools"]):
            e("content_block_start", index=i, content_block={"type": "tool_use", "id": f"toolu_{n}_{k}", "name": name, "input": {}})
            e("content_block_delta", index=i, delta={"type": "input_json_delta", "partial_json": json.dumps(given)})
            e("content_block_stop", index=i)
            i += 1
        e("message_delta", delta={"stop_reason": "tool_use" if r["tools"] else "end_turn", "stop_sequence": None}, usage={**use, "output_tokens": out})
        e("message_stop")

    def completions(self, n, model, r, out):
        def d(delta, finish=None, **more):
            self.sse({"id": f"chatcmpl-{n}", "object": "chat.completion.chunk", "created": int(time.time()), "model": model,
                      "choices": [{"index": 0, "delta": delta, "finish_reason": finish}], **more})
        d({"role": "assistant", "content": ""})
        if r["say"]:
            for w in self.pieces(r):
                d({"content": w})
        for k, (name, given) in enumerate(r["tools"]):
            d({"tool_calls": [{"index": k, "id": f"call_{n}_{k}", "type": "function", "function": {"name": name, "arguments": json.dumps(given)}}]})
        use = {"prompt_tokens": r["input"], "completion_tokens": out, "total_tokens": r["input"] + out}
        d({}, "tool_calls" if r["tools"] else "stop", usage=use)
        self.sse("[DONE]")

    def openai(self, n, model, r, out):
        seq = iter(range(10000))

        def e(kind, **d):
            self.sse({"type": kind, "sequence_number": next(seq), **d}, kind)
        base = {"id": f"resp_{n}", "object": "response", "created_at": int(time.time()), "model": model, "status": "in_progress", "output": []}
        e("response.created", response=base)
        items = []
        if r["say"]:
            item = {"id": f"msg_{n}", "type": "message", "role": "assistant", "status": "in_progress", "content": []}
            e("response.output_item.added", output_index=0, item=item)
            e("response.content_part.added", item_id=item["id"], output_index=0, content_index=0, part={"type": "output_text", "text": "", "annotations": []})
            said = ""
            for w in self.pieces(r):
                said += w
                e("response.output_text.delta", item_id=item["id"], output_index=0, content_index=0, delta=w)
            part = {"type": "output_text", "text": said, "annotations": []}
            e("response.output_text.done", item_id=item["id"], output_index=0, content_index=0, text=said)
            e("response.content_part.done", item_id=item["id"], output_index=0, content_index=0, part=part)
            items.append(item | {"status": "completed", "content": [part]})
            e("response.output_item.done", output_index=0, item=items[-1])
        for k, (name, given) in enumerate(r["tools"]):
            # Codex's apply_patch is a tool with free text and not with JSON.
            custom = "raw" in given
            space, _, name = name.rpartition("::")  # Codex names an MCP server's tools within the server
            item = {"id": f"fc_{n}_{k}", "type": "custom_tool_call" if custom else "function_call", "status": "completed", "call_id": f"call_{n}_{k}", "name": name,
                    **({"namespace": space} if space else {}), **({"input": given["raw"]} if custom else {"arguments": json.dumps(given)})}
            e("response.output_item.added", output_index=len(items), item=item | ({"input": ""} if custom else {"arguments": ""}))
            if not custom:
                e("response.function_call_arguments.delta", item_id=item["id"], output_index=len(items), delta=item["arguments"])
                e("response.function_call_arguments.done", item_id=item["id"], output_index=len(items), arguments=item["arguments"])
            e("response.output_item.done", output_index=len(items), item=item)
            items.append(item)
        use = {"input_tokens": r["input"], "input_tokens_details": {"cached_tokens": 0}, "output_tokens": out, "output_tokens_details": {"reasoning_tokens": 0}, "total_tokens": r["input"] + out}
        e("response.completed", response=base | {"status": "completed", "output": items, "usage": use})

    def gemini(self, n, model, r, out):
        def d(parts, finish=None):
            c = {"index": 0, "content": {"role": "model", "parts": parts}} | ({"finishReason": finish} if finish else {})
            self.sse({"responseId": f"g{n}", "modelVersion": model, "candidates": [c],
                      "usageMetadata": {"promptTokenCount": r["input"], "candidatesTokenCount": out, "totalTokenCount": r["input"] + out}})
        if r["think"]:
            d([{"text": r["think"], "thought": True}])
        if r["say"]:
            for w in self.pieces(r):
                d([{"text": w}])
        if r["tools"]:
            d([{"functionCall": {"id": f"call_{n}_{k}", "name": name, "args": given}} for k, (name, given) in enumerate(r["tools"])])
        d([{"text": ""}], "STOP")


class S(http.server.ThreadingHTTPServer):
    daemon_threads = True


server = S(("127.0.0.1", port), H)
if port == 0:
    # The system's choice, for whoever started this: a port that they had looked for could be somebody's by now.
    with open(args[1] + ".part", "w") as f:
        f.write(str(server.server_port))
    os.rename(args[1] + ".part", args[1] + ".port")
server.serve_forever()
