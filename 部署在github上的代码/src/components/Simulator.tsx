"use client";

import { useCallback, useEffect, useMemo, useRef, useState } from "react";

type Tab = "console" | "game" | "files" | "guide";
type Line = { t: string; err?: boolean; meta?: boolean };

const CELLS: { id: string; label: string; url: string }[] = [
  { id: "v14", label: "v14 Helios (推荐)", url: "/repo/v14/kaggle_cell.py" },
  { id: "v13", label: "v13.1 Zenith (原版)", url: "/repo/v13/kaggle_cell.py" },
];

function extractGame(html: string): string {
  const m = html.match(/<iframe srcdoc="([\s\S]*?)" style=/);
  if (!m) return html;
  const ta = document.createElement("textarea");
  ta.innerHTML = m[1];
  return ta.value;
}

export default function Simulator() {
  const [code, setCode] = useState("");
  const [lines, setLines] = useState<Line[]>([]);
  const [status, setStatus] = useState("空闲");
  const [running, setRunning] = useState(false);
  const [tab, setTab] = useState<Tab>("guide");
  const [gameUrl, setGameUrl] = useState("");
  const [files, setFiles] = useState<[string, number][]>([]);
  const [secrets, setSecrets] = useState("CLOUDFLARE_TUNNEL_TOKEN=");
  const [elapsed, setElapsed] = useState(0);
  const [copied, setCopied] = useState(false);
  const worker = useRef<Worker | null>(null);
  const logRef = useRef<HTMLDivElement>(null);
  const t0 = useRef(0);

  const push = useCallback((t: string, extra?: Partial<Line>) => setLines((l) => [...l.slice(-1500), { t, ...extra }]), []);

  const load = useCallback(async (u: string) => {
    try {
      const r = await fetch(u, { cache: "no-store" });
      if (!r.ok) throw new Error("HTTP " + r.status);
      const txt = await r.text();
      setCode(txt);
      push(`已载入 ${u} (${(txt.length / 1024).toFixed(1)} KB)`, { meta: true });
    } catch (e) {
      push("载入失败: " + String(e), { err: true });
    }
  }, [push]);

  useEffect(() => {
    load(CELLS[0].url);
  }, [load]);

  useEffect(() => {
    if (!running) return;
    const id = setInterval(() => setElapsed((performance.now() - t0.current) / 1000), 250);
    return () => clearInterval(id);
  }, [running]);

  useEffect(() => {
    logRef.current?.scrollTo({ top: logRef.current.scrollHeight });
  }, [lines]);

  const ensureWorker = useCallback(() => {
    if (worker.current) return worker.current;
    const w = new Worker("/sim-worker.mjs", { type: "module" });
    w.onmessage = (ev) => {
      const m = ev.data;
      if (m.type === "out") push(m.text, { err: m.err });
      else if (m.type === "status") { setStatus(m.text); push("[simulator] " + m.text, { meta: true }); }
      else if (m.type === "display") {
        const html = extractGame(m.html);
        setGameUrl((old) => { if (old) URL.revokeObjectURL(old); return URL.createObjectURL(new Blob([html], { type: "text/html" })); });
        setTab("game");
        push(`[simulator] 游戏页面已生成 (${(html.length / 1048576).toFixed(2)} MB) → 「游戏」标签`, { meta: true });
      } else if (m.type === "files") setFiles(m.list);
      else if (m.type === "done") {
        setRunning(false);
        setStatus(m.ok ? `完成 · ${(m.ms / 1000).toFixed(1)} 秒` : "出错");
        if (!m.ok) { push(m.error, { err: true }); setTab("console"); }
        else push(`[simulator] 运行完成, 用时 ${(m.ms / 1000).toFixed(1)} 秒`, { meta: true });
      } else if (m.type === "filedata") {
        const a = document.createElement("a");
        a.href = URL.createObjectURL(new Blob([m.data]));
        a.download = String(m.path).split("/").pop() || "file";
        a.click();
      }
    };
    w.onerror = (e) => { push("worker error: " + (e.message || "failed to start (module worker unsupported?)"), { err: true }); setRunning(false); };
    worker.current = w;
    return w;
  }, [push]);

  const run = () => {
    if (running || !code.trim()) return;
    const env: Record<string, string> = {};
    secrets.split("\n").forEach((l) => { const i = l.indexOf("="); if (i > 0 && l.slice(i + 1).trim()) env[l.slice(0, i).trim()] = l.slice(i + 1).trim(); });
    setLines([]); setFiles([]); setRunning(true); setElapsed(0); t0.current = performance.now(); setTab("console");
    setStatus("启动 …");
    ensureWorker().postMessage({ type: "run", code, env, mirror: location.origin + "/repo/" });
  };

  const reset = () => {
    worker.current?.terminate(); worker.current = null;
    setRunning(false); setStatus("已重置 (Pyodide 将重新加载)"); push("[simulator] worker 已终止", { meta: true });
  };

  const copy = async () => {
    try { await navigator.clipboard.writeText(code); } catch { const t = document.createElement("textarea"); t.value = code; document.body.appendChild(t); t.select(); document.execCommand("copy"); t.remove(); }
    setCopied(true); setTimeout(() => setCopied(false), 1500);
  };

  const tabs: [Tab, string][] = useMemo(() => [["guide", "Kaggle 指南"], ["console", "控制台"], ["game", "游戏画面"], ["files", "文件"]], []);

  return (
    <div className="min-h-screen bg-[#0b0f14] text-slate-200">
      <header className="border-b border-emerald-500/20 bg-[#0e141b] px-5 py-3 flex flex-wrap items-center gap-3">
        <div className="text-xl font-black tracking-widest"><span className="text-slate-100">MINE</span><span className="text-emerald-400">KAGGLE</span> <span className="text-xs font-semibold text-emerald-300/80 tracking-normal">浏览器模拟器 · v14 Helios</span></div>
        <div className="ml-auto text-xs text-slate-400 flex items-center gap-2">
          <span className={"inline-block w-2 h-2 rounded-full " + (running ? "bg-amber-400 animate-pulse" : "bg-emerald-400")} />
          {status}{running ? ` · ${elapsed.toFixed(0)}s` : ""}
        </div>
      </header>

      <main className="grid lg:grid-cols-2 gap-4 p-4">
        <section className="flex flex-col gap-3 min-w-0">
          <div className="flex flex-wrap gap-2 items-center">
            <select className="bg-[#141b24] border border-slate-700 rounded px-2 py-1.5 text-sm" onChange={(e) => { const c = CELLS.find((x) => x.id === e.target.value); if (c) load(c.url); }} defaultValue="v14">
              {CELLS.map((c) => <option key={c.id} value={c.id}>载入: {c.label}</option>)}
            </select>
            <button onClick={copy} className="px-3 py-1.5 rounded border border-slate-600 bg-[#141b24] hover:bg-[#1b2531] text-sm">{copied ? "✓ 已复制" : "复制代码"}</button>
            <button onClick={() => setCode("")} className="px-3 py-1.5 rounded border border-slate-600 bg-[#141b24] hover:bg-[#1b2531] text-sm">清空</button>
            <div className="ml-auto flex gap-2">
              <button onClick={reset} className="px-3 py-1.5 rounded border border-rose-500/40 text-rose-300 hover:bg-rose-500/10 text-sm">停止 / 重置</button>
              <button onClick={run} disabled={running} className="px-5 py-1.5 rounded bg-emerald-500 text-black font-bold hover:bg-emerald-400 disabled:opacity-40 text-sm">▶ 运行</button>
            </div>
          </div>
          <textarea
            value={code} onChange={(e) => setCode(e.target.value)} spellCheck={false}
            placeholder="在这里粘贴完整的 Kaggle 代码单元格 (Python)…  支持 /kaggle/working、IPython.display、kaggle_secrets"
            className="w-full h-[58vh] font-mono text-[12px] leading-[1.45] bg-[#0e141b] border border-slate-700 rounded p-3 outline-none focus:border-emerald-500/60 resize-y whitespace-pre overflow-auto"
          />
          <details className="bg-[#0e141b] border border-slate-700 rounded p-3 text-sm">
            <summary className="cursor-pointer text-slate-300">Secrets / 环境变量 (模拟 Kaggle Add-ons → Secrets, 每行 NAME=value)</summary>
            <textarea value={secrets} onChange={(e) => setSecrets(e.target.value)} spellCheck={false} rows={3} className="mt-2 w-full font-mono text-xs bg-[#0b0f14] border border-slate-700 rounded p-2" />
            <p className="mt-1 text-xs text-slate-500">令牌只存在于这个标签页的内存里。浏览器里没有 socket / 子进程, 所以 Cloudflare 隧道和 CPU 农场只会在真正的 Kaggle 上启动; 这里验证的是整条补丁链与页面本身。</p>
          </details>
        </section>

        <section className="flex flex-col min-w-0">
          <div className="flex gap-1 border-b border-slate-700">
            {tabs.map(([k, l]) => (
              <button key={k} onClick={() => setTab(k)} className={"px-4 py-2 text-sm rounded-t " + (tab === k ? "bg-[#141b24] text-emerald-300 border border-b-0 border-slate-700" : "text-slate-400 hover:text-slate-200")}>{l}</button>
            ))}
          </div>
          <div className="bg-[#0e141b] border border-t-0 border-slate-700 rounded-b min-h-[64vh] flex flex-col">
            {tab === "console" && (
              <div ref={logRef} className="flex-1 overflow-auto p-3 font-mono text-[12px] leading-[1.5] max-h-[78vh]">
                {lines.length === 0 && <div className="text-slate-500">点击「▶ 运行」: 首次需下载 Pyodide, 然后整条流水线 (镜像 → SHA-256 → 补丁 → 原生阶段 → 页面) 在你的浏览器里执行。</div>}
                {lines.map((l, i) => <div key={i} className={"whitespace-pre-wrap break-words " + (l.err ? "text-rose-300" : l.meta ? "text-sky-300/80" : "text-slate-300")}>{l.t}</div>)}
              </div>
            )}
            {tab === "game" && (
              <div className="flex-1 flex flex-col">
                {gameUrl ? (
                  <>
                    <div className="flex gap-2 p-2 text-xs items-center border-b border-slate-700">
                      <a href={gameUrl} target="_blank" rel="noreferrer" className="px-3 py-1 rounded bg-emerald-500 text-black font-bold">在新标签页全屏打开</a>
                      <span className="text-slate-500">鼠标点击画面进入游戏 · WASD 移动 · ESC 释放鼠标 · 这里没有 gcc/rustc, 使用逐字节一致的 JS 孪生</span>
                    </div>
                    <iframe src={gameUrl} className="flex-1 w-full min-h-[62vh] bg-black" allow="fullscreen; autoplay; pointer-lock; clipboard-write; gamepad" allowFullScreen />
                  </>
                ) : <div className="p-6 text-slate-500 text-sm">运行完成后游戏会出现在这里。</div>}
              </div>
            )}
            {tab === "files" && (
              <div className="p-3 text-sm">
                {files.length === 0 ? <div className="text-slate-500">/kaggle/working 里还没有文件。</div> : (
                  <ul className="space-y-1">
                    {files.map(([p, n]) => (
                      <li key={p} className="flex items-center gap-3 font-mono text-xs">
                        <span className="text-slate-300 break-all">{p}</span><span className="text-slate-500">{(n / 1024).toFixed(1)} KB</span>
                        <button onClick={() => worker.current?.postMessage({ type: "file", path: p })} className="ml-auto px-2 py-0.5 rounded border border-slate-600 hover:bg-[#1b2531]">下载</button>
                      </li>
                    ))}
                  </ul>
                )}
              </div>
            )}
            {tab === "guide" && <Guide />}
          </div>
        </section>
      </main>
    </div>
  );
}

