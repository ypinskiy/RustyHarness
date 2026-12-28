#!/usr/bin/env python
"""Phase 0 streaming spike: capture raw SSE from a local OpenAI-compatible
server (Ollama 0.40.26 on this host) into crates/provider/tests/fixtures/.

Captures, verbatim (headers stripped, request JSON saved alongside):
  01-plain-text.sse          streaming text, qwen2.5:0.5b
  02-reasoning.sse           streaming reasoning, deepseek-r1:1.5b
  03-tool-calls.sse          streaming tool-call deltas, qwen2.5:0.5b
  04-error-unknown-model.json non-2xx error body (GET-free chat call)
  05-think-probe.*           thinking-param acceptance probes (see README)
  models-ollama.json         GET /v1/models response (no context_window!)

No API keys involved (local Ollama). Re-run any time; fixtures are
regenerated deterministically enough for shape tests (ids/timestamps vary).
"""
import json, os, sys, urllib.request, urllib.error

BASE = os.environ.get("OLLAMA_BASE", "http://localhost:11434/v1")
OUT = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", "..",
                                   "crates", "provider", "tests", "fixtures"))
os.makedirs(OUT, exist_ok=True)


def request(method, path, payload=None, raw=False):
    data = json.dumps(payload).encode() if payload is not None else None
    req = urllib.request.Request(BASE + path, data=data, method=method,
                                 headers={"Content-Type": "application/json"})
    try:
        with urllib.request.urlopen(req, timeout=120) as resp:
            body = resp.read()
            return resp.status, resp.headers, body
    except urllib.error.HTTPError as e:
        return e.code, e.headers, e.read()


def save(name, body):
    with open(os.path.join(OUT, name), "wb") as f:
        f.write(body)
    print(f"{name}: {len(body)} bytes")


def stream(name, payload, record_request=True):
    print(f"--- {name} ---")
    if record_request:
        save(name.replace(".sse", ".request.json") + (".json" if False else ""),
             json.dumps(payload, indent=2).encode())
    # urllib streaming: read line by line, write verbatim
    req = urllib.request.Request(BASE + "/chat/completions",
                                 data=json.dumps(payload).encode(), method="POST",
                                 headers={"Content-Type": "application/json",
                                          "Accept": "text/event-stream"})
    with urllib.request.urlopen(req, timeout=180) as resp:
        print(f"HTTP {resp.status} content-type={resp.headers.get('Content-Type')}")
        chunks = []
        while True:
            line = resp.readline()
            if not line:
                break
            chunks.append(line)
    body = b"".join(chunks)
    save(name, body)
    print(f"    {body.count(b'data:') } data: events, ends_with_DONE={body.rstrip().endswith(b'[DONE]')}")
    return body


def main():
    # 1. /models
    status, _h, body = request("GET", "/models")
    print(f"GET /models -> {status}")
    save("models-ollama.json", body)

    # 2. Plain streaming text
    stream("01-plain-text.sse", {
        "model": "qwen2.5:0.5b", "stream": True,
        "stream_options": {"include_usage": True},
        "messages": [{"role": "user", "content": "Say hello in one short sentence."}],
    })

    # 3. Reasoning model
    stream("02-reasoning.sse", {
        "model": "deepseek-r1:1.5b", "stream": True,
        "messages": [{"role": "user", "content": "What is 17 + 25? Think briefly."}],
    })

    # 4. Tool calls
    stream("03-tool-calls.sse", {
        "model": "qwen2.5:0.5b", "stream": True,
        "messages": [{"role": "user", "content":
            "What is the weather in Paris? You must call the get_weather tool."}],
        "tools": [{
            "type": "function",
            "function": {
                "name": "get_weather", "description": "Get current weather for a city.",
                "parameters": {"type": "object",
                               "properties": {"city": {"type": "string"}},
                               "required": ["city"]},
            },
        }],
    })

    # 5. Error: unknown model
    status, _h, body = request("POST", "/chat/completions", {
        "model": "no-such-model:0.0", "stream": False,
        "messages": [{"role": "user", "content": "hi"}]})
    print(f"unknown-model chat -> {status}")
    save("04-error-unknown-model.json", body)

    # 6. Thinking-param acceptance probes (non-streaming, status only +
    #    first chunk of body for evidence). Each probe: does the server
    #    reject (4xx) or accept (2xx)?
    probes = [
        ("think-true",          {"think": True}),
        ("think-low",           {"think": "low"}),
        ("reasoning_effort",    {"reasoning_effort": "medium"}),
        ("reasoning-effort-obj",{"reasoning": {"effort": "medium"}}),
        ("enable_thinking",     {"enable_thinking": True}),
        ("bogus-field",         {"rustyharness_bogus_param": 42}),
    ]
    results = {}
    for name, extra in probes:
        payload = {"model": "qwen2.5:0.5b", "stream": False,
                   "messages": [{"role": "user", "content": "Say 'ok'."}], **extra}
        status, _h, body = request("POST", "/chat/completions", payload)
        results[name] = {"status": status, "extra": extra,
                         "body_snippet": body[:300].decode("utf-8", "replace")}
        print(f"probe {name}: HTTP {status}")
    save("05-thinking-probes.json", json.dumps(results, indent=2).encode())


if __name__ == "__main__":
    main()
