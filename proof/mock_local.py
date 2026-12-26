"""模拟自建 OpenAI 兼容服务（vLLM / llama.cpp 风格）：reasoning 字段、无 id 的工具调用、
预缓存的非流式请求、免费额度 403。用法: python mock_local.py <端口> <请求记录.jsonl>"""
import json
import sys
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

PORT, LOG = int(sys.argv[1]), sys.argv[2]


class Handler(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def log_message(self, *args):
        pass

    def reply(self, status, body, kind="application/json"):
        data = body.encode("utf-8")
        self.send_response(status)
        self.send_header("Content-Type", kind)
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    def do_GET(self):
        self.reply(200, "{}")

    def do_POST(self):
        body = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
        key = self.headers.get("Authorization", "")[7:]
        with open(LOG, "a", encoding="utf-8") as f:
            f.write(json.dumps({"key": key, "body": body}, ensure_ascii=False) + "\n")
        if key == "quota":
            return self.reply(403, json.dumps({"error": {"message": "Free quota exhausted. To continue, disable the \"use free tier only\" mode."}}))
        if not body.get("stream"):
            time.sleep(0.05)
            return self.reply(200, json.dumps({"choices": [{"message": {"content": "."}}]}))

        turn = sum(1 for m in body["messages"] if m["role"] == "assistant")
        interleave = "@do press_keys" in body["messages"][0]["content"]
        chunks = []
        if turn == 0:
            thought = "Move down first.\n@do press_keys {\"keys\":[\"down\"]}\n@do press_keys {\"keys\":[\"delete\"]}\n" if interleave else "Press tab."
            chunks.append({"reasoning": thought})
            name, args = "press_keys", {"keys": ["tab"]}
        else:
            name, args = "task_done", {"summary": "ok", "success": True}
        # 故意不给 id
        chunks.append({"tool_calls": [{"index": 0, "type": "function", "function": {"name": name, "arguments": json.dumps(args)}}]})
        events = [{"choices": [{"delta": c}]} for c in chunks]
        events.append({"choices": [{"delta": {}, "finish_reason": "tool_calls"}]})
        events.append({"choices": [], "usage": {"total_tokens": 120, "prompt_tokens": 100, "completion_tokens": 20, "prompt_tokens_details": {"cached_tokens": 64}}})
        sse = "".join("data: " + json.dumps(e) + "\n\n" for e in events) + "data: [DONE]\n\n"
        self.reply(200, sse, "text/event-stream")


ThreadingHTTPServer(("127.0.0.1", PORT), Handler).serve_forever()
