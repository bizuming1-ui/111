"use client";

import { useCallback, useEffect, useRef, useState } from "react";

type Line = { k: "out" | "err" | "sys"; t: string };
type WorkerMsg =
  | { type: "ready" }
  | { type: "status"; text: string }
  | { type: "out" | "err"; text: string }
  | { type: "display"; html: string }
  | { type: "clear" }
  | { type: "done"; ok: boolean; ms: number; error?: string }
  | { type: "files"; list: [string, number][] }
  | { type: "filedata"; path: string; data: ArrayBuffer };

const LS_CODE = "mk.sim.code.v13";
const LS_MIRROR = "mk.sim.mirror";

const SELF_TEST = `# 环境自检: Python / 标准库 / 到 GitHub 的网络
import sys, time, hashlib, zlib, json
print("Python", sys.version.split()[0], "| platform:", sys.platform)
print("zlib ok:", len(zlib.compress(b"x" * 1000)) < 100, "| sha256 ok:", hashlib.sha256(b"a").hexdigest()[:8] == "ca978112")
from js import XMLHttpRequest
def probe(url):
    t = time.time()
    try:
        x = XMLHttpRequest.new(); x.open("GET", url, False); x.send()
        return "HTTP %s  %d bytes  %.0f ms" % (x.status, len(str(x.responseText)), (time.time() - t) * 1000)
    except Exception as e:
        return "FAILED " + str(e)[:80]
for u in ("/repo/v13/manifest.json", "https://raw.githubusercontent.com/bizuming1-ui/111/main/mc", "https://cdn.jsdelivr.net/gh/bizuming1-ui/111@main/mc", "/api/gh?path=mc"):
    print("%-70s %s" % (u[:70], probe(u)))
print("done")
`;

