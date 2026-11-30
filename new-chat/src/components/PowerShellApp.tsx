"use client";

import { useCallback, useEffect, useRef, useState } from "react";
import { SAMPLES } from "@/lib/ps/samples";
import { copyText, toEncodedCommand } from "@/lib/clipboard";

type Chunk = { id: number; text: string; kind?: string; fg?: string; bg?: string; nonewline?: boolean };

const COLORS: Record<string, string> = {
  black: "#0c0c0c", darkblue: "#3b78ff", darkgreen: "#13a10e", darkcyan: "#3a96dd", darkred: "#c50f1f", darkmagenta: "#881798", darkyellow: "#c19c00",
  gray: "#cccccc", darkgray: "#767676", blue: "#6ea8ff", green: "#16c60c", cyan: "#61d6d6", red: "#f25b5b", magenta: "#b4009e", yellow: "#f9f1a5", white: "#ffffff",
};
const kindColor = (c: Chunk): string | undefined => {
  if (c.fg) return COLORS[c.fg.toLowerCase()];
  if (c.kind === "err") return "#ff6b6b";
  if (c.kind === "warn") return "#f9f1a5";
  if (c.kind === "verbose" || c.kind === "debug") return "#61d6d6";
  return undefined;
};

const BANNER = "PowerShell 7.7.0\n浏览器内解释器 · 输入 $PSVersionTable、Get-Command 或在左侧粘贴完整脚本后按 Ctrl+Enter 运行\n";

