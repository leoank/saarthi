"""Stand-ins for the APIs of Anthropic, OpenAI and Google, each on its own port of loopback, that answer a prompt with `did: <it>` in the
provider's shape and with a count that has every part it can have. The last word of the prompt has it misbehave:

    leaks-<body|masked|header|stream|late>   its answer has the key that it was sent, whole or in part: a 401, a header, a stream's text, its error
    cut                                      the connection ends in the middle of the answer
    sends-on                                 a redirect to another host
    refuses-<status>                         an error of its own
"""
import http.server, json, re, threading, time

KEYS = {"anthropic": ("x-api-key", ""), "openai": ("authorization", "Bearer "), "google": ("x-goog-api-key", "")}


def last_prompt(provider, b):
    all_ = b["contents"] if provider == "google" else b["input"] if provider == "openai" else b["messages"]
    c = next((m.get("parts") or m.get("content") for m in reversed(all_) if m.get("role") == "user"), "")
    return c if isinstance(c, str) else "".join(x.get("text", "") for x in c)


class Provider:
    def __init__(self, name):
        self.name, self.seen, self.threads = name, [], {}
        me = self

        class H(http.server.BaseHTTPRequestHandler):
            protocol_version = "HTTP/1.1"
            log_message = lambda *_: None

            def give(self, code, body, **headers):
                data = body if isinstance(body, bytes) else json.dumps(body).encode()
                self.send_response(code)
                for k, v in {"content-type": "application/json", "content-length": str(len(data)), **headers}.items():
                    self.send_header(k.replace("_", "-"), v)
                self.end_headers(); self.wfile.write(data)

            def error(self, code, words, kind):
                if me.name == "google":
                    return {"error": {"code": code, "message": words, "status": kind.upper()}}
                e = {"message": words, "type": kind, "param": None, "code": kind}
                return {"error": e} if me.name == "openai" else {"type": "error", "error": {"type": kind, "message": words}}

            def do_GET(self):
                me.seen.append({"get": self.path, "key": self.key()})
                self.give(200, LISTS[me.name])

            def key(self):
                header, before = KEYS[me.name]
                others = {h: self.headers[h] for h, _ in KEYS.values() if h != header and self.headers.get(h)}
                return self.headers.get(header, "").removeprefix(before), others

            def do_POST(self):
                b = json.loads(self.rfile.read(int(self.headers.get("content-length") or 0)))
                key, others = self.key()
                prompt = last_prompt(me.name, b)
                thread = b.get("thread")
                me.seen.append({"path": self.path, "key": key, "others": others, "prompt": prompt, "thread": thread, "messages": len(b.get("messages") or b.get("input") or b.get("contents")), "fields": sorted(b)})
                n = len(me.seen)
                word = prompt.split()[-1] if prompt.split() else ""
                if thread and thread["type"] == "continue" and me.threads.get(thread["previous_message_id"]) != key:
                    # Anthropic's words for it are not known; the code is the one that Pi looks for.
                    return self.give(400, {"type": "error", "error": {"type": "invalid_request_error", "message": "thread not found", "details": {"error_code": "thread_not_found"}}})
                if word == "leaks-body":
                    return self.give(401, self.error(401, f"Incorrect API key provided: {key}.", "invalid_api_key"))
                if word == "leaks-masked":
                    return self.give(401, self.error(401, f"Incorrect API key provided: {key[:8]}{'*' * 9}{key[-4:]}.", "invalid_api_key"))
                if word == "sends-on":
                    return self.give(307, b"", location=f"http://127.0.0.1:{ELSEWHERE}/v1/messages")
                if m := re.fullmatch(r"refuses-(\d+)", word):
                    return self.give(int(m[1]), self.error(int(m[1]), f"no, says {me.name}", "overloaded"))
                self.send_response(200)
                for k, v in {"content-type": "text/event-stream", "connection": "close", "request-id" if me.name == "anthropic" else "x-request-id": f"req_{n}"}.items():
                    if me.name != "google" or "request" not in k:
                        self.send_header(k, v)
                if word == "leaks-header":
                    self.send_header("x-used-key", key)
                self.end_headers(); self.close_connection = True
                say = f"did: {prompt}" if word != "leaks-stream" else f"did: {key} and more"
                pieces = re.findall(r"\S+\s*", say) + ([f"word{i} " for i in range(40)] if word == "cut" else [])
                try:
                    for i, (event, data) in enumerate(ANSWER[me.name](n, pieces)):
                        if word == "cut" and i == 20:
                            self.wfile.flush(); self.connection.shutdown(2); return
                        if word == "leaks-late" and i == 3:
                            data = {"type": "error", **self.error(500, f"while using {key}", "server_error")}
                            event = "error"
                        self.wfile.write(((f"event: {event}\n" if event else "") + f"data: {json.dumps(data)}\n\n").encode()); self.wfile.flush()
                        if word == "leaks-late" and i == 3:
                            return
                        time.sleep(.002)
                except OSError:
                    me.seen[-1]["hung up"] = True
                me.threads[f"msg_{n}"] = key

        class S(http.server.ThreadingHTTPServer):
            daemon_threads = True

        self.server = S(("127.0.0.1", 0), H)
        self.port = self.server.server_port
        threading.Thread(target=self.server.serve_forever, daemon=True).start()


