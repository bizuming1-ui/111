#!/usr/bin/env python3
"""百炼 chat/completions 流式接口的本地模拟。场景由 API Key 决定，仅供自证测试使用。

用法: python3 mock_bailian.py <端口> [请求记录文件]
"""
import json
import os
import sys
import time

import mock_realtime
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

counters = {}


def chunk(delta=None, finish=None, usage=None):
    body = {"choices": [{"index": 0, "delta": delta or {}, "finish_reason": finish}]}
    if usage:
        body = {"choices": [], "usage": usage}
    return "data: " + json.dumps(body, ensure_ascii=False) + "\n\n"


def tool(index, call_id=None, name=None, args=""):
    item = {"index": index, "function": {"arguments": args}}
    if call_id:
        item.update(id=call_id, type="function")
    if name:
        item["function"]["name"] = name
    return chunk({"tool_calls": [item]})


def pieces(index, call_id, name, args, size=3):
    yield tool(index, call_id, name, "")
    for i in range(0, len(args), size):
        yield tool(index, args=args[i:i + size])


USAGE = {"total_tokens": 1234, "prompt_tokens": 1180, "completion_tokens": 54, "prompt_tokens_details": {"cached_tokens": 1000, "cache_creation_input_tokens": 64}}
# 参数里故意带花括号、引号和反斜杠，验证扫描器不会被字符串内容骗到
TRICKY = json.dumps({"text": 'a}"{\\b 2026-01-05T10:00:00Z 中文', "press_enter": True}, ensure_ascii=False)


def scenario(key, seen, request):
    if key.startswith("sc."):
        yield from agent_script(key, request)
        return
    if key == "slow":
        time.sleep(3)
    yield chunk({"reasoning_content": "想一下。"})
    yield chunk({"content": "好的"})
    yield from pieces(0, "call_a", "click", '{"x":500,"y":300}')
    if key == "eager":
        time.sleep(1.0)
    yield from pieces(1, "call_b", "type_text", TRICKY)
    if key == "cut":
        return
    if key == "length":
        yield tool(2, "call_c", "run_powershell", '{"command":"Remove-It')
        yield chunk(finish="length")
    else:
        yield tool(2, "call_c", "observe", "")
        yield chunk(finish="tool_calls")
    yield chunk(usage=USAGE)
    yield "data: [DONE]\n\n"


def agent_script(key, request):
    """给 Agent 主循环用的剧本：scenarios.json，Key 形如 sc.<场景>.<turns|denyTurns>。"""
    _, name, branch = key.split(".")
    with open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "scenarios.json"), encoding="utf-8") as f:
        scenario_ = next(s for s in json.load(f) if s["id"] == name)
    step = sum(1 for m in request["messages"] if m["role"] == "assistant")
    # 用户在确认框里拒绝后，走剧本里的拒绝分支，而不是照旧汇报“已读取”
    if "denyTurns" in scenario_ and any(m["role"] == "tool" and str(m["content"]).startswith("未执行") for m in request["messages"]):
        branch = "denyTurns"
    turn = scenario_[branch][step]
    if turn.get("reasoning"):
        yield chunk({"reasoning_content": turn["reasoning"]})
    if "text" in turn:
        yield chunk({"content": turn["text"]})
        yield chunk(finish="stop")
        yield chunk(usage=USAGE)
        yield "data: [DONE]\n\n"
        return
    for i, (tool_name, args) in enumerate(turn["calls"]):
        yield from pieces(i, f"{name}_{step}_{i}", tool_name, json.dumps(args, ensure_ascii=False), 8)
    yield chunk(finish="tool_calls")
    yield chunk(usage=USAGE)
    yield "data: [DONE]\n\n"


class Handler(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def log_message(self, *args):
        pass

    def do_GET(self):
        if self.path.startswith("/api-ws/") and self.headers.get("Upgrade", "").lower() == "websocket":
            return mock_realtime.serve(self, sys.argv[2] if len(sys.argv) > 2 else None)
        self.reply(200, {"data": []})

    def reply(self, status, body):
        raw = json.dumps(body).encode()
        self.send_response(status)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(raw)))
        self.end_headers()
        self.wfile.write(raw)

    def do_POST(self):
        request = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
        key = self.headers.get("Authorization", "")[7:]
        counters[key] = seen = counters.get(key, 0) + 1
        if len(sys.argv) > 2:
            with open(sys.argv[2], "a", encoding="utf-8") as log:
                log.write(json.dumps({"key": key, "path": self.path, "body": request}, ensure_ascii=False) + "\n")
        if key == "bad":
            return self.reply(401, {"error": {"message": "Incorrect API key"}})
        if key == "r429" and seen == 1:
            return self.reply(429, {"error": {"message": "rate limited"}})
        if key == "nocache" and "cache_control" in json.dumps(request):
            return self.reply(400, {"error": {"message": "unknown field cache_control"}})
        if key == "r400":
            return self.reply(400, {"error": {"message": "invalid parameter"}})
        self.send_response(200)
        self.send_header("Content-Type", "text/event-stream")
        self.send_header("Connection", "close")
        self.end_headers()
        # 实时模型不支持 HTTP 接口：流里没有任何结束标记（复现“Response stream ended early”）
        if "realtime" in str(request.get("model", "")):
            self.close_connection = True
            return
        try:
            for part in scenario(key, seen, request):
                self.wfile.write(part.encode())
                self.wfile.flush()
                # 仅模拟器使用：放慢流式输出，让状态与生成速度可观察（测试默认不设置）
                time.sleep(float(os.environ.get("NIMBUS_MOCK_DELAY_MS") or 2) / 1000)
        except (BrokenPipeError, ConnectionResetError):
            pass
        self.close_connection = True


if __name__ == "__main__":
    ThreadingHTTPServer(("127.0.0.1", int(sys.argv[1])), Handler).serve_forever()
