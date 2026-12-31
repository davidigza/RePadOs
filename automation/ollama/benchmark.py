import json
import time
import urllib.request
from pathlib import Path

BASE = "http://127.0.0.1:11434"

MODELS = [
    "nemotron-3.5-bolt:e2b-q4_K_M",
    "nemotron-3.5-bolt:e4b-q4_K_M",
    "mimo-v2.6:9b-q4_K_M",
    "qwen3.5:9b",
    "gemma4:12b",
]

TESTS = [
    {
        "name": "instruction",
        "prompt": "Reply only with LOCAL_MODEL_OK.",
        "expected": "LOCAL_MODEL_OK",
    },
    {
        "name": "python",
        "prompt": (
            "What does this Python expression return? "
            "sum(x*x for x in range(5)). "
            "Reply only with the integer."
        ),
        "expected": "30",
    },
    {
        "name": "rust",
        "prompt": (
            "In Rust, what keyword transfers ownership "
            "into a closure? Reply with one keyword."
        ),
        "expected": "move",
    },
    {
        "name": "linux",
        "prompt": (
            "What Linux command displays kernel ring "
            "buffer messages? Reply with one command."
        ),
        "expected": "dmesg",
    },
]

def request(endpoint, payload=None):
    data = (
        json.dumps(payload).encode()
        if payload is not None else None
    )

    req = urllib.request.Request(
        BASE + endpoint,
        data=data,
        headers={"Content-Type": "application/json"},
    )

    with urllib.request.urlopen(req, timeout=180) as r:
        return json.load(r)

results = []

for model in MODELS:
    print(f"\n===== {model} =====", flush=True)

    for test in TESTS:
        started = time.monotonic()

        try:
            response = request("/api/chat", {
                "model": model,
                "messages": [{
                    "role": "user",
                    "content": test["prompt"],
                }],
                "stream": False,
                "think": False,
                "keep_alive": "2m",
                "options": {
                    "num_ctx": 4096,
                    "num_predict": 256,
                    "temperature": 0,
                },
            })

            message = response.get("message", {})
            answer = message.get("content", "").strip()
            count = response.get("eval_count", 0)
            duration = response.get("eval_duration", 0)

            speed = (
                count * 1e9 / duration
                if duration else 0
            )

            passed = (
                answer.casefold()
                == test["expected"].casefold()
            )

            result = {
                "model": model,
                "test": test["name"],
                "pass": passed,
                "answer": answer[:300],
                "tokens": count,
                "tokens_per_second": round(speed, 2),
                "seconds": round(
                    time.monotonic() - started, 2
                ),
                "done_reason": response.get("done_reason"),
            }

        except Exception as error:
            result = {
                "model": model,
                "test": test["name"],
                "pass": False,
                "error": str(error),
            }

        results.append(result)
        print(json.dumps(result), flush=True)

        if "error" in result:
            break

    try:
        request("/api/generate", {
            "model": model,
            "keep_alive": 0,
        })
    except Exception as error:
        print("Unload warning:", error)

    time.sleep(2)

output = Path(__file__).with_name(
    "benchmark-results.json"
)

output.write_text(json.dumps(results, indent=2))

print("\n===== SUMMARY =====")

for model in MODELS:
    rows = [r for r in results if r["model"] == model]
    passed = sum(r.get("pass", False) for r in rows)

    speeds = [
        r["tokens_per_second"]
        for r in rows
        if r.get("tokens_per_second", 0) > 0
    ]

    avg = sum(speeds) / len(speeds) if speeds else 0

    print(
        f"{model}: "
        f"{passed}/{len(TESTS)} PASS | "
        f"{avg:.1f} tokens/s"
    )

print(f"\nRESULTS: {output}")