function Step({ n, title, children }: { n: number; title: string; children: React.ReactNode }) {
  return (
    <li className="flex gap-3">
      <span className="shrink-0 w-6 h-6 rounded-full bg-emerald-500 text-black text-xs font-black flex items-center justify-center mt-0.5">{n}</span>
      <div><div className="font-semibold text-slate-100">{title}</div><div className="text-slate-400 text-[13px] leading-relaxed">{children}</div></div>
    </li>
  );
}

function Guide() {
  return (
    <div className="p-4 overflow-auto max-h-[78vh] text-sm space-y-4">
      <div className="rounded border border-emerald-500/30 bg-emerald-500/5 p-3 text-[13px] text-slate-300 leading-relaxed">
        <b className="text-emerald-300">先说实话:</b> 游戏本身画在<b>你电脑的 GPU</b> 上, Kaggle 的 CPU 只负责预烘焙。v14 的做法不是空转烧 CPU, 而是把<b>真正有用的计算</b>搬到 Kaggle:
        宏观光照农场 (C 内核, 全核) 为你所在位置和太阳接下来的位置持续烘焙 1→2→4→…→32 级质量的光照图, 你的标签页通过 Cloudflare 隧道不断换上更好的那一张。有多少质量可烘, CPU 就有多忙; 烘完就歇, 你走动或太阳移动又会有新活。
      </div>
      <ol className="space-y-3">
        <Step n={1} title="Kaggle 笔记本设置">右侧 Settings → Internet <b>On</b>。Add-ons → Secrets → 添加 <code className="text-emerald-300">CLOUDFLARE_TUNNEL_TOKEN</code> 并勾选 Attached。Accelerator 选 None (只用 CPU)。</Step>
        <Step n={2} title="Cloudflare 一次性配置 (命名隧道)">Zero Trust → Networks → Tunnels → 你的隧道 → Public Hostname → 添加主机名, Service 选 <b>HTTP</b>, URL 填 <code className="text-emerald-300">localhost:8765</code>。没有令牌也行: 单元格会自动改用免费的 trycloudflare 快速隧道。</Step>
        <Step n={3} title="复制并运行">左侧「复制代码」(默认已载入 v14 单元格), 粘贴到 Kaggle 的一个代码单元格, Run。日志里会出现 <code className="text-emerald-300">OPEN IN A FULL TAB → https://…</code>, 用整页标签打开帧率最高; 笔记本内的窗口同样会向农场取光照图。</Step>
        <Step n={4} title="观察">打开 <code className="text-emerald-300">https://你的主机名/stats</code> 看 CPU 占用、已烘焙瓦片数和最高质量级别; 单元格每分钟也会打印一行。停止单元格即停止农场和隧道。</Step>
        <Step n={5} title="想先在这里试">点左上「▶ 运行」: 在浏览器里的 Pyodide 中执行同一个单元格 (无 gcc/rustc/socket, 自动用 JS 孪生, 光照图由你的标签页自己算)。</Step>
      </ol>
      <div className="grid sm:grid-cols-2 gap-2 text-[12px]">
        {[["C", "helios.c + terrain.c: 内核 / 农场 (gcc -O3 -ffp-contract=off)"], ["JavaScript", "helios14.js: 同一内核 (逐字节一致) + 着色器 + 自检"], ["Python", "加载器 / 农场调度 / HTTP / 隧道"], ["Rust", "aurora.rs: 材质包烘焙 (v14 先装 rustc 修复 Aurora)"], ["TypeScript", "本模拟器 (Next.js + Pyodide worker)"]].map(([a, b]) => (
          <div key={a} className="rounded border border-slate-700 p-2"><b className="text-emerald-300">{a}</b> <span className="text-slate-400">{b}</span></div>
        ))}
      </div>
    </div>
  );
}
