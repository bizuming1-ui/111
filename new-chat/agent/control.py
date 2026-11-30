#!/usr/bin/env python3
"""
ScreenBeam 控制代理（Python + C）—— 与 screenbeam-agent.ps1 协议完全相同的备用实现。

适用场景：PowerShell 处于「受限语言模式」(AppLocker / WDAC) 无法 Add-Type，或你更习惯 Python。
输入注入由 C 库 native/inputsim.c（Windows SendInput）完成；屏幕推流复用 agent.py 的 mss + C 差分 + C++ QoS。

    pip install -r requirements.txt
    python control.py --server https://你的站点 --code <会话号> --token <代理令牌>
    （网页「AI 控制」页创建会话后会直接给出完整命令）

支持动作：powershell / windows / focus_window / click / move / drag / scroll / type / key / open /
          clipboard / screen_info / wait。ui_tree / ui_invoke / browser 请使用 PowerShell 代理。
"""
from __future__ import annotations

import argparse
import json
import os
import platform
import shutil
import subprocess
import sys
import threading
import time
import urllib.error

from agent import Source, http, stream_loop
from native import FrameDiff, Input, Qos

VK = {
    "ctrl": 0x11, "control": 0x11, "shift": 0x10, "alt": 0x12, "win": 0x5B, "windows": 0x5B, "cmd": 0x5B,
    "enter": 0x0D, "return": 0x0D, "tab": 0x09, "esc": 0x1B, "escape": 0x1B, "space": 0x20, "backspace": 0x08,
    "delete": 0x2E, "del": 0x2E, "insert": 0x2D, "home": 0x24, "end": 0x23, "pageup": 0x21, "pagedown": 0x22,
    "up": 0x26, "down": 0x28, "left": 0x25, "right": 0x27, "capslock": 0x14, "printscreen": 0x2C, "apps": 0x5D,
}


