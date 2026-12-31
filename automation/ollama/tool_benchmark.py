import json
import time
import urllib.request

BASE = "http://127.0.0.1:11434"

MODELS = [
    "nemotron-3.5-bolt:e2b-q4_K_M",
    "nemotron-3.5-bolt:e4b-q4_K_M",
    "mimo-v2.6:9b-q4_K_M",
    "qwen3.5:9b",
    "gemma4:12b",
]

TOOLS = [{
    "type": "function",
    "function": {
        "name": "read_file",
        "description": "Read a project file.",
        "parameters": {
            "type": "object",
            "properties": {
                "path": {"type": "string"}
            },
            "required": ["path"]
        }
    }
}]

def request(endpoint, payload):
    req = urllib.request.Request(
        BASE + endpoint,
        data=json.dumps(payload).encode(),
        headers={"Content-Type": "application/json"}
    )
    with urllib.request.urlopen(req, timeout=120) as r:
        return json.load(r)

for model in MODELS:
    print(f"\n===== {model} =====", flush=True)
    start = time.monotonic()

    try:
        result = request("/api/chat", {
            "model": model,
            "stream": False,
            "think": False,
            "keep_alive": "2m",
            "messages": [{
                "role": "user",
                "content": (
                    "Use the read_file tool to read "
                    "src/main.rs. Do not invent its content."
                )
            }],
            "tools": TOOLS,
            "options": {
                "num_ctx": 4096,
                "num_predict": 512,
                "temperature": 0
            }
        })

        calls = result.get(
            "message", {}
        ).get("tool_calls", [])

        passed = any(
            call.get("function", {}).get("name")
            == "read_file"
            and call.get("function", {})
            .get("arguments", {}).get("path")
            == "src/main.rs"
            for call in calls
        )

        print(json.dumps({
            "model": model,
            "pass": passed,
            "seconds": round(time.monotonic()-start, 2),
            "tool_calls": calls,
            "done_reason": result.get("done_reason")
        }, ensure_ascii=False))

    except Exception as e:
        print("ERROR:", e)

    finally:
        try:
            request("/api/generate", {
                "model": model,
                "keep_alive": 0
            })
        except Exception as e:
            print("Unload warning:", e)