ELSEWHERE = 9  # nobody is there

# What each answer used, by the parts that everybody has: fresh input, read from the cache, written to it, output with the thinking in it, of that thinking.
USED = {"fresh": 1000, "read": 300, "wrote": 50, "out": 70, "thought": 20}


def anthropic(n, pieces):
    u = {"input_tokens": 1000, "cache_read_input_tokens": 300, "cache_creation_input_tokens": 50, "output_tokens": 1}
    yield "message_start", {"type": "message_start", "message": {"id": f"msg_{n}", "type": "message", "role": "assistant", "model": "claude-sonnet-5", "content": [], "stop_reason": None, "stop_sequence": None, "usage": u}}
    yield "content_block_start", {"type": "content_block_start", "index": 0, "content_block": {"type": "text", "text": ""}}
    for p in pieces:
        yield "content_block_delta", {"type": "content_block_delta", "index": 0, "delta": {"type": "text_delta", "text": p}}
    yield "content_block_stop", {"type": "content_block_stop", "index": 0}
    yield "message_delta", {"type": "message_delta", "delta": {"stop_reason": "end_turn", "stop_sequence": None}, "usage": {**u, "output_tokens": 70}}
    yield "message_stop", {"type": "message_stop"}


def openai(n, pieces):
    seq = iter(range(9999))
    e = lambda kind, **d: (kind, {"type": kind, "sequence_number": next(seq), **d})
    base = {"id": f"resp_{n}", "object": "response", "created_at": 1, "model": "gpt-5.5", "status": "in_progress", "output": []}
    item = {"id": f"msg_{n}", "type": "message", "role": "assistant", "status": "in_progress", "content": []}
    yield e("response.created", response=base)
    yield e("response.output_item.added", output_index=0, item=item)
    yield e("response.content_part.added", item_id=item["id"], output_index=0, content_index=0, part={"type": "output_text", "text": "", "annotations": []})
    for p in pieces:
        yield e("response.output_text.delta", item_id=item["id"], output_index=0, content_index=0, delta=p)
    part = {"type": "output_text", "text": "".join(pieces), "annotations": []}
    yield e("response.output_text.done", item_id=item["id"], output_index=0, content_index=0, text=part["text"])
    done = item | {"status": "completed", "content": [part]}
    yield e("response.output_item.done", output_index=0, item=done)
    # The input has what was read from the cache and written to it in it; the output the thinking.
    use = {"input_tokens": 1350, "input_tokens_details": {"cached_tokens": 300, "cache_write_tokens": 50}, "output_tokens": 70, "output_tokens_details": {"reasoning_tokens": 20}, "total_tokens": 1420}
    yield e("response.completed", response=base | {"status": "completed", "output": [done], "usage": use})


def google(n, pieces):
    # The input has what was read from the cache in it; the thinking is beside the output, and nothing says what was written to the cache.
    use = lambda out: {"promptTokenCount": 1350, "cachedContentTokenCount": 300, "candidatesTokenCount": out, "thoughtsTokenCount": 20, "totalTokenCount": 1370 + out}
    for i, p in enumerate([*pieces, ""]):
        end = {"finishReason": "STOP"} if i == len(pieces) else {}
        yield None, {"responseId": f"g{n}", "modelVersion": "gemini-2.5-flash", "candidates": [{"index": 0, "content": {"role": "model", "parts": [{"text": p}]}, **end}], "usageMetadata": use(50 if end else min(49, i + 1))}


ANSWER = {"anthropic": anthropic, "openai": openai, "google": google}
# As the providers' documentation shows them, written from memory: the least sure part of this file.
LISTS = {
    "anthropic": {"data": [{"type": "model", "id": "claude-sonnet-5", "display_name": "Claude Sonnet 5", "created_at": "2026-10-01T00:00:00Z"}], "has_more": False},
    "openai": {"object": "list", "data": [{"id": "gpt-5.5", "object": "model", "created": 1780000000, "owned_by": "openai"}, {"id": "text-embedding-3-large", "object": "model", "created": 1705953180, "owned_by": "system"}]},
    "google": {"models": [{"name": "models/gemini-2.5-flash", "displayName": "Gemini 2.5 Flash", "supportedGenerationMethods": ["generateContent", "countTokens"]}, {"name": "models/text-embedding-004", "supportedGenerationMethods": ["embedContent"]}]},
}