class Agent:
    def __init__(self, server: str, code: str, token: str):
        self.base = f"{server.rstrip('/')}/api/control/{code}"
        self.hdr = {"x-agent-token": token, "Content-Type": "application/json"}
        self.inp = Input()

    # ------------------------------ 通信 ------------------------------
    def api(self, method: str, path: str, body: dict | None = None, timeout: float = 30):
        data = json.dumps(body, ensure_ascii=False).encode() if body is not None else None
        return http(method, f"{self.base}/{path}", data, self.hdr, timeout)

    def aborted(self, base: int) -> bool:
        try:
            r = self.api("GET", "ping", timeout=5)
            return bool(r.get("end")) or r.get("abort", 0) > base
        except (urllib.error.URLError, OSError):
            return False

    # ------------------------------ 动作 ------------------------------
    def vk(self, name: str) -> int:
        k = name.strip().lower()
        if k in VK:
            return VK[k]
        if k.startswith("f") and k[1:].isdigit() and 1 <= int(k[1:]) <= 24:
            return 0x70 + int(k[1:]) - 1
        if len(k) == 1:
            return self.inp.vk(k)
        raise ValueError(f"未知按键：{name}")

    def keys(self, spec: str):
        for chord in spec.split():
            self.inp.chord([self.vk(p) for p in chord.split("+") if p])
            time.sleep(0.05)

    def resolve_hwnd(self, x: dict) -> int:
        if x.get("hwnd"):
            return int(x["hwnd"])
        if x.get("title"):
            for w in self.inp.windows():
                if x["title"].lower() in w["title"].lower():
                    return w["hwnd"]
            raise RuntimeError(f"找不到标题包含 '{x['title']}' 的窗口")
        return self.inp.foreground()

    def run_ps(self, code: str, timeout: int, abort_base: int) -> str:
        exe = shutil.which("pwsh") or shutil.which("powershell")
        if not exe:
            raise RuntimeError("未找到 pwsh / powershell")
        prelude = "$OutputEncoding=[Console]::OutputEncoding=[Text.Encoding]::UTF8;$ProgressPreference='SilentlyContinue';\n"
        p = subprocess.Popen([exe, "-NoProfile", "-NonInteractive", "-Command", prelude + code], stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
        t0 = last = time.time()
        while True:
            try:
                out, _ = p.communicate(timeout=0.25)
                return out.decode("utf-8", "replace").rstrip()
            except subprocess.TimeoutExpired:
                now = time.time()
                if now - t0 > timeout:
                    p.kill()
                    raise RuntimeError(f"运行超过 {timeout} 秒，已终止")
                if now - last >= 2:
                    last = now
                    if self.aborted(abort_base):
                        p.kill()
                        raise RuntimeError("已被网页端紧急停止")

    def do(self, a: dict, abort_base: int) -> str:
        t, x = a["type"], a.get("args") or {}
        need_c = {"windows", "focus_window", "click", "move", "drag", "scroll", "type", "key", "screen_info"}
        if t in need_c and not self.inp.supported:
            raise RuntimeError("C 输入库不可用（仅 Windows；需要 gcc/MinGW 或预编译的 inputsim.dll）")
        if t == "powershell":
            return self.run_ps(str(x.get("code", "")), max(1, min(600, int(x.get("timeoutSec", 60)))), abort_base)
        if t == "windows":
            return "\n".join(f"hwnd={w['hwnd']} | pid {w['pid']} | {w['rect']} | {w['state']} | {w['title']}" for w in self.inp.windows())
        if t == "focus_window":
            h = self.resolve_hwnd(x)
            self.inp.focus(h)
            time.sleep(0.25)
            return f"已激活 hwnd={h}"
        if t == "click":
            b = {"right": 1, "middle": 2}.get(str(x.get("button", "left")).lower(), 0)
            self.inp.click(int(x["x"]), int(x["y"]), b, 2 if x.get("double") else 1)
            return f"已点击 ({int(x['x'])}, {int(x['y'])})"
        if t == "move":
            self.inp.move(int(x["x"]), int(x["y"]))
            return "光标已移动"
        if t == "drag":
            self.inp.drag(int(x["x1"]), int(x["y1"]), int(x["x2"]), int(x["y2"]))
            return "已拖动"
        if t == "scroll":
            if "x" in x and "y" in x:
                self.inp.move(int(x["x"]), int(x["y"]))
            self.inp.wheel(int(x["dy"]))
            return f"已滚动 {int(x['dy'])}"
        if t == "type":
            s = str(x.get("text", ""))
            self.inp.text(s, int(x.get("delayMs", 5)))
            return f"已键入 {len(s)} 个字符"
        if t == "key":
            self.keys(str(x.get("keys", "")))
            return f"已按键 {x.get('keys')}"
        if t == "open":
            target = str(x.get("target", ""))
            if sys.platform == "win32":
                os.startfile(target)  # type: ignore[attr-defined]
            else:
                subprocess.Popen(["xdg-open", target])
            return f"已打开 {target}"
        if t == "clipboard":
            if x.get("op") == "set":
                self.run_ps("Set-Clipboard -Value " + json.dumps(str(x.get("text", ""))), 20, abort_base)
                return "已写入剪贴板"
            return self.run_ps("Get-Clipboard -Raw", 20, abort_base)
        if t == "screen_info":
            w, h = self.inp.screen()
            cx, cy = self.inp.cursor()
            return f"屏幕 {w}x{h}；光标 {cx},{cy}；前台窗口 hwnd={self.inp.foreground()}"
        if t == "wait":
            time.sleep(max(0, min(30000, int(x.get("ms", 0)))) / 1000)
            return "已等待"
        raise RuntimeError(f"此 Python 代理不支持动作 {t}，请使用 screenbeam-agent.ps1")

    def hello(self):
        info = {"host": platform.node(), "user": os.environ.get("USERNAME") or os.environ.get("USER", ""), "os": sys.platform, "ps": "python " + sys.version.split()[0],
                "screen": "", "browser": "", "uia": False, "kind": "python+c"}
        if self.inp.supported:
            try:
                info["screen"] = "%dx%d" % self.inp.screen()
            except RuntimeError:
                pass
        self.api("POST", "hello", info)

    def loop(self):
        self.hello()
        print("  已连接。网页端现在可以下发动作；Ctrl+C 终止。\n", flush=True)
        fails = 0
        while True:
            try:
                r = self.api("GET", "next", timeout=40)
                fails = 0
                if r.get("end"):
                    print("  会话已被网页端结束。")
                    return
                for a in r.get("actions", []):
                    print(f"  [{a['id']}] {a['type']} {json.dumps(a.get('args'), ensure_ascii=False)[:240]}", flush=True)
                    t0, ok = time.time(), True
                    try:
                        out = str(self.do(a, int(r.get("abort", 0))))
                    except Exception as e:  # noqa: BLE001 —— 任何动作异常都要回传给网页
                        ok, out = False, f"{type(e).__name__}: {e}"
                    print(f"      {'✓' if ok else '✗ ' + out} {int((time.time() - t0) * 1000)} ms", flush=True)
                    self.api("POST", "result", {"id": a["id"], "ok": ok, "output": out, "ms": int((time.time() - t0) * 1000)})
            except urllib.error.HTTPError as e:
                if e.code in (403, 410):
                    print("  会话已失效（已结束或令牌无效），代理退出。")
                    return
                fails += 1
            except (urllib.error.URLError, OSError):
                fails += 1
            if fails:
                if fails >= 40:
                    print("  连续失败过多，代理退出。")
                    return
                time.sleep(min(15, 2 ** min(fails, 4)))


def main() -> int:
    ap = argparse.ArgumentParser(description="ScreenBeam 控制代理（Python + C）")
    ap.add_argument("--server", required=True)
    ap.add_argument("--code", required=True)
    ap.add_argument("--token", required=True)
    ap.add_argument("--yes", action="store_true", help="跳过启动确认")
    ap.add_argument("--no-screen", action="store_true", help="不推送屏幕画面")
    ap.add_argument("--monitor", type=int, default=1)
    ap.add_argument("--fps", type=float, default=6.0)
    a = ap.parse_args()

    print(f"\n  ScreenBeam 控制代理（Python + C）\n  站点 {a.server}\n  会话 {a.code}\n  该会话的网页端将能够：运行命令、操作窗口 / 鼠标 / 键盘。危险动作会在网页上等你确认。\n")
    if not a.yes and input("  只有这是你自己刚刚在网页上创建的会话才输入 YES 继续：").strip() != "YES":
        print("  已取消。")
        return 1

    ag = Agent(a.server, a.code, a.token)
    print(f"  C 输入库：{'可用' if ag.inp.supported else '不可用（非 Windows 或未编译）'}")

    stop = threading.Event()
    fd = None
    if not a.no_screen:
        try:
            src = Source(a.monitor, False)
            fd = FrameDiff(src.w, src.h)
            qos = Qos(a.fps, 3000.0)
            threading.Thread(target=stream_loop, args=(a.server.rstrip("/"), a.code, a.token, src, fd, qos, 0, stop, lambda *_: None), daemon=True).start()
            print(f"  屏幕推流：{src.w}x{src.h} · 差分={'C' if fd.native else 'Python'}")
        except Exception as e:  # noqa: BLE001
            print(f"  屏幕推流未启动：{e}")
    try:
        ag.loop()
    except KeyboardInterrupt:
        pass
    finally:
        stop.set()
        time.sleep(0.2)
        if fd:
            fd.close()
        print("  代理已停止。")
    return 0


if __name__ == "__main__":
    sys.exit(main())
