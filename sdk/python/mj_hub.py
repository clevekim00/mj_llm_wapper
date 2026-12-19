"""Synchronous MJ Hub text client."""
import json
from http.client import HTTPConnection


def chat(model, prompt, *, token, port=3210, allow_external=False,
         group=None, strategy="cost", failover=False):
    payload = {"model": model, "stream": False,
               "messages": [{"role": "user", "content": prompt}],
               "metadata": {"group": group, "failover": failover, "strategy": strategy,
                            "policy_profile": "external_allowed" if allow_external else "local_only"}}
    conn = HTTPConnection("127.0.0.1", port, timeout=130)
    try:
        conn.request("POST", "/v1/chat/completions", json.dumps(payload),
                     {"Authorization": "Bearer " + token, "Content-Type": "application/json"})
        response = conn.getresponse()
        if not 200 <= response.status < 300:
            raise RuntimeError(f"Hub HTTP {response.status}")
        text = json.load(response)["choices"][0]["message"]["content"]
        if not isinstance(text, str):
            raise ValueError("No text response")
        return text
    finally:
        conn.close()
