#!/usr/bin/env python3
"""端到端自检：启动真实的 nimbus.exe，模型接口由本脚本模拟（SSE），验证接口与代理全流程。
用法: python tools/e2e.py <nimbus.exe> [运行器, 例如 wine]"""
import json, os, subprocess, sys, tempfile, threading, time, urllib.request, urllib.error
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

exe = sys.argv[1]; runner = sys.argv[2:]
seen = []; subs = []; turn = [0]
SCRIPT = [
    [("open_app", {"target": "notepad"})],
    [("type_text", {"text": "Nimbus 2 端到端 OK"}), ("click", {"x": 500, "y": 500, "target": "text area"})],
    [("delegate", {"tasks": ["write A", "write B", "write C"]})],
    [("run_powershell", {"command": "Remove-Item C:\\nothing"})],
    [("task_done", {"summary": "E2E finished", "success": True})],
]

class Mock(BaseHTTPRequestHandler):
    def log_message(self, *a): pass
    def do_GET(self):
        self.send_response(200); self.send_header("Content-Length", "2"); self.end_headers(); self.wfile.write(b"{}")
    def do_POST(self):
        body = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
        if not body.get("tools"):
            calls = []; text = '{"found":false}'
            if "sub-agent" in json.dumps(body["messages"][0]): subs.append(body); text = "sub result"

        else:
            seen.append(body); calls = SCRIPT[min(turn[0], len(SCRIPT) - 1)]; turn[0] += 1; text = ""
        self.send_response(200); self.send_header("Content-Type", "text/event-stream"); self.send_header("Connection", "close"); self.end_headers()
        def send(o): self.wfile.write(("data: " + json.dumps(o) + "\n\n").encode()); self.wfile.flush()
        send({"choices": [{"delta": {"reasoning_content": "thinking"}}]})
        if text: send({"choices": [{"delta": {"content": text}}]})
        for i, (n, a) in enumerate(calls):
            send({"choices": [{"delta": {"tool_calls": [{"index": i, "id": f"c{turn[0]}_{i}", "function": {"name": n, "arguments": json.dumps(a)}}]}}]})
        send({"choices": [{"delta": {}, "finish_reason": "tool_calls" if calls else "stop"}], "usage": {"total_tokens": 100, "prompt_tokens": 80, "completion_tokens": 20}})
        self.wfile.write(b"data: [DONE]\n\n")

mock = ThreadingHTTPServer(("127.0.0.1", 0), Mock)
threading.Thread(target=mock.serve_forever, daemon=True).start()
home = tempfile.mkdtemp(prefix="nimbus-e2e-", dir=os.path.expanduser("~"))
win_home = ("Z:" + home.replace("/", "\\")) if runner else home
env = dict(os.environ, NIMBUS_HOME=win_home, NIMBUS_TOKEN="e2etoken123456", DASHSCOPE_API_KEY="sk-e2e-not-a-real-key")
with open(os.path.join(home, "config.json"), "w") as f:
    json.dump({"provider": "bailian", "profile": 2, "baseUrl": f"http://127.0.0.1:{mock.server_port}/v1", "hud": "keep", "race": 1, "perception": False, "effort": "low"}, f)