function lineClass(l: Line): string {
  if (l.k === "err") return "text-red-300";
  if (l.k === "sys") return "text-sky-300";
  if (/Traceback|Error|FAIL/.test(l.t)) return "text-red-300";
  if (/\bSKIP\b/.test(l.t)) return "text-amber-300";
  if (/^\[v12/.test(l.t)) return "text-cyan-300";
  if (/\bOK\b/.test(l.t)) return "text-emerald-300";
  return "text-slate-200";
}

export default function Simulator() {
  const taRef = useRef<HTMLTextAreaElement>(null);
  const workerRef = useRef<Worker | null>(null);
  const bufRef = useRef<Line[]>([]);
  const frameRef = useRef<HTMLIFrameElement>(null);
  const t0Ref = useRef(0);
  const [lines, setLines] = useState<Line[]>([]);
  const [displays, setDisplays] = useState<string[]>([]);
  const [files, setFiles] = useState<[string, number][]>([]);
  const [tab, setTab] = useState<"console" | "output" | "files">("console");
  const [status, setStatus] = useState("空闲");
  const [running, setRunning] = useState(false);
  const [elapsed, setElapsed] = useState(0);
  const [stats, setStats] = useState({ chars: 0, lines: 0 });
  const [mirror, setMirror] = useState(true);
  const [busyLoad, setBusyLoad] = useState("");
  const logEnd = useRef<HTMLDivElement>(null);
  const pendingOpen = useRef("");

  const refreshStats = useCallback(() => {
    const v = taRef.current?.value ?? "";
    setStats({ chars: v.length, lines: v ? v.split("\n").length : 0 });
  }, []);

  const setCode = useCallback((v: string) => {
    if (taRef.current) taRef.current.value = v;
    refreshStats();
    try { localStorage.setItem(LS_CODE, v); } catch { /* quota */ }
  }, [refreshStats]);

  const loadFrom = useCallback(async (url: string, label: string) => {
    setBusyLoad(label);
    try {
      const r = await fetch(url, { cache: "no-store" });
      if (!r.ok) throw new Error("HTTP " + r.status);
      setCode(await r.text());
      bufRef.current.push({ k: "sys", t: `已载入 ${label}` });
    } catch (e) {
      bufRef.current.push({ k: "err", t: `载入 ${label} 失败: ${(e as Error).message}` });
    }
    setBusyLoad("");
  }, [setCode]);

  // restore / default code
  useEffect(() => {
    let saved = "";
    try { saved = localStorage.getItem(LS_CODE) || ""; setMirror(localStorage.getItem(LS_MIRROR) !== "0"); } catch { /* ignore */ }
    if (saved.trim()) { if (taRef.current) taRef.current.value = saved; refreshStats(); }
    else loadFrom("/repo/v13/kaggle_cell.py", "v13 Zenith 加载器单元");
  }, [loadFrom, refreshStats]);

  // flush the log buffer 8x per second
  useEffect(() => {
    const id = setInterval(() => {
      if (bufRef.current.length) {
        const add = bufRef.current.splice(0);
        setLines(prev => { const n = prev.concat(add); return n.length > 4000 ? n.slice(-4000) : n; });
      }
      if (t0Ref.current) setElapsed((Date.now() - t0Ref.current) / 1000);
    }, 125);
    return () => clearInterval(id);
  }, []);
  useEffect(() => { logEnd.current?.scrollIntoView({ block: "end" }); }, [lines]);

  const killWorker = useCallback(() => { workerRef.current?.terminate(); workerRef.current = null; }, []);
  useEffect(() => killWorker, [killWorker]);

  const start = useCallback((code: string) => {
    if (!code.trim()) { bufRef.current.push({ k: "err", t: "代码为空: 请粘贴 Kaggle 代码, 或点击上方的载入按钮。" }); return; }
    killWorker();
    setLines([]); setDisplays([]); setFiles([]); setRunning(true); setTab("console"); t0Ref.current = Date.now(); setElapsed(0);
    const w = new Worker("/mk-worker.mjs", { type: "module" });
    workerRef.current = w;
    w.onerror = ev => {
      bufRef.current.push({ k: "err", t: "Worker 错误: " + (ev.message || "无法加载 /mk-worker.mjs (浏览器是否支持 module worker?)") });
      setRunning(false); setStatus("失败"); t0Ref.current = 0;
    };
    w.onmessage = ev => {
      const m = ev.data as WorkerMsg;
      switch (m.type) {
        case "ready": w.postMessage({ type: "run", code, mirror: mirror ? `${location.origin}/repo/` : "" }); break;
        case "status": setStatus(m.text); break;
        case "out": bufRef.current.push({ k: "out", t: m.text }); break;
        case "err": bufRef.current.push({ k: "err", t: m.text }); break;
        case "display": setDisplays(d => [...d, m.html]); setTab("output"); break;
        case "clear": setDisplays([]); break;
        case "files": setFiles(m.list); break;
        case "done":
          bufRef.current.push(m.ok ? { k: "sys", t: `✔ 运行完成, 用时 ${(m.ms / 1000).toFixed(1)} s` } : { k: "err", t: m.error || "运行失败" });
          setRunning(false); setStatus(m.ok ? "完成" : "出错"); t0Ref.current = 0;
          if (!m.ok) setTab("console");
          break;
        case "filedata": {
          const name = m.path.split("/").pop() || "file";
          const blob = new Blob([m.data], { type: name.endsWith(".html") ? "text/html" : "application/octet-stream" });
          const url = URL.createObjectURL(blob);
          if (pendingOpen.current === m.path) { window.open(url, "_blank"); pendingOpen.current = ""; }
          else { const a = document.createElement("a"); a.href = url; a.download = name; a.click(); setTimeout(() => URL.revokeObjectURL(url), 8000); }
          break;
        }
      }
    };
  }, [killWorker, mirror]);

  const run = () => { try { localStorage.setItem(LS_CODE, taRef.current?.value || ""); } catch { /* quota */ } start(taRef.current?.value || ""); };
  const stop = () => { killWorker(); setRunning(false); setStatus("已停止"); t0Ref.current = 0; bufRef.current.push({ k: "sys", t: "■ 已停止 (Python 运行时已销毁, 下次运行会重新启动)" }); };
  const askFile = (path: string, open: boolean) => { pendingOpen.current = open ? path : ""; workerRef.current?.postMessage({ type: "file", path }); };
  const fullscreen = () => frameRef.current?.requestFullscreen?.();

  const btn = "rounded-md px-3 py-1.5 text-sm font-medium transition disabled:opacity-40 ";
  const last = displays[displays.length - 1];
  const wrapped = last ? `<!doctype html><html><body style="margin:0;background:#0b0f14;color:#cfe;font:14px system-ui">${last}</body></html>` : "";

  return (
    <div className="flex h-screen flex-col bg-slate-950 text-slate-100">
      <header className="flex flex-wrap items-center gap-2 border-b border-slate-800 bg-slate-900 px-4 py-2">
        <div className="mr-2">
          <div className="text-base font-semibold text-emerald-300">MineKaggle · 浏览器 Kaggle 模拟器</div>
          <div className="text-xs text-slate-400">Pyodide (WebAssembly) · 与 Kaggle 相同的 /kaggle/working · IPython.display · 联网流式拉取 GitHub</div>
        </div>
        <button onClick={run} disabled={running} className={btn + "bg-emerald-500 text-slate-950 hover:bg-emerald-400"}>▶ 运行</button>
        <button onClick={stop} disabled={!running} className={btn + "bg-red-500/90 hover:bg-red-400"}>■ 停止</button>
        <span className="mx-1 h-6 w-px bg-slate-700" />
        <button disabled={!!busyLoad} onClick={() => loadFrom("/repo/v13/kaggle_cell.py", "v13 Zenith 加载器单元")} className={btn + "bg-slate-700 hover:bg-slate-600"}>载入 v13 加载器 (推荐)</button>
        <button disabled={!!busyLoad} onClick={() => loadFrom("/repo/mc", "v11 原版 mc")} className={btn + "bg-slate-700 hover:bg-slate-600"}>载入 v11 原版</button>
        <button disabled={!!busyLoad} onClick={() => loadFrom("/api/gh?path=mc", "GitHub 上的 mc")} className={btn + "bg-slate-700 hover:bg-slate-600"}>从 GitHub 载入 mc</button>
        <button disabled={running} onClick={() => { setCode(SELF_TEST); start(SELF_TEST); }} className={btn + "bg-slate-700 hover:bg-slate-600"}>环境自检</button>
        <button onClick={() => setCode("")} className={btn + "bg-slate-800 hover:bg-slate-700"}>清空</button>
        <label className="ml-auto flex cursor-pointer items-center gap-2 text-xs text-slate-300" title="开启: 先用本站镜像 (/repo) 取 v12 文件, 即使你还没把 v12 推到 GitHub 也能运行; 关闭: 只走 GitHub / jsDelivr">
          <input type="checkbox" checked={mirror} onChange={e => { setMirror(e.target.checked); try { localStorage.setItem(LS_MIRROR, e.target.checked ? "1" : "0"); } catch { /* ignore */ } }} />
          本站镜像优先
        </label>
        <a href="/deploy" className="text-xs text-sky-300 underline">GitHub 部署说明 →</a>
      </header>

      <main className="grid min-h-0 flex-1 grid-cols-1 lg:grid-cols-[minmax(320px,38%)_1fr]">
        <section className="flex min-h-0 flex-col border-r border-slate-800">
          <div className="flex items-center justify-between bg-slate-900/60 px-3 py-1 text-xs text-slate-400">
            <span>Kaggle 代码 (直接粘贴完整单元; 支持 # %% 多单元, !pip / % 命令会被忽略)</span>
            <span>{stats.lines} 行 · {(stats.chars / 1024).toFixed(0)} KB</span>
          </div>
          <textarea
            ref={taRef}
            spellCheck={false}
            onChange={refreshStats}
            onDragOver={e => e.preventDefault()}
            onDrop={async e => { e.preventDefault(); const f = e.dataTransfer.files?.[0]; if (f) setCode(await f.text()); }}
            placeholder="在这里粘贴 Kaggle 代码…  (也可以把 .py / .txt 文件拖进来)"
            className="min-h-0 flex-1 resize-none bg-slate-950 p-3 font-mono text-[12px] leading-[1.45] text-slate-200 outline-none"
            wrap="off"
          />
        </section>

        <section className="flex min-h-0 flex-col">
          <div className="flex items-center gap-1 bg-slate-900/60 px-3 py-1 text-sm">
            {(["console", "output", "files"] as const).map(t => (
              <button key={t} onClick={() => setTab(t)} className={"rounded px-3 py-1 " + (tab === t ? "bg-slate-700 text-white" : "text-slate-400 hover:text-white")}>
                {t === "console" ? "控制台" : t === "output" ? `输出${displays.length ? ` (${displays.length})` : ""}` : `文件${files.length ? ` (${files.length})` : ""}`}
              </button>
            ))}
            <span className="ml-auto flex items-center gap-2 text-xs text-slate-400">
              {running && <span className="inline-block h-2 w-2 animate-pulse rounded-full bg-emerald-400" />}
              {status}{running || elapsed ? ` · ${elapsed.toFixed(1)} s` : ""}
            </span>
          </div>

          <div className={"min-h-0 flex-1 overflow-auto bg-black/60 p-3 font-mono text-[12px] leading-[1.5] " + (tab === "console" ? "" : "hidden")}>
            {lines.length === 0 && <div className="text-slate-500">点击「▶ 运行」。首次运行需要加载约 13 MB 的 Python 运行时 (之后由浏览器缓存)。</div>}
            {lines.map((l, i) => <div key={i} className={"whitespace-pre-wrap break-all " + lineClass(l)}>{l.t}</div>)}
            <div ref={logEnd} />
          </div>

          <div className={"relative min-h-0 flex-1 bg-black " + (tab === "output" ? "" : "hidden")}>
            {last ? (
              <>
                <iframe
                  ref={frameRef}
                  key={displays.length + ":" + last.length}
                  title="notebook output"
                  srcDoc={wrapped}
                  className="h-full w-full border-0"
                  allow="fullscreen; autoplay; pointer-lock; clipboard-write; gamepad; accelerometer"
                  allowFullScreen
                  sandbox="allow-scripts allow-same-origin allow-pointer-lock allow-modals allow-downloads allow-popups allow-forms"
                />
                <button onClick={fullscreen} className="absolute right-3 top-3 rounded bg-slate-900/80 px-2 py-1 text-xs hover:bg-slate-700">⛶ 全屏</button>
              </>
            ) : <div className="p-4 text-sm text-slate-500">notebook 调用 display() 的内容会显示在这里 (游戏窗口就在这里)。</div>}
          </div>

          <div className={"min-h-0 flex-1 overflow-auto bg-slate-950 p-3 text-sm " + (tab === "files" ? "" : "hidden")}>
            {files.length === 0 ? <div className="text-slate-500">运行结束后列出 /kaggle/working 里的文件。</div> : (
              <table className="w-full text-left text-xs">
                <thead className="text-slate-400"><tr><th className="py-1">文件</th><th>大小</th><th /></tr></thead>
                <tbody>
                  {files.map(([p, s]) => (
                    <tr key={p} className="border-t border-slate-800">
                      <td className="py-1.5 font-mono">{p}</td>
                      <td>{s > 1048576 ? (s / 1048576).toFixed(2) + " MB" : (s / 1024).toFixed(1) + " KB"}</td>
                      <td className="space-x-2 whitespace-nowrap text-right">
                        {p.endsWith(".html") && <button onClick={() => askFile(p, true)} className="rounded bg-emerald-600 px-2 py-0.5 hover:bg-emerald-500">▶ 新标签页打开</button>}
                        <button onClick={() => askFile(p, false)} className="rounded bg-slate-700 px-2 py-0.5 hover:bg-slate-600">下载</button>
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            )}
          </div>
        </section>
      </main>
    </div>
  );
}
