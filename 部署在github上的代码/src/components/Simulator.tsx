"use client";

import Link from "next/link";
import { useCallback, useEffect, useRef, useState } from "react";
import { diagnose } from "@/lib/diagnose";

type Line = { k: "out" | "err" | "sys"; t: string };
type WorkerMsg =
  | { type: "ready" }
  | { type: "status"; text: string }
  | { type: "out" | "err"; text: string }
  | { type: "display"; html: string }
  | { type: "clear" }
  | { type: "game"; name: string; data: ArrayBuffer }
  | { type: "done"; ok: boolean; ms: number; error?: string }
  | { type: "files"; list: [string, number][] }
  | { type: "filedata"; path: string; data: ArrayBuffer };
type Tab = "game" | "console" | "output" | "files";

const LS_CODE = "mk.sim.code.v131";
const LS_MIRROR = "mk.sim.mirror";
const FIXED_CELL = "/repo/v13/kaggle_cell.py";

/** copy / paste from web pages and chat apps often leaves invisible characters that Python rejects */
function sanitize(code: string): { code: string; fixed: number } {
  let fixed = 0;
  const out = code.replace(/^\uFEFF/, "").replace(/[\u00a0\u200b\u200c\u200d\u2060\uFEFF]/g, m => {
    fixed++;
    return m === "\u00a0" ? " " : "";
  });
  return { code: out, fixed };
}

