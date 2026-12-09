"use client";

import { useCallback, useEffect, useRef, useState } from "react";

type Msg = {
  type: string;
  text?: string;
  kind?: string;
  data?: string;
  msg?: string;
  id?: number;
  message?: string;
  python?: string;
  pyodide?: string;
  result?: { ok: boolean; ms: number; error?: string; notes?: string[] };
};
type Out = { id: number; kind: "html" | "png"; data: string };
type Log = { id: number; t: "out" | "err" | "info"; text: string };
type Phase = "loading" | "ready" | "running" | "error";

const SAMPLE_EDA = [
  "# Kaggle 风格的数据分析 (numpy / pandas / matplotlib 会自动从 CDN 加载)",
  "import numpy as np, pandas as pd",
  "import matplotlib.pyplot as plt",
  "",
  "rng = np.random.default_rng(0)",
  "df = pd.DataFrame({'x': rng.normal(size=400)})",
  "df['y'] = 2 * df.x + rng.normal(scale=0.5, size=400)",
  "print(df.corr().round(3))",
  "display(df.describe())",
  "plt.figure(figsize=(5, 3.4)); plt.scatter(df.x, df.y, s=6, c=df.y, cmap='viridis'); plt.title('EDA in the browser')",
  "",
].join("\n");

const PRESETS: { id: string; label: string; hint: string; url?: string; code?: string }[] = [
  { id: "v12", label: "MineKaggle v12 完整单元格", hint: "500 KB,完全离线可用", url: "/github-repo/mc" },
  { id: "lite", label: "精简单元格 (从 GitHub 拉取)", hint: "30 行,校验 SHA-256", url: "/github-repo/kaggle_lite.py" },
  { id: "v11", label: "原版 v11 (对照)", hint: "legacy/mc_v11", url: "/github-repo/legacy/mc_v11" },
  { id: "eda", label: "数据分析示例", hint: "pandas + matplotlib", code: SAMPLE_EDA },
];

function HtmlFrame({ html }: { html: string }) {
  const ref = useRef<HTMLIFrameElement>(null);
  const [h, setH] = useState(80);
  const game = html.includes("<iframe");
  const openTab = () => {
    const url = URL.createObjectURL(new Blob([html], { type: "text/html" }));
    window.open(url, "_blank");
  };
  return (
    <div className="overflow-hidden rounded-lg border border-white/10 bg-black">
      <div className="flex items-center gap-2 border-b border-white/10 bg-white/5 px-3 py-1.5 text-xs text-slate-400">
        <span>{game ? "游戏窗口 (display 输出)" : "HTML 输出"}</span>
        <button className="ml-auto rounded bg-white/10 px-2 py-0.5 hover:bg-white/20" onClick={() => ref.current?.requestFullscreen?.()}>
          全屏
        </button>
        <button className="rounded bg-white/10 px-2 py-0.5 hover:bg-white/20" onClick={openTab}>
          新标签页打开
        </button>
      </div>
      <iframe
        ref={ref}
        srcDoc={html}
        sandbox="allow-scripts allow-same-origin allow-pointer-lock allow-modals allow-downloads allow-popups allow-forms"
        allow="fullscreen; autoplay; pointer-lock; clipboard-write; gamepad"
        allowFullScreen
        style={{ width: "100%", height: game ? 900 : h, border: 0, background: game ? "#000" : "#fff", display: "block" }}
        onLoad={() => {
          if (game) return;
          try {
            const d = ref.current?.contentDocument;
            if (d) setH(Math.min(700, Math.max(40, d.documentElement.scrollHeight + 4)));
          } catch {
            /* cross-origin: keep default */
          }
        }}
      />
    </div>
  );
}