export default function PowerShellApp() {
  const workerRef = useRef<Worker | null>(null);
  const idRef = useRef(0);
  const bufRef = useRef<Chunk[]>([]);
  const rafRef = useRef<number | null>(null);
  const termRef = useRef<HTMLDivElement>(null);
  const chunkId = useRef(0);
  const histRef = useRef<string[]>([]);
  const histPos = useRef(-1);

  const [chunks, setChunks] = useState<Chunk[]>([{ id: 0, text: BANNER, fg: "gray" }]);
  const [cwd, setCwd] = useState("C:\\Users\\user");
  const [running, setRunning] = useState(false);
  const [code, setCode] = useState(SAMPLES[0].code);
  const [stdin, setStdin] = useState("");
  const [line, setLine] = useState("");
  const [ready, setReady] = useState(false);
  const [elapsed, setElapsed] = useState<number | null>(null);
  const t0 = useRef(0);

  // —— 复制到本机 PowerShell 7 / DeepSeek 生成 ——
  const [aiPrompt, setAiPrompt] = useState("");
  const [aiBusy, setAiBusy] = useState(false);
  const [toast, setToast] = useState("");
  const flash = useCallback((m: string) => {
    setToast(m);
    setTimeout(() => setToast(""), 2000);
  }, []);
  const copyCode = async () => {
    if (!code.trim()) return flash("编辑器是空的");
    flash((await copyText(code)) ? "已复制，去你电脑的 PowerShell 7 里右键粘贴即可" : "复制失败，请手动选择文本");
  };
  const copyEncoded = async () => {
    if (!code.trim()) return flash("编辑器是空的");
    const b64 = toEncodedCommand(code);
    if (b64.length > 30000) return flash("脚本太长，不适合一行命令，请用「复制代码」");
    flash((await copyText(`pwsh -NoProfile -ExecutionPolicy Bypass -EncodedCommand ${b64}`)) ? "已复制一行命令（-EncodedCommand）" : "复制失败");
  };
  const aiGenerate = async () => {
    const prompt = aiPrompt.trim();
    if (!prompt || aiBusy) return;
    const key = localStorage.getItem("sb_ds_key") ?? "";
    if (!key) return flash("请先到「AI 控制电脑」页填写 DeepSeek API Key");
    setAiBusy(true);
    try {
      const r = await fetch("/api/control/generate", {
        method: "POST",
        headers: { "Content-Type": "application/json", "x-deepseek-key": key },
        body: JSON.stringify({ prompt, current: code, model: localStorage.getItem("sb_ds_model") || undefined, thinking: localStorage.getItem("sb_ds_thinking") === "1" }),
      });
      const j = await r.json();
      if (!r.ok) throw new Error(j.error ?? "生成失败");
      setCode(j.script);
      setAiPrompt("");
      flash(j.say ? `已生成：${String(j.say).slice(0, 60)}` : "已生成脚本，可先在右侧试运行，再复制");
    } catch (e) {
      flash(e instanceof Error ? e.message : "生成失败");
    } finally {
      setAiBusy(false);
    }
  };

  const flush = useCallback(() => {
    rafRef.current = null;
    const add = bufRef.current;
    bufRef.current = [];
    if (!add.length) return;
    setChunks((prev) => {
      const next = prev.concat(add);
      return next.length > 6000 ? next.slice(next.length - 5000) : next;
    });
  }, []);
  const push = useCallback(
    (c: Omit<Chunk, "id">) => {
      bufRef.current.push({ ...c, id: ++chunkId.current });
      if (rafRef.current === null) rafRef.current = requestAnimationFrame(flush);
    },
    [flush]
  );

  const spawn = useCallback(() => {
    workerRef.current?.terminate();
    const w = new Worker(new URL("../lib/ps/worker.ts", import.meta.url), { type: "module" });
    w.onmessage = (ev: MessageEvent) => {
      const m = ev.data;
      if (m.type === "out") push({ text: m.text, kind: m.kind, fg: m.fg, bg: m.bg, nonewline: m.nonewline });
      else if (m.type === "clear") {
        bufRef.current = [];
        setChunks([]);
      } else if (m.type === "done") {
        setCwd(m.cwd);
        setRunning(false);
        setElapsed(Math.round(performance.now() - t0.current));
      } else if (m.type === "ready") {
        setCwd(m.cwd);
        setReady(true);
      }
    };
    w.onerror = (e) => {
      push({ text: "Worker error: " + e.message, kind: "err" });
      setRunning(false);
    };
    w.postMessage({ type: "init" });
    workerRef.current = w;
  }, [push]);

  useEffect(() => {
    spawn();
    return () => workerRef.current?.terminate();
  }, [spawn]);

  useEffect(() => {
    const el = termRef.current;
    if (el) el.scrollTop = el.scrollHeight;
  }, [chunks]);

  const run = useCallback(
    (src: string, echo: string) => {
      if (!src.trim() || running) return;
      push({ text: `PS ${cwd}> ${echo}`, fg: "yellow" });
      setRunning(true);
      setElapsed(null);
      t0.current = performance.now();
      workerRef.current?.postMessage({ type: "run", id: ++idRef.current, src, stdin: stdin.split(/\r?\n/).filter((l) => l !== "") });
    },
    [cwd, push, running, stdin]
  );

  const stop = () => {
    push({ text: "^C  已强制停止（会话已重置，变量与函数需重新定义）", kind: "warn" });
    setRunning(false);
    setReady(false);
    spawn();
  };

  const runEditor = () => {
    const n = code.split("\n").length;
    run(code, `# 运行脚本（${n} 行）`);
  };
  const runLine = () => {
    const src = line;
    if (!src.trim()) return;
    histRef.current.push(src);
    histPos.current = -1;
    setLine("");
    run(src, src.includes("\n") ? src.split("\n")[0] + " …" : src);
  };

  const onLineKey = (e: React.KeyboardEvent<HTMLTextAreaElement>) => {
    if (e.key === "Enter" && !e.shiftKey) {
      e.preventDefault();
      runLine();
    } else if (e.key === "ArrowUp" && !line.includes("\n")) {
      e.preventDefault();
      const h = histRef.current;
      if (!h.length) return;
      histPos.current = histPos.current < 0 ? h.length - 1 : Math.max(0, histPos.current - 1);
      setLine(h[histPos.current]);
    } else if (e.key === "ArrowDown" && !line.includes("\n")) {
      e.preventDefault();
      const h = histRef.current;
      if (histPos.current < 0) return;
      histPos.current++;
      if (histPos.current >= h.length) {
        histPos.current = -1;
        setLine("");
      } else setLine(h[histPos.current]);
    } else if (e.key === "l" && e.ctrlKey) {
      e.preventDefault();
      setChunks([]);
    } else if (e.key === "c" && e.ctrlKey && running) {
      e.preventDefault();
      stop();
    }
  };

  return (
    <div className="mx-auto flex min-h-screen w-full max-w-[1500px] flex-col gap-4 px-4 py-5">
      <header className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <a href="/" className="text-xs text-slate-500 hover:text-cyan-300">← ScreenBeam</a>
          <h1 className="text-xl font-semibold">PowerShell 7.7.0 浏览器模拟器</h1>
          <p className="text-xs text-slate-400">TypeScript 实现的 PowerShell 解释器，运行在 Web Worker 中：粘贴脚本 → Ctrl+Enter 运行，随时可停止。</p>
        </div>
        <div className="flex items-center gap-2 text-sm">
          <select
            onChange={(e) => { const s = SAMPLES[Number(e.target.value)]; if (s) setCode(s.code); e.target.value = ""; }}
            defaultValue=""
            className="rounded-lg border border-white/10 bg-slate-900 px-3 py-2"
          >
            <option value="" disabled>载入示例脚本…</option>
            {SAMPLES.map((s, i) => <option key={s.name} value={i}>{s.name}</option>)}
          </select>
          <button onClick={runEditor} disabled={running || !ready} className="rounded-lg bg-emerald-500 px-4 py-2 font-semibold text-slate-950 disabled:opacity-40">▶ 运行 (Ctrl+Enter)</button>
          <button onClick={stop} disabled={!running} className="rounded-lg border border-red-400/50 px-4 py-2 text-red-300 disabled:opacity-30">■ 停止</button>
          <button onClick={copyCode} className="rounded-lg bg-cyan-500 px-4 py-2 font-semibold text-slate-950 hover:brightness-110" title="把编辑器里的脚本复制到剪贴板，粘贴到你电脑的 PowerShell 7 运行">📋 复制 PowerShell 7 代码</button>
          <a href="/control" className="rounded-lg border border-white/15 px-3 py-2 hover:bg-white/10" title="让 DeepSeek 直接控制你的电脑">AI 控制电脑 →</a>
        </div>
      </header>

      <div className="flex flex-wrap items-center gap-2 rounded-xl border border-cyan-400/20 bg-cyan-400/[0.04] px-3 py-2 text-sm">
        <span className="text-xs text-cyan-300">DeepSeek</span>
        <input
          value={aiPrompt}
          onChange={(e) => setAiPrompt(e.target.value)}
          onKeyDown={(e) => { if (e.key === "Enter") { e.preventDefault(); void aiGenerate(); } }}
          placeholder="用一句话描述要在电脑上做的事，AI 写成 PowerShell 7 脚本放进编辑器（会基于当前脚本修改）"
          className="min-w-[260px] flex-1 rounded-lg border border-white/10 bg-slate-900 px-3 py-1.5 outline-none focus:border-cyan-400/50"
        />
        <button onClick={aiGenerate} disabled={aiBusy || !aiPrompt.trim()} className="rounded-lg bg-cyan-500 px-3 py-1.5 font-semibold text-slate-950 disabled:opacity-40">{aiBusy ? "生成中…" : "AI 生成"}</button>
        <button onClick={copyEncoded} className="rounded-lg border border-white/15 px-3 py-1.5 text-xs hover:bg-white/10" title="适合短脚本：整段压成一行 pwsh -EncodedCommand">复制为一行命令</button>
      </div>

      <div className="grid flex-1 gap-4 lg:grid-cols-2">
        <section className="flex min-h-[420px] flex-col overflow-hidden rounded-xl border border-white/10 bg-[#0b1220]">
          <div className="flex items-center justify-between border-b border-white/10 px-3 py-2 text-xs text-slate-400">
            <span>脚本编辑器（可粘贴完整 PowerShell 代码）</span>
            <button onClick={() => setCode("")} className="hover:text-white">清空</button>
          </div>
          <textarea
            value={code}
            onChange={(e) => setCode(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter" && (e.ctrlKey || e.metaKey)) { e.preventDefault(); runEditor(); }
              if (e.key === "Tab") {
                e.preventDefault();
                const t = e.currentTarget;
                const s = t.selectionStart;
                setCode(code.slice(0, s) + "    " + code.slice(t.selectionEnd));
                requestAnimationFrame(() => { t.selectionStart = t.selectionEnd = s + 4; });
              }
            }}
            spellCheck={false}
            placeholder="在这里粘贴 PowerShell 脚本…"
            className="min-h-[360px] flex-1 resize-none bg-transparent p-3 font-mono text-[13px] leading-5 text-slate-100 outline-none"
          />
          <details className="border-t border-white/10 text-xs text-slate-400">
            <summary className="cursor-pointer px-3 py-2">标准输入（供 Read-Host 使用，每行一次回答）</summary>
            <textarea value={stdin} onChange={(e) => setStdin(e.target.value)} rows={2} className="w-full bg-black/30 p-2 font-mono text-slate-200 outline-none" placeholder="例如：Alice" />
          </details>
        </section>

        <section className="flex min-h-[420px] flex-col overflow-hidden rounded-xl border border-[#1b3a78] bg-[#012456] shadow-xl">
          <div className="flex items-center justify-between border-b border-white/10 bg-[#0b1d3f] px-3 py-2 text-xs text-slate-300">
            <span>pwsh · {cwd}</span>
            <span className="flex items-center gap-3">
              {elapsed !== null && <span>{elapsed} ms</span>}
              <span className={running ? "text-amber-300" : ready ? "text-emerald-300" : "text-slate-400"}>{running ? "运行中…" : ready ? "就绪" : "启动中…"}</span>
              <button onClick={() => setChunks([])} className="hover:text-white">清屏</button>
            </span>
          </div>
          <div ref={termRef} onClick={() => document.getElementById("ps-line")?.focus()} className="flex-1 overflow-auto p-3 font-mono text-[13px] leading-[1.35] text-[#eeedf0]" style={{ maxHeight: "68vh", minHeight: 360 }}>
            <div className="whitespace-pre-wrap break-words">
              {chunks.map((c) => (
                <span key={c.id} style={{ color: kindColor(c), backgroundColor: c.bg ? COLORS[c.bg.toLowerCase()] : undefined }}>
                  {c.text}
                  {c.nonewline ? "" : "\n"}
                </span>
              ))}
            </div>
            <div className="flex items-start gap-2">
              <span className="shrink-0 text-[#f9f1a5]">PS {cwd}&gt;</span>
              <textarea
                id="ps-line"
                value={line}
                onChange={(e) => setLine(e.target.value)}
                onKeyDown={onLineKey}
                rows={Math.min(8, line.split("\n").length)}
                disabled={running}
                spellCheck={false}
                autoComplete="off"
                className="min-w-0 flex-1 resize-none bg-transparent text-[#eeedf0] outline-none"
                placeholder={running ? "运行中…" : ""}
              />
            </div>
          </div>
        </section>
      </div>
      <p className="text-xs leading-relaxed text-slate-500">
        说明：这是在浏览器内实现的 PowerShell 7.7.0 兼容解释器（解析器 / 管道 / 函数 / 类 / 枚举 / try-catch / 正则 / JSON / CSV / 虚拟文件系统等约 150 个常用 cmdlet 与 .NET 类型），
        无法调用真实的 Windows API、COM、注册表或网络驱动；Get-Process / Get-Service 为模拟数据，C:\ 为内存虚拟盘。
      </p>
      {toast && <div className="fixed bottom-5 left-1/2 -translate-x-1/2 rounded-lg bg-slate-800 px-4 py-2 text-sm shadow-lg ring-1 ring-white/10">{toast}</div>}
    </div>
  );
}