function lineClass(l: Line): string {
  if (l.k === "err") return "text-red-300";
  if (l.k === "sys") return "text-sky-300";
  if (/Traceback|Error|FAIL/.test(l.t)) return "text-red-300";
  if (/\bSKIP\b/.test(l.t)) return "text-amber-300";
  if (/^\[v1[23]/.test(l.t)) return "text-cyan-300";
  if (/\bOK\b/.test(l.t)) return "text-emerald-300";
  return "text-slate-200";
}

const FRAME_ALLOW = "fullscreen; autoplay; pointer-lock; clipboard-write; gamepad; keyboard-map";
const FRAME_SANDBOX = "allow-scripts allow-same-origin allow-pointer-lock allow-modals allow-downloads allow-popups allow-popups-to-escape-sandbox";

export default function Simulator() {
  const taRef = useRef<HTMLTextAreaElement>(null);
  const workerRef = useRef<Worker | null>(null);
  const bufRef = useRef<Line[]>([]);
  const frameRef = useRef<HTMLIFrameElement>(null);
  const t0Ref = useRef(0);
  const pendingOpen = useRef("");
  const logEnd = useRef<HTMLDivElement>(null);
  const [lines, setLines] = useState<Line[]>([]);
  const [displays, setDisplays] = useState<string[]>([]);
  const [files, setFiles] = useState<[string, number][]>([]);
  const [game, setGame] = useState<{ name: string; url: string } | null>(null);
  const [tab, setTab] = useState<Tab>("console");
  const [status, setStatus] = useState("空闲");
  const [running, setRunning] = useState(false);
  const [elapsed, setElapsed] = useState(0);
  const [stats, setStats] = useState({ chars: 0, lines: 0 });
  const [mirror, setMirror] = useState(true);
  const [busyLoad, setBusyLoad] = useState("");
  const [tips, setTips] = useState<string[]>([]);

  const push = useCallback((k: Line["k"], t: string) => { bufRef.current.push({ k, t }); }, []);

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
      push("sys", `已载入 ${label}`);
    } catch (e) {
      push("err", `载入 ${label} 失败: ${(e as Error).message}`);
    }
    setBusyLoad("");
  }, [setCode, push]);

  // restore the last code, or start with the fixed loader
  useEffect(() => {
    let saved = "";
    try { saved = localStorage.getItem(LS_CODE) || ""; setMirror(localStorage.getItem(LS_MIRROR) !== "0"); } catch { /* ignore */ }
    if (saved.trim()) { if (taRef.current) taRef.current.value = saved; refreshStats(); }
    else void loadFrom(FIXED_CELL, "修复版加载器 (v13.1)");
  }, [loadFrom, refreshStats]);

  // flush the log buffer 8x per second (the worker can print thousands of lines)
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
  useEffect(() => { logEnd.current?.scrollIntoView({ block: "end" }); }, [lines, tab]);

  const killWorker = useCallback(() => { workerRef.current?.terminate(); workerRef.current = null; }, []);
  useEffect(() => killWorker, [killWorker]);
  useEffect(() => () => { if (game) URL.revokeObjectURL(game.url); }, [game]);

  const start = useCallback((raw: string) => {
    const { code, fixed } = sanitize(raw);
    if (!code.trim()) { push("err", "代码为空: 请粘贴 Kaggle 代码, 或点击上方的载入按钮。"); setTab("console"); return; }
    killWorker();
    setLines([]); setDisplays([]); setFiles([]); setGame(null); setTips([]);
    setRunning(true); setTab("console"); t0Ref.current = Date.now(); setElapsed(0);
    if (fixed) push("sys", `[模拟器] 已清理 ${fixed} 个不可见字符 (不间断空格 / 零宽字符), 它们常在复制粘贴时混入`);
    const w = new Worker("/mk-worker.mjs", { type: "module" });
    workerRef.current = w;
    const fail = (msg: string) => {
      push("err", msg); setTips(diagnose(msg, mirror));
      setRunning(false); setStatus("失败"); t0Ref.current = 0; setTab("console");
    };
    w.onerror = ev => fail("Worker 错误: " + (ev.message || "无法加载 /mk-worker.mjs (浏览器是否支持 module worker?)"));
    w.onmessage = ev => {
      const m = ev.data as WorkerMsg;
      switch (m.type) {
        case "ready": w.postMessage({ type: "run", code, mirror: mirror ? `${location.origin}/repo/` : "" }); break;
        case "status": setStatus(m.text); break;
        case "out": push("out", m.text); break;
        case "err": push("err", m.text); break;
        case "display": setDisplays(d => [...d, m.html]); break;
        case "clear": setDisplays([]); break;
        case "files": setFiles(m.list); break;
        case "game": {
          const url = URL.createObjectURL(new Blob([m.data], { type: "text/html" }));
          setGame({ name: m.name, url });
          break;
        }
        case "done":
          if (m.ok) {
            push("sys", `✔ 运行完成, 用时 ${(m.ms / 1000).toFixed(1)} s`);
          } else {
            push("err", m.error || "运行失败");
            setTips(diagnose(m.error || "", mirror));
          }
          setRunning(false); setStatus(m.ok ? "完成" : "出错"); t0Ref.current = 0;
          setTab(m.ok ? "game" : "console");
          break;
        case "filedata": {
          const name = m.path.split("/").pop() || "file";
          const url = URL.createObjectURL(new Blob([m.data], { type: name.endsWith(".html") ? "text/html" : "application/octet-stream" }));
          if (pendingOpen.current === m.path) { window.open(url, "_blank"); pendingOpen.current = ""; }
          else { const a = document.createElement("a"); a.href = url; a.download = name; a.click(); setTimeout(() => URL.revokeObjectURL(url), 8000); }
          break;
        }
      }
    };
  }, [killWorker, mirror, push]);

  const run = () => { const v = taRef.current?.value || ""; try { localStorage.setItem(LS_CODE, v); } catch { /* quota */ } start(v); };
  const stop = () => { killWorker(); setRunning(false); setStatus("已停止"); t0Ref.current = 0; push("sys", "■ 已停止 (Python 运行时已销毁, 下次运行会重新启动)"); };
  const askFile = (path: string, open: boolean) => { pendingOpen.current = open ? path : ""; workerRef.current?.postMessage({ type: "file", path }); };
  const fullscreen = () => { void frameRef.current?.requestFullscreen?.(); };
  const runSample = async (url: string, label: string) => {
    try {
      const r = await fetch(url, { cache: "no-store" });
      if (!r.ok) throw new Error("HTTP " + r.status);
      const t = await r.text();
      setCode(t);
      start(t);
    } catch (e) { push("err", `载入 ${label} 失败: ${(e as Error).message}`); }
  };
  const pasteFromClipboard = async () => {
    try { const t = await navigator.clipboard.readText(); if (t) { setCode(t); push("sys", `已从剪贴板粘贴 ${t.length} 个字符`); } else push("err", "剪贴板是空的"); }
    catch { push("err", "浏览器不允许读取剪贴板: 请点进左侧文本框后按 Ctrl+V (Mac: ⌘V)"); }
  };
  const copyLog = () => { void navigator.clipboard?.writeText(lines.map(l => l.t).join("\n")); };

  const btn = "rounded-md px-3 py-1.5 text-sm font-medium transition disabled:opacity-40 ";
  const lastDisplay = displays[displays.length - 1];
  const wrapped = lastDisplay ? `<!doctype html><html><body style="margin:0;background:#0b0f14;color:#cfe;font:14px system-ui">${lastDisplay}</body></html>` : "";
  const tabBtn = (t: Tab, label: string, n?: number) => (
    <button onClick={() => setTab(t)} className={"px-3 py-1.5 text-sm " + (tab === t ? "border-b-2 border-emerald-400 text-emerald-300" : "text-slate-400 hover:text-slate-200")}>
      {label}{n ? ` (${n})` : ""}
    </button>
  );

  return (
    <div className="flex h-screen flex-col bg-slate-950 text-slate-100">
      <header className="flex flex-wrap items-center gap-2 border-b border-slate-800 bg-slate-900 px-4 py-2">
        <div className="mr-2">
          <div className="text-base font-semibold text-emerald-300">MineKaggle · 浏览器 Kaggle 模拟器</div>
          <div className="text-xs text-slate-400">Pyodide (WebAssembly) · /kaggle/working · IPython.display · 与 Kaggle 相同的加载器流程</div>
        </div>
        <button onClick={run} disabled={running} className={btn + "bg-emerald-500 text-slate-950 hover:bg-emerald-400"}>▶ 运行</button>
        <button onClick={stop} disabled={!running} className={btn + "bg-red-500/90 hover:bg-red-400"}>■ 停止</button>
        <span className="mx-1 h-6 w-px bg-slate-700" />
        <button disabled={!!busyLoad} onClick={() => loadFrom(FIXED_CELL, "修复版加载器 (v13.1)")} className={btn + "bg-slate-700 hover:bg-slate-600"}>载入修复版加载器 (推荐)</button>
        <button disabled={running} onClick={() => runSample("/samples/selftest.py", "环境自检")} className={btn + "bg-slate-700 hover:bg-slate-600"}>环境自检</button>
        <button disabled={!!busyLoad} onClick={() => loadFrom("/samples/old_cell_with_bug.py", "原始报错版单元")} className={btn + "bg-slate-800 hover:bg-slate-700"}>载入原始报错版</button>
        <button onClick={pasteFromClipboard} className={btn + "bg-slate-800 hover:bg-slate-700"}>从剪贴板粘贴</button>
        <button onClick={() => setCode("")} className={btn + "bg-slate-800 hover:bg-slate-700"}>清空</button>
        <label className="ml-auto flex cursor-pointer items-center gap-2 text-xs text-slate-300" title="开启: 先用本站镜像 (/repo) 取文件, 即使 GitHub 上缺文件或目录名不对也能运行; 关闭: 只走 GitHub / jsDelivr (和真实 Kaggle 完全一样)">
          <input type="checkbox" checked={mirror} onChange={e => { setMirror(e.target.checked); try { localStorage.setItem(LS_MIRROR, e.target.checked ? "1" : "0"); } catch { /* ignore */ } }} />
          本站镜像优先
        </label>
        <Link href="/fix" className="text-xs text-sky-300 underline">报错原因与修复 →</Link>
      </header>

      <main className="grid min-h-0 flex-1 grid-cols-1 lg:grid-cols-[minmax(320px,36%)_1fr]">
        <section className="flex min-h-0 flex-col border-r border-slate-800">
          <div className="flex items-center justify-between bg-slate-900/60 px-3 py-1 text-xs text-slate-400">
            <span>Kaggle 代码: 直接粘贴完整单元 (支持 # %% 多单元; !pip / % 命令会被忽略)</span>
            <span>{stats.lines} 行 · {(stats.chars / 1024).toFixed(0)} KB</span>
          </div>
          <textarea
            ref={taRef}
            onChange={() => { refreshStats(); try { localStorage.setItem(LS_CODE, taRef.current?.value || ""); } catch { /* quota */ } }}
            spellCheck={false}
            wrap="off"
            placeholder="在这里粘贴你的 Kaggle 代码, 然后点「▶ 运行」…"
            className="min-h-0 flex-1 resize-none bg-slate-950 p-3 font-mono text-[12px] leading-5 text-slate-200 outline-none"
          />
        </section>

        <section className="flex min-h-0 flex-col">
          <div className="flex items-center gap-1 border-b border-slate-800 bg-slate-900/60 px-2">
            {tabBtn("game", "游戏")}
            {tabBtn("console", "控制台")}
            {tabBtn("output", "单元输出", displays.length)}
            {tabBtn("files", "文件", files.length)}
            <span className="ml-auto pr-2 text-xs text-slate-400">{status}{running ? ` · ${elapsed.toFixed(1)} s` : ""}</span>
          </div>

          {tips.length > 0 && (
            <div className="border-b border-amber-700/50 bg-amber-950/60 px-3 py-2 text-xs text-amber-200">
              {tips.map((t, i) => <div key={i}>💡 {t}</div>)}
            </div>
          )}

          <div className="min-h-0 flex-1 overflow-hidden">
            {tab === "game" && (game ? (
              <div className="flex h-full flex-col">
                <div className="flex items-center gap-2 bg-slate-900 px-3 py-1 text-xs text-slate-300">
                  <span>{game.name}</span>
                  <button onClick={fullscreen} className="rounded bg-slate-700 px-2 py-0.5 hover:bg-slate-600">全屏</button>
                  <a href={game.url} target="_blank" rel="noreferrer" className="rounded bg-slate-700 px-2 py-0.5 hover:bg-slate-600">新标签页打开</a>
                  <a href={game.url} download={game.name} className="rounded bg-slate-700 px-2 py-0.5 hover:bg-slate-600">下载 .html</a>
                  <span className="text-slate-500">点击游戏画面以捕获鼠标 · Esc 退出</span>
                </div>
                <iframe ref={frameRef} src={game.url} title="game" allow={FRAME_ALLOW} allowFullScreen sandbox={FRAME_SANDBOX} className="min-h-0 w-full flex-1 border-0 bg-black" />
              </div>
            ) : (
              <div className="grid h-full place-items-center p-6 text-center text-sm text-slate-500">
                {running ? "Python 正在构建游戏页面…" : "还没有游戏页面。点「▶ 运行」: 加载器会生成游戏并在这里打开。"}
              </div>
            ))}

            {tab === "console" && (
              <div className="h-full overflow-auto bg-black/60 p-3 font-mono text-[12px] leading-5">
                {lines.length === 0 && <div className="text-slate-500">控制台为空。点「▶ 运行」开始。</div>}
                {lines.map((l, i) => <div key={i} className={"whitespace-pre-wrap break-words " + lineClass(l)}>{l.t}</div>)}
                <div ref={logEnd} />
              </div>
            )}

            {tab === "output" && (wrapped
              ? <iframe title="display" srcDoc={wrapped} allow={FRAME_ALLOW} allowFullScreen sandbox={FRAME_SANDBOX} className="h-full w-full border-0 bg-black" />
              : <div className="grid h-full place-items-center p-6 text-sm text-slate-500">还没有 display() 输出。</div>)}

            {tab === "files" && (
              <div className="h-full overflow-auto p-3 text-sm">
                {files.length === 0 && <div className="text-slate-500">/kaggle/working 里还没有文件 (运行结束后显示)。</div>}
                {files.map(([p, n]) => (
                  <div key={p} className="flex items-center gap-3 border-b border-slate-800 py-1">
                    <span className="flex-1 truncate font-mono text-xs text-slate-300">{p}</span>
                    <span className="w-20 text-right text-xs text-slate-500">{n > 1048576 ? (n / 1048576).toFixed(1) + " MB" : Math.max(1, Math.round(n / 1024)) + " KB"}</span>
                    {p.endsWith(".html") && <button onClick={() => askFile(p, true)} className="rounded bg-slate-700 px-2 py-0.5 text-xs hover:bg-slate-600">打开</button>}
                    <button onClick={() => askFile(p, false)} className="rounded bg-slate-700 px-2 py-0.5 text-xs hover:bg-slate-600">下载</button>
                  </div>
                ))}
              </div>
            )}
          </div>
          {tab === "console" && lines.length > 0 && (
            <div className="flex justify-end border-t border-slate-800 bg-slate-900 px-3 py-1">
              <button onClick={copyLog} className="text-xs text-slate-400 hover:text-slate-200">复制日志</button>
            </div>
          )}
        </section>
      </main>
    </div>
  );
}