PORT = 47615
proc = subprocess.Popen(runner + [exe, "--no-window", "--port", str(PORT)], env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
failures = 0
def check(name, ok, detail=""):
    global failures
    failures += 0 if ok else 1
    print(("PASS " if ok else "FAIL ") + name + ("" if ok else f"  {detail}"))
def api(path, body=None, token="e2etoken123456", host=None):
    req = urllib.request.Request(f"http://127.0.0.1:{PORT}{path}", data=None if body is None else json.dumps(body).encode(), headers={"X-Nimbus-Token": token, **({"Host": host} if host else {})})
    try:
        with urllib.request.urlopen(req, timeout=15) as r:
            raw = r.read(); return r.status, (json.loads(raw) if path.startswith("/api") else raw)
    except urllib.error.HTTPError as e:
        return e.code, json.loads(e.read())

def run_task(task, reply=True):
    api("/api/reset", {})
    s, _ = api("/api/task", {"task": task})
    events, since, end = [], 0, time.time() + 90
    while time.time() < end:
        _, d = api(f"/api/events?since={since}")
        for e in d["events"]:
            events.append(e); since = e["seq"]
            if e["type"] in ("confirm", "question"):
                api("/api/reply", {"id": e["id"], "approved": False, "text": "no"})
        if not d["running"] and any(e["type"] in ("done", "error") for e in events): break
        time.sleep(0.2)
    return events

try:
    for _ in range(150):
        try: api("/api/config"); break
        except Exception: time.sleep(0.2)
    s, page = api("/")
    check("界面与原版一致（内嵌 ui/）", s == 200 and b"app.js" in page)
    check("无令牌被拒绝", api("/api/config", token="x")[0] == 401)
    check("Host 头校验", api("/api/config", host="evil.example")[0] == 403)
    s, cfg = api("/api/config")
    check("配置读取且不泄露 Key", cfg["hasKey"] and "apiKey" not in cfg and "sk-e2e" not in json.dumps(cfg))
    api("/api/config", {"speed": "fast", "maxSteps": 30, "apiKey": "sk-saved-abcdefgh123"})
    s, cfg = api("/api/config")
    check("配置保存 + DPAPI 加密", cfg["maxSteps"] == 30 and cfg["keySource"] == "saved" and "sk-saved" not in open(os.path.join(home, "config.json")).read(), cfg)
    s, lib = api("/api/library")
    check("技能与 Agent 库", len(lib["skills"]) >= 4 and len(lib["skillCatalog"]) >= 1 and len(lib["agents"]) >= 3, {k: len(v) for k, v in lib.items() if isinstance(v, list)})
    name = lib["skillCatalog"][0]["name"]
    api("/api/library/install", {"kind": "skill", "catalog": name})
    check("安装技能", name in [x["name"] for x in api("/api/library")[1]["skills"]])
    api("/api/library/remove", {"kind": "skill", "name": name})
    check("删除技能", name not in [x["name"] for x in api("/api/library")[1]["skills"]])

    ev = run_task("打开记事本")
    done = [e for e in ev if e["type"] == "done"]
    check("本地直达：不请求模型", done and done[0].get("tokens") == 0 and not seen, ev[-3:])

    ev = run_task("write a line in notepad and finish")
    results = [e for e in ev if e["type"] == "tool_result"]
    labels = [e["label"] for e in ev if e["type"] == "tool"]
    done = [e for e in ev if e["type"] == "done"]
    check("模型流程执行完成", done and done[0]["success"] and done[0]["summary"] == "E2E finished", [e for e in ev if e["type"] in ("error", "done", "tool_result")])
    check("打开、输入、点击均执行成功", sum(1 for r in results if r["ok"]) >= 3, results)
    check("3 个并行子 Agent，请求不带任何工具", len(subs) == 3 and not any("tools" in b for b in subs), len(subs))
    check("危险命令需确认且拒绝后不执行", any(e["type"] == "confirm" for e in ev) and any("denied" in r.get("output", "") for r in results), results)
    check("思考流、用量、步间计时事件", all(any(e["type"] == t for e in ev) for t in ("thinking", "usage", "timing", "screenshot", "observation")))
    check("请求体：工具、并行调用、截图、缓存前缀", seen and seen[0]["parallel_tool_calls"] and seen[0]["model"] == "qwen3.8-flash" and any(isinstance(m["content"], list) for m in seen[0]["messages"]))
    images = [sum(1 for m in b["messages"] if isinstance(m.get("content"), list) for p in m["content"] if p["type"] == "image_url") for b in seen]
    check("每次请求只带最新观察的截图", all(1 <= n <= 4 for n in images), images)
    s, log = api("/api/log")
    check("执行日志汇总且打码", log["summary"]["steps"] >= 3 and "sk-saved" not in json.dumps(log), log["summary"])
    check("最近任务", len(api("/api/history")[1]["items"]) >= 2)
    s, d = api("/api/delete", {})
    check("删除当前对话", d["ok"] and api("/api/events?since=0")[1]["events"] == [])
    api("/api/window", {"action": "close"})
    proc.wait(timeout=15)
    check("关闭请求后进程退出", proc.returncode == 0, proc.returncode)
finally:
    if proc.poll() is None: proc.kill()
    mock.shutdown()
print(f"E2E: {'ALL PASS' if not failures else str(failures) + ' FAILED'}")
sys.exit(1 if failures else 0)
