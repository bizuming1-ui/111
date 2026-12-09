"use client";

import { useCallback, useEffect, useMemo, useRef, useState } from "react";

type Line = { t: "out" | "err" | "sys"; s: string };
type Status = "idle" | "booting" | "running" | "done" | "error";
type FileEntry = [string, number];

const CELLS = {
  v17: { label: "v17 Lumen (推荐)", url: "/kaggle/kaggle_cell_v17.py" },
  v16: { label: "v16 Vanguard (原版)", url: "/kaggle/kaggle_cell_v16.py" },
} as const;
type CellId = keyof typeof CELLS;

const fmtKB = (n: number) => (n >= 1024 * 1024 ? (n / 1048576).toFixed(1) + " MB" : Math.max(1, Math.round(n / 1024)) + " KB");

export default function Simulator() {
  const [code, setCode] = useState("");
  const [cell, setCell] = useState<CellId | "custom">("v17");
  const [status, setStatus] = useState<Status>("idle");
  const [statusText, setStatusText] = useState("就绪 · 点击「运行」");
  const [lines, setLines] = useState<Line[]>([]);
  const [displays, setDisplays] = useState<string[]>([]);
  const [files, setFiles] = useState<FileEntry[]>([]);
  const [gameUrl, setGameUrl] = useState<string | null>(null);
  const [gameName, setGameName] = useState("minekaggle.html");
  const [tab, setTab] = useState<"console" | "game" | "files">("console");
  const [elapsed, setElapsed] = useState(0);
  const [look, setLook] = useState(true);
  const [clarity, setClarity] = useState(0.3);
  const [vibrance, setVibrance] = useState(0.16);
  const [aces, setAces] = useState(0.16);
  const [loadingCell, setLoadingCell] = useState(false);

  const workerRef = useRef<Worker | null>(null);
  const gameBytes = useRef<ArrayBuffer | null>(null);
  const consoleRef = useRef<HTMLDivElement | null>(null);
  const frameRef = useRef<HTMLIFrameElement | null>(null);
  const t0 = useRef(0);
  const pending = useRef<string[]>([]);
  const flushTimer = useRef<ReturnType<typeof setTimeout> | null>(null);

  const push = useCallback((t: Line["t"], s: string) => {
    pending.current.push(t + "\u0000" + s);
    if (flushTimer.current) return;
    flushTimer.current = setTimeout(() => {
      flushTimer.current = null;
      const batch = pending.current.splice(0).map((x) => {
        const i = x.indexOf("\u0000");
        return { t: x.slice(0, i) as Line["t"], s: x.slice(i + 1) };
      });
      setLines((l) => {
        const n = l.concat(batch);
        return n.length > 5000 ? n.slice(n.length - 5000) : n;
      });
    }, 60);
  }, []);

  const loadCell = useCallback(async (id: CellId) => {
    setLoadingCell(true);
    try {
      const r = await fetch(CELLS[id].url, { cache: "no-store" });
      if (!r.ok) throw new Error("HTTP " + r.status);
      setCode(await r.text());
      setCell(id);
    } catch (e) {
      push("err", "无法载入单元格: " + String(e));
    } finally {
      setLoadingCell(false);
    }
  }, [push]);

  useEffect(() => {
    void loadCell("v17");
  }, [loadCell]);

  useEffect(() => {
    if (consoleRef.current) consoleRef.current.scrollTop = consoleRef.current.scrollHeight;
  }, [lines, tab]);

  useEffect(() => {
    if (status !== "running" && status !== "booting") return;
    const id = setInterval(() => setElapsed((Date.now() - t0.current) / 1000), 250);
    return () => clearInterval(id);
  }, [status]);

  const killWorker = useCallback(() => {
    workerRef.current?.terminate();
    workerRef.current = null;
  }, []);

  useEffect(() => () => killWorker(), [killWorker]);

  const spawn = useCallback((): Worker => {
    killWorker();
    const w = new Worker("/sim/worker.mjs", { type: "module" });
    w.onerror = (e) => {
      push("err", "Worker 错误: " + (e.message || "无法启动 /sim/worker.mjs"));
      setStatus("error");
      setStatusText("Worker 启动失败");
    };
    w.onmessage = (ev: MessageEvent) => {
      const m = ev.data as { type: string; [k: string]: unknown };
      switch (m.type) {
        case "out":
          push("out", String(m.text));
          break;
        case "err":
          push("err", String(m.text));
          break;
        case "status":
          setStatusText(String(m.text));
          setStatus((s) => (s === "booting" && String(m.text).includes("运行") ? "running" : s));
          break;
        case "display":
          setDisplays((d) => d.concat(String(m.html)));
          break;
        case "clear":
          setDisplays([]);
          break;
        case "game": {
          const buf = m.data as ArrayBuffer;
          gameBytes.current = buf;
          setGameName(String(m.name));
          setGameUrl((old) => {
            if (old) URL.revokeObjectURL(old);
            return URL.createObjectURL(new Blob([buf], { type: "text/html" }));
          });
          setTab("game");
          break;
        }
        case "files":
          setFiles(m.list as FileEntry[]);
          break;
        case "done": {
          const ok = Boolean(m.ok);
          setElapsed(Number(m.ms) / 1000);
          setStatus(ok ? "done" : "error");
          setStatusText(ok ? `完成 · ${(Number(m.ms) / 1000).toFixed(1)} s` : "运行出错");
          if (!ok) {
            push("err", String(m.error || "unknown error"));
            setTab("console");
          }
          break;
        }
        case "filedata": {
          const a = document.createElement("a");
          a.href = URL.createObjectURL(new Blob([m.data as ArrayBuffer]));
          a.download = String(m.path).split("/").pop() || "file";
          a.click();
          break;
        }
      }
    };
    workerRef.current = w;
    return w;
  }, [killWorker, push]);

  const run = useCallback(() => {
    if (!code.trim()) return;
    setLines([]);
    setDisplays([]);
    setFiles([]);
    setTab("console");
    setGameUrl((old) => {
      if (old) URL.revokeObjectURL(old);
      return null;
    });
    gameBytes.current = null;
    setStatus("booting");
    setStatusText("正在启动 Python (Pyodide / WebAssembly) …首次需下载约 10 MB");
    t0.current = Date.now();
    setElapsed(0);
    const w = workerRef.current ?? spawn();
    const strength = { clarity, vibrance, aces };
    const env = { MK17_CONFIG: JSON.stringify({ LOOK: look, STRENGTH: strength, VALIDATE: false }), MK16_CONFIG: JSON.stringify({ PROFILE: "light" }) };
    w.postMessage({ type: "run", code, env });
  }, [code, spawn, look, clarity, vibrance, aces]);

  const stop = useCallback(() => {
    killWorker();
    setStatus("idle");
    setStatusText("已停止 · 下次运行会重新启动 Python");
    push("sys", "■ 已停止");
  }, [killWorker, push]);

  const busy = status === "booting" || status === "running";

  const copy = useCallback(async () => {
    try {
      await navigator.clipboard.writeText(code);
      push("sys", "已复制到剪贴板（" + code.length + " 字符）");
    } catch {
      push("err", "浏览器拒绝了剪贴板访问，请在编辑框内 Ctrl+A / Ctrl+C");
    }
  }, [code, push]);

  const downloadGame = useCallback(() => {
    if (!gameBytes.current) return;
    const a = document.createElement("a");
    a.href = URL.createObjectURL(new Blob([gameBytes.current], { type: "text/html" }));
    a.download = gameName;
    a.click();
  }, [gameName]);

  const fullscreen = useCallback(() => {
    void frameRef.current?.requestFullscreen?.();
  }, []);

  const dot = useMemo(
    () => ({ idle: "bg-zinc-500", booting: "bg-amber-400 animate-pulse", running: "bg-emerald-400 animate-pulse", done: "bg-emerald-500", error: "bg-red-500" })[status],
    [status],
  );

  return (
    <div className="grid gap-4 lg:grid-cols-2">
      {/* ------------------------------------------------ editor */}
      <section className="flex min-h-[640px] flex-col rounded-xl border border-zinc-800 bg-zinc-900/70">
        <div className="flex flex-wrap items-center gap-2 border-b border-zinc-800 p-3">
          <span className="text-sm font-semibold text-zinc-200">Kaggle 代码</span>
          <select
            className="rounded-md border border-zinc-700 bg-zinc-950 px-2 py-1 text-sm text-zinc-200"
            value={cell}
            disabled={loadingCell || busy}
            onChange={(e) => {
              const v = e.target.value as CellId;
              if (v in CELLS) void loadCell(v);
            }}
          >
            {(Object.keys(CELLS) as CellId[]).map((k) => (
              <option key={k} value={k}>
                {CELLS[k].label}
              </option>
            ))}
            {cell === "custom" && <option value="custom">自定义代码</option>}
          </select>
          <button onClick={copy} className="rounded-md border border-zinc-700 px-2 py-1 text-sm text-zinc-300 hover:bg-zinc-800">
            复制
          </button>
          <button
            onClick={() => {
              setCode("");
              setCell("custom");
            }}
            className="rounded-md border border-zinc-700 px-2 py-1 text-sm text-zinc-300 hover:bg-zinc-800"
          >
            清空并粘贴
          </button>
          <span className="ml-auto text-xs text-zinc-500">{code.length.toLocaleString()} 字符</span>
        </div>
        <textarea
          value={code}
          onChange={(e) => {
            setCode(e.target.value);
            setCell("custom");
          }}
          spellCheck={false}
          placeholder="在这里粘贴完整的 Kaggle 代码（支持 # %% 分段、!pip install、IPython.display）…"
          className="min-h-[360px] flex-1 resize-none bg-zinc-950 p-3 font-mono text-xs leading-5 text-zinc-300 outline-none"
        />
        <div className="space-y-3 border-t border-zinc-800 p-3">
          <div className="flex flex-wrap items-center gap-x-5 gap-y-2 text-xs text-zinc-300">
            <label className="flex items-center gap-2">
              <input type="checkbox" checked={look} onChange={(e) => setLook(e.target.checked)} className="accent-emerald-500" />
              Lumen 画面 (仅 v17)
            </label>
            {(
              [
                ["局部对比", clarity, setClarity, 0.6],
                ["自然饱和", vibrance, setVibrance, 0.5],
                ["电影肩部", aces, setAces, 0.4],
              ] as const
            ).map(([name, val, set, max]) => (
              <label key={name} className="flex items-center gap-2">
                {name}
                <input type="range" min={0} max={max} step={0.01} value={val} onChange={(e) => set(Number(e.target.value))} className="w-20 accent-emerald-500" />
                <span className="w-8 tabular-nums text-zinc-500">{val.toFixed(2)}</span>
              </label>
            ))}
          </div>
          <div className="flex items-center gap-2">
            {!busy ? (
              <button onClick={run} disabled={!code.trim()} className="rounded-lg bg-emerald-500 px-5 py-2 text-sm font-bold text-zinc-950 hover:bg-emerald-400 disabled:opacity-40">
                ▶ 运行
              </button>
            ) : (
              <button onClick={stop} className="rounded-lg bg-red-500 px-5 py-2 text-sm font-bold text-white hover:bg-red-400">
                ■ 停止
              </button>
            )}
            <div className="flex min-w-0 items-center gap-2 text-sm text-zinc-300">
              <span className={`h-2.5 w-2.5 shrink-0 rounded-full ${dot}`} />
              <span className="truncate">{statusText}</span>
              {busy && <span className="tabular-nums text-zinc-500">{elapsed.toFixed(0)}s</span>}
            </div>
          </div>
        </div>
      </section>

      {/* ------------------------------------------------ output */}
      <section className="flex min-h-[640px] flex-col rounded-xl border border-zinc-800 bg-zinc-900/70">
        <div className="flex items-center gap-1 border-b border-zinc-800 p-2">
          {(
            [
              ["console", "控制台"],
              ["game", gameUrl ? "🎮 游戏" : "游戏"],
              ["files", `文件 (${files.length})`],
            ] as const
          ).map(([id, name]) => (
            <button
              key={id}
              onClick={() => setTab(id)}
              className={`rounded-md px-3 py-1.5 text-sm ${tab === id ? "bg-zinc-700 text-white" : "text-zinc-400 hover:bg-zinc-800"}`}
            >
              {name}
            </button>
          ))}
          {tab === "game" && gameUrl && (
            <div className="ml-auto flex gap-2">
              <button onClick={fullscreen} className="rounded-md border border-zinc-700 px-2 py-1 text-xs text-zinc-300 hover:bg-zinc-800">
                全屏
              </button>
              <button onClick={downloadGame} className="rounded-md border border-zinc-700 px-2 py-1 text-xs text-zinc-300 hover:bg-zinc-800">
                下载 HTML
              </button>
            </div>
          )}
        </div>

        {tab === "console" && (
          <div ref={consoleRef} className="flex-1 overflow-auto bg-black/60 p-3 font-mono text-xs leading-5">
            {lines.length === 0 && <div className="text-zinc-600">输出会显示在这里。运行完成后游戏页面会自动打开。</div>}
            {lines.map((l, i) => (
              <div key={i} className={`whitespace-pre-wrap break-all ${l.t === "err" ? "text-rose-400" : l.t === "sys" ? "text-sky-400" : /\bOK\b|sha256 ok|applied/.test(l.s) ? "text-emerald-300" : "text-zinc-300"}`}>
                {l.s}
              </div>
            ))}
            {displays.map((h, i) => (
              <iframe key={i} sandbox="allow-scripts" srcDoc={h} className="mt-2 h-40 w-full rounded border border-zinc-800 bg-white" title={"display-" + i} />
            ))}
          </div>
        )}

        {tab === "game" && (
          <div className="relative flex-1 bg-black">
            {gameUrl ? (
              <iframe ref={frameRef} src={gameUrl} title="MineKaggle" allow="fullscreen; pointer-lock; autoplay; clipboard-write; gamepad" className="absolute inset-0 h-full w-full border-0" />
            ) : (
              <div className="flex h-full items-center justify-center p-8 text-center text-sm text-zinc-500">运行代码后，生成的 minekaggle_*.html 会在这里直接打开。</div>
            )}
          </div>
        )}

        {tab === "files" && (
          <div className="flex-1 overflow-auto p-3 text-sm">
            {files.length === 0 && <div className="text-zinc-600">/kaggle/working 里还没有文件。</div>}
            <ul className="divide-y divide-zinc-800">
              {files.map(([p, n]) => (
                <li key={p} className="flex items-center gap-3 py-2">
                  <span className="min-w-0 flex-1 truncate font-mono text-xs text-zinc-300">{p}</span>
                  <span className="text-xs text-zinc-500">{fmtKB(n)}</span>
                  <button onClick={() => workerRef.current?.postMessage({ type: "file", path: p })} className="rounded border border-zinc-700 px-2 py-0.5 text-xs text-zinc-300 hover:bg-zinc-800">
                    下载
                  </button>
                </li>
              ))}
            </ul>
          </div>
        )}
      </section>
    </div>
  );
}
