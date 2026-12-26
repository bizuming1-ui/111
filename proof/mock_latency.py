#!/usr/bin/env python3
"""延迟测试用的本地模拟（仅标准库）：固定首字延迟的流式接口，加一个限制总上行带宽的 TCP 代理。
所有数字都是模拟值，只用来比较客户端行为，不代表百炼线上速度。
用法: python mock_latency.py <接口端口> <代理端口> <请求记录.jsonl> [上行字节/秒]"""
import json
import socket
import sys
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

PORT, PROXY, LOG = int(sys.argv[1]), int(sys.argv[2]), sys.argv[3]
RATE = float(sys.argv[4]) if len(sys.argv) > 4 else 1_250_000.0  # 10 Mbit/s


def chunk(delta=None, finish=None, usage=None):
    body = {"choices": [{"index": 0, "delta": delta or {}, "finish_reason": finish}]}
    if usage:
        body = {"choices": [], "usage": usage}
    return "data: " + json.dumps(body, ensure_ascii=False) + "\n\n"


def call(index, name, args):
    return chunk({"tool_calls": [{"index": index, "id": f"c{time.time_ns()}_{index}", "type": "function",
                                  "function": {"name": name, "arguments": json.dumps(args, ensure_ascii=False)}}]})


class Handler(BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def do_GET(self):
        self.send_response(200)
        self.send_header("Content-Length", "2")
        self.end_headers()
        self.wfile.write(b"ok")

    def do_POST(self):
        raw = self.rfile.read(int(self.headers["Content-Length"]))
        request = json.loads(raw)
        key = self.headers.get("Authorization", "")[7:]
        sub = not request.get("tools")
        with open(LOG, "a", encoding="utf-8") as f:
            f.write(json.dumps({"key": key, "bytes": len(raw), "sub": sub, "at": time.time()}) + "\n")
        results = [m for m in request.get("messages", []) if m.get("role") == "tool"]
        finish = "tool_calls"
        after = []
        if key == "agent":  # 主循环：固定思考 2 秒，6 次点击后结束
            time.sleep(2.0)
            n = len(results)
            body = [call(0, "click", {"x": 100 + n * 90, "y": 300})] if n < 6 else [call(0, "task_done", {"summary": "ok", "success": True})]
        elif key == "delegate":
            if sub:  # 子 Agent：每个固定 800 ms
                time.sleep(0.8)
                text = request["messages"][-1]["content"]
                if "FAIL-ME" in text:
                    self.send_response(400)
                    self.send_header("Content-Length", "0")
                    self.end_headers()
                    return
                body, finish = [chunk({"content": "done: " + text.split("\n")[0][:60]})], "stop"
            elif not results:
                time.sleep(0.1)
                body = [call(0, "delegate", {"tasks": ["draft the English email", "draft the Chinese email 晚安", "summarize the notes"]})]
            else:
                time.sleep(0.1)
                body = [call(0, "task_done", {"summary": results[-1]["content"], "success": True})]
        else:  # 单轮：收完请求体后 300 ms 出首字，动作与结束之间再隔 100 ms
            time.sleep(0.3)
            body = [call(0, "click", {"x": 1, "y": 2})]
            after = [0.1]
        self.send_response(200)
        self.send_header("Content-Type", "text/event-stream")
        self.send_header("Connection", "close")
        self.end_headers()
        try:
            for piece in body:
                self.wfile.write(piece.encode())
                self.wfile.flush()
            for pause in after:
                time.sleep(pause)
            tail = chunk(finish=finish) + chunk(usage={"total_tokens": 100, "prompt_tokens": 90, "completion_tokens": 10}) + "data: [DONE]\n\n"
            self.wfile.write(tail.encode())
            self.wfile.flush()
        except (BrokenPipeError, ConnectionResetError):
            pass
        self.close_connection = True


lock = threading.Lock()
free_at = [0.0]


def throttle(size):
    """所有连接共享同一条上行链路。"""
    with lock:
        start = max(time.monotonic(), free_at[0])
        free_at[0] = start + size / RATE
        until = free_at[0]
    time.sleep(max(0.0, until - time.monotonic()))


def pump(src, dst, limited):
    try:
        while True:
            data = src.recv(8192)
            if not data:
                break
            if limited:
                throttle(len(data))
            dst.sendall(data)
    except OSError:
        pass
    finally:
        for s in (src, dst):
            try:
                s.shutdown(socket.SHUT_RDWR)
            except OSError:
                pass


def proxy():
    listener = socket.socket()
    listener.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
    listener.bind(("127.0.0.1", PROXY))
    listener.listen(32)
    while True:
        client, _ = listener.accept()
        upstream = socket.create_connection(("127.0.0.1", PORT))
        threading.Thread(target=pump, args=(client, upstream, True), daemon=True).start()
        threading.Thread(target=pump, args=(upstream, client, False), daemon=True).start()


threading.Thread(target=proxy, daemon=True).start()
ThreadingHTTPServer(("127.0.0.1", PORT), Handler).serve_forever()
