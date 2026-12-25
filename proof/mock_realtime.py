#!/usr/bin/env python3
"""Qwen-Omni-Realtime WebSocket 接口的本地模拟（仅标准库），按官方文档校验协议，仅供自证测试。

由 mock_bailian.py 在收到 /api-ws/v1/realtime 升级请求时调用。
Key 含 "rtfail" 时握手返回 401；含 "rtslow" 时回复前等待 1.5 秒。
"""
import base64
import hashlib
import json
import struct
import time

GUID = "258EAFA5-E914-47DA-95CA-C5AB0DC85B11"


def read_exact(stream, n):
    data = stream.read(n)
    if len(data) < n:
        raise ConnectionError("closed")
    return data


def read_message(stream, out):
    payload = b""
    while True:
        head = read_exact(stream, 2)
        fin, opcode = head[0] & 0x80, head[0] & 0x0F
        size = head[1] & 0x7F
        if size == 126:
            size = struct.unpack(">H", read_exact(stream, 2))[0]
        elif size == 127:
            size = struct.unpack(">Q", read_exact(stream, 8))[0]
        mask = read_exact(stream, 4) if head[1] & 0x80 else b"\0\0\0\0"
        raw = read_exact(stream, size)
        if raw:
            repeat = (mask * (size // 4 + 1))[:size]
            raw = (int.from_bytes(raw, "big") ^ int.from_bytes(repeat, "big")).to_bytes(size, "big")
        if opcode == 8:
            return None
        if opcode == 9:
            write_frame(out, raw, 10)
            continue
        if opcode == 10:  # 客户端保活帧，不是消息内容
            continue
        payload += raw
        if fin:
            return json.loads(payload)


def write_frame(out, data, opcode=1):
    n = len(data)
    if n < 126:
        head = bytes([0x80 | opcode, n])
    elif n < 65536:
        head = bytes([0x80 | opcode, 126]) + struct.pack(">H", n)
    else:
        head = bytes([0x80 | opcode, 127]) + struct.pack(">Q", n)
    out.write(head + data)
    out.flush()


def serve(handler, log_path):
    key = handler.headers.get("Authorization", "")[7:]
    handler.close_connection = True
    if not key or "rtfail" in key or "model=" not in handler.path:
        handler.reply(401, {"error": {"message": "Incorrect API key"}})
        return
    accept = base64.b64encode(hashlib.sha1((handler.headers["Sec-WebSocket-Key"] + GUID).encode()).digest()).decode()
    handler.wfile.write(("HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n"
                         f"Sec-WebSocket-Accept: {accept}\r\n\r\n").encode())
    handler.wfile.flush()

    def send(**event):
        write_frame(handler.wfile, json.dumps(event, ensure_ascii=False).encode())

    def log(**entry):
        if log_path:
            with open(log_path, "a", encoding="utf-8") as f:
                f.write(json.dumps({"key": key, "realtime": True, "path": handler.path, **entry}, ensure_ascii=False) + "\n")

    def fail(message):
        send(type="error", error={"type": "invalid_request_error", "message": message})

    session, audio_bytes, images, turns = None, 0, 0, 0
    exec_step, verifies, calls_made = 0, 0, 0

    def call(name, args):
        nonlocal calls_made
        calls_made += 1
        send(type="response.function_call_arguments.done", call_id=f"omni_call_{calls_made}", name=name, arguments=json.dumps(args, ensure_ascii=False))
    send(type="session.created", session={})
    try:
        while True:
            event = read_message(handler.rfile, handler.wfile)
            if event is None:
                return
            kind = event.get("type")
            if kind == "session.update":
                session = event["session"]
                log(event=kind, session=session)
                send(type="session.updated", session=session)
                continue
            if session is None:
                fail("session.update must come first")
                continue
            if kind == "conversation.item.create":
                item = event.get("item", {})
                if item.get("type") != "function_call_output" or not item.get("call_id"):
                    fail("only function_call_output items are supported")
                    continue
                log(event=kind, call_id=item["call_id"], output=item.get("output"))
                send(type="conversation.item.created", item=item)
            elif kind == "input_audio_buffer.append":
                audio_bytes += len(base64.b64decode(event["audio"]))
                log(event=kind)
            elif kind == "input_image_buffer.append":
                data = event["image"]
                log(event=kind, size=len(data))
                if not audio_bytes:
                    fail("append audio before image")
                elif len(data) > 262144:
                    fail("image larger than 256KB")
                elif not base64.b64decode(data)[:2] == b"\xff\xd8":
                    fail("image must be JPEG")
                else:
                    images += 1
            elif kind == "input_audio_buffer.commit":
                log(event=kind)
                if not audio_bytes:
                    fail("empty audio buffer")
                    continue
                send(type="input_audio_buffer.committed", item_id="item_1")
                if session.get("input_audio_transcription"):
                    send(type="conversation.item.input_audio_transcription.completed", transcript="打开记事本")
                audio_bytes = 0
            elif kind == "response.create":
                log(event=kind, images=images, at=time.time())
                if session.get("turn_detection") is not None:
                    fail("manual mode expected")
                    continue
                if "rtslow" in key:
                    time.sleep(1.5)
                turns += 1
                send(type="response.created", response={})
                tools = [t["function"]["name"] for t in session.get("tools") or []]
                if "report_screen" in tools:
                    verifies += 1
                    loading = "omniloading" in key and verifies == 1
                    call("report_screen", {"state": "loading" if loading else "ready", "outcome": "pending" if loading else "succeeded",
                                           "note": "Page is still loading." if loading else "The expected change is visible on screen."})
                    send(type="response.done", response={"status": "completed"})
                    images = 0
                    continue
                if "finish" in tools:
                    step = [("click", {"x": 500, "y": 400}), ("type_text", {"text": "hello", "press_enter": True}),
                            ("finish", {"success": True, "summary": "hello is visible in the chat"})]
                    name, args = step[min(exec_step, 2)]
                    exec_step += 1
                    call(name, args)
                    send(type="response.done", response={"status": "completed"})
                    images = 0
                    continue
                for piece in ("state=ready; ", f"Screen is stable and the target window is in front (look {turns}, {images} frames)"):
                    send(type="response.text.delta", delta=piece)
                send(type="response.done", response={"status": "completed"})
                images = 0
            else:
                fail(f"unknown event {kind}")
    except (ConnectionError, BrokenPipeError, OSError):
        pass
