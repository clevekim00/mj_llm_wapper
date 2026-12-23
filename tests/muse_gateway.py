"""Run after cargo build. Uses isolated loopback servers and temporary storage."""
import json
import os
import secrets
import socket
import subprocess
import tempfile
import threading
import time
from http.server import BaseHTTPRequestHandler, HTTPServer
from urllib.request import Request, urlopen


class Muse(BaseHTTPRequestHandler):
    def send(self, body):
        self.send_response(200)
        self.end_headers()
        self.wfile.write(json.dumps(body).encode())

    def do_GET(self):
        assert self.path == "/v1/models"
        self.send({"data": [{"id": "test"}]})

    def do_POST(self):
        assert self.path == "/v1/chat/completions"
        assert "Authorization" not in self.headers
        body = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
        assert "metadata" not in body and len(body["messages"]) == 1
        assert "A=가" in body["messages"][0]["content"]
        self.send({"choices": [{"message": {"role": "assistant", "content": "가"}}]})


with HTTPServer(("127.0.0.1", 0), Muse) as server, tempfile.TemporaryDirectory() as folder:
    threading.Thread(target=server.serve_forever, daemon=True).start()
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        port = sock.getsockname()[1]
    token = secrets.token_hex(24)
    env = dict(os.environ, MJ_HUB_RUNTIME="mj-llm", MJ_HUB_DATA_DIR=folder, MJ_HUB_ROUTES="{}",
               MJ_HUB_TOKEN=token, MJ_HUB_PORT=str(port), MJ_MUSE_PORT=str(server.server_port))

    def api(path, obj=None):
        req = Request(f"http://127.0.0.1:{port}"+path,
                      data=json.dumps(obj).encode() if obj else None,
                      headers={"Authorization": "Bearer "+token, "Content-Type": "application/json"})
        with urlopen(req, timeout=5) as response:
            return json.load(response)

    for iteration in range(2):
        proc = subprocess.Popen(["target/debug/mj-local-llm-hub", "serve"], env=env)
        try:
            for _ in range(100):
                if proc.poll() is not None:
                    raise RuntimeError("hub exited")
                try:
                    api("/api/providers")
                    break
                except OSError:
                    time.sleep(.05)
            if not iteration:
                api("/api/providers", dict(action="save", alias="demo", provider="muse",
                                            model="test", options=dict(group="g", peak_gb=0.1)))
            body = api("/v1/chat/completions", dict(model="llm:auto", messages=[
                dict(role="user", content="x"*100), dict(role="assistant", content="old"),
                dict(role="user", content="A")], metadata=dict(strategy="hardware", group="g",
                max_memory_gb=1, policy_profile="local_only", context=dict(max_bytes=64, glossary=["A=가"]))))
            assert body["mj"]["provider"] == "muse"
            assert body["mj"]["context"]["dropped_turns"] == 1
            assert body["choices"][0]["message"]["content"] == "가"
        finally:
            proc.terminate()
            proc.wait(timeout=5)
    print("Muse, hardware, context and restart passed")