export default function Simulator() {
  const workerRef = useRef<Worker | null>(null);
  const taRef = useRef<HTMLTextAreaElement>(null);
  const logEnd = useRef<HTMLDivElement>(null);
  const seq = useRef(0);
  const runNo = useRef(0);
  const [phase, setPhase] = useState<Phase>("loading");
  const [status, setStatus] = useState("启动 Python 运行时…");
  const [info, setInfo] = useState("");
  const [logs, setLogs] = useState<Log[]>([]);
  const [outs, setOuts] = useState<Out[]>([]);
  const [size, setSize] = useState({ chars: 0 });
  const [localMirror, setLocalMirror] = useState(true);
  const [busyPreset, setBusyPreset] = useState("");

  const addLog = useCallback((t: Log["t"], text: string) => {
    setLogs((l) => {
      const next = [...l, { id: ++seq.current, t, text }];
      return next.length > 3000 ? next.slice(-3000) : next;
    });
  }, []);

  const boot = useCallback(() => {
    workerRef.current?.terminate();
    setPhase("loading");
    setStatus("启动 Python 运行时 (WebAssembly)…");
    const w = new Worker("/sim/worker.js");
    workerRef.current = w;
    w.onmessage = (e: MessageEvent<Msg>) => {
      const m = e.data;
      switch (m.type) {
        case "status":
          setStatus(m.msg ?? "");
          break;
        case "stdout":
          addLog("out", m.text ?? "");
          break;
        case "stderr":
          addLog("err", m.text ?? "");
          break;
        case "out":
          if (m.kind === "clear") setOuts([]);
          else if (m.kind === "html" || m.kind === "png") setOuts((o) => [...o, { id: ++seq.current, kind: m.kind as "html" | "png", data: m.data ?? "" }]);
          break;
        case "ready":
          setPhase("ready");
          setInfo(`CPython ${m.python} · Pyodide ${m.pyodide}`);
          setStatus("就绪 — 粘贴 Kaggle 代码,点击运行 (Ctrl/⌘ + Enter)");
          break;
        case "done": {
          const r = m.result;
          setPhase("ready");
          if (r?.ok) {
            addLog("info", `✔ 运行 #${runNo.current} 完成,用时 ${(r.ms / 1000).toFixed(2)} s`);
            setStatus("就绪");
          } else {
            addLog("info", `✘ 运行 #${runNo.current} 出错: ${r?.error ?? "unknown"}`);
            setStatus("上一次运行出错 — 会话仍然可用");
          }
          break;
        }
        case "fatal":
          setPhase("ready");
          addLog("err", (m.message ?? "fatal") + "\n");
          setStatus("运行时错误");
          break;
      }
    };
    w.onerror = (ev) => {
      setPhase("error");
      setStatus("Worker 启动失败: " + ev.message);
    };
    const origin = window.location.origin;
    const env: Record<string, string> = { MK_AUTO_INSTALL: "0", MK_EXTRA_BASE: origin + "/github-repo" };
    if (localMirror) env.MK_CONFIG = JSON.stringify({ PACK_BASES: [origin + "/github-repo/mk/packs"] });
    w.postMessage({ type: "init", pyodideBase: "/pyodide/", harnessUrl: "/sim/harness.py", env });
  }, [addLog, localMirror]);

  useEffect(() => {
    boot();
    return () => workerRef.current?.terminate();
  }, [boot]);

  useEffect(() => {
    logEnd.current?.scrollIntoView({ block: "nearest" });
  }, [logs]);

  const run = useCallback(() => {
    const w = workerRef.current;
    const code = taRef.current?.value ?? "";
    if (!w || phase !== "ready" || !code.trim()) return;
    runNo.current += 1;
    setPhase("running");
    setStatus("运行中…");
    addLog("info", `▶ 运行 #${runNo.current} (${code.length.toLocaleString()} 字符)`);
    w.postMessage({ type: "run", id: runNo.current, code });
  }, [phase, addLog]);

  const stop = () => {
    addLog("info", "■ 已强制停止 — Python 会话被重置 (内存状态丢失)");
    boot();
  };

  const loadPreset = async (p: (typeof PRESETS)[number]) => {
    setBusyPreset(p.id);
    try {
      const text = p.code ?? (await (await fetch(p.url as string)).text());
      if (taRef.current) taRef.current.value = text;
      setSize({ chars: text.length });
    } catch (e) {
      addLog("err", "加载预设失败: " + String(e) + "\n");
    }
    setBusyPreset("");
  };

  const upload = async (files: FileList | null) => {
    if (!files || !workerRef.current) return;
    for (const f of Array.from(files)) {
      const data = await f.arrayBuffer();
      workerRef.current.postMessage({ type: "putfile", name: "uploaded/" + f.name, data }, [data]);
      addLog("info", `已上传 → /kaggle/input/uploaded/${f.name}`);
    }
  };

  const busy = phase === "loading" || phase === "running";
  return (
    <div className="mx-auto max-w-6xl space-y-4 px-5 py-6">
      <div>
        <h1 className="text-2xl font-bold text-white">浏览器 Kaggle 模拟器</h1>
        <p className="mt-1 text-sm text-slate-400">
          在浏览器里的 CPython (WebAssembly) 中运行粘贴的 Kaggle 单元格:自带 <code>/kaggle/working</code>、<code>IPython.display</code>、<code>%magic</code> / <code>!pip</code> 兼容、
          顶层 <code>await</code>、matplotlib 自动出图、<code>urllib</code> 联网下载。游戏单元格的 <code>display(HTML(...))</code> 会直接显示为可玩的窗口。
        </p>
      </div>

      <div className="flex flex-wrap items-center gap-2">
        {PRESETS.map((p) => (
          <button
            key={p.id}
            onClick={() => loadPreset(p)}
            disabled={busyPreset !== ""}
            title={p.hint}
            className="rounded-md border border-white/15 bg-white/5 px-3 py-1.5 text-sm hover:bg-white/10 disabled:opacity-50"
          >
            {busyPreset === p.id ? "加载中…" : p.label}
          </button>
        ))}
        <label className="ml-auto flex cursor-pointer items-center gap-2 text-xs text-slate-400">
          <input type="checkbox" checked={localMirror} onChange={(e) => setLocalMirror(e.target.checked)} />
          资源包优先用本站镜像 (重启会话)
        </label>
      </div>

      <textarea
        ref={taRef}
        spellCheck={false}
        placeholder="在这里粘贴完整的 Kaggle 代码 (整个单元格),然后点击「运行」…"
        onChange={(e) => setSize({ chars: e.target.value.length })}
        onKeyDown={(e) => {
          if ((e.ctrlKey || e.metaKey) && e.key === "Enter") {
            e.preventDefault();
            run();
          }
        }}
        className="h-72 w-full resize-y rounded-lg border border-white/10 bg-[#070b10] p-3 font-mono text-[12.5px] leading-5 text-slate-200 outline-none focus:border-emerald-400/50"
      />

      <div className="flex flex-wrap items-center gap-2">
        <button
          onClick={run}
          disabled={busy}
          className="rounded-md bg-emerald-500 px-5 py-2 text-sm font-semibold text-black hover:bg-emerald-400 disabled:cursor-not-allowed disabled:opacity-40"
        >
          {phase === "running" ? "运行中…" : "▶ 运行"}
        </button>
        <button onClick={stop} disabled={phase === "loading"} className="rounded-md border border-red-400/40 px-4 py-2 text-sm text-red-300 hover:bg-red-400/10 disabled:opacity-40">
          ■ 停止 / 重置会话
        </button>
        <button
          onClick={() => {
            setLogs([]);
            setOuts([]);
          }}
          className="rounded-md border border-white/15 px-4 py-2 text-sm hover:bg-white/10"
        >
          清空输出
        </button>
        <label className="cursor-pointer rounded-md border border-white/15 px-4 py-2 text-sm hover:bg-white/10">
          上传数据集 → /kaggle/input
          <input type="file" multiple className="hidden" onChange={(e) => upload(e.target.files)} />
        </label>
        <span className="ml-auto text-xs text-slate-500">{size.chars.toLocaleString()} 字符</span>
      </div>

      <div className={`flex items-center gap-2 rounded-md px-3 py-2 text-sm ${phase === "error" ? "bg-red-500/15 text-red-300" : "bg-white/5 text-slate-300"}`}>
        <span className={`inline-block h-2 w-2 rounded-full ${phase === "ready" ? "bg-emerald-400" : phase === "error" ? "bg-red-400" : "animate-pulse bg-amber-400"}`} />
        <span>{status}</span>
        {info && <span className="ml-auto text-xs text-slate-500">{info}</span>}
      </div>

      <div className="rounded-lg border border-white/10 bg-[#070b10]">
        <div className="border-b border-white/10 px-3 py-1.5 text-xs text-slate-500">控制台 (stdout / stderr)</div>
        <pre className="max-h-72 overflow-auto whitespace-pre-wrap break-words p-3 font-mono text-[12px] leading-5">
          {logs.length === 0 && <span className="text-slate-600">输出会出现在这里…</span>}
          {logs.map((l) => (
            <span key={l.id} className={l.t === "err" ? "text-red-300" : l.t === "info" ? "text-emerald-300" : "text-slate-200"}>
              {l.text.endsWith("\n") || l.t === "info" ? l.text + (l.t === "info" ? "\n" : "") : l.text}
            </span>
          ))}
          <div ref={logEnd} />
        </pre>
      </div>

      <div className="space-y-3">
        {outs.map((o) =>
          o.kind === "png" ? (
            // eslint-disable-next-line @next/next/no-img-element
            <img key={o.id} alt="matplotlib figure" src={"data:image/png;base64," + o.data} className="max-w-full rounded-lg border border-white/10 bg-white" />
          ) : (
            <HtmlFrame key={o.id} html={o.data} />
          ),
        )}
      </div>
    </div>
  );
}
