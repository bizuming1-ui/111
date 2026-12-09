"use client";

import { useCallback, useEffect, useMemo, useRef, useState } from "react";

type FileEntry = [string, number];
type Line = { t: "out" | "err" | "sys"; text: string };

const SAMPLE_HELLO = `# 随便贴一段 Kaggle 代码试试（# %% 分隔多个单元格）
import sys, platform, os
print("Python", sys.version.split()[0], platform.platform())
print("CPU 线程:", os.cpu_count())
from IPython.display import HTML, display
display(HTML("<h3 style='font-family:system-ui;color:#7CFC9A'>Hello from the browser Kaggle 👋</h3>"))
`;

function fmtBytes(n: number) {
  return n > 1048576 ? (n / 1048576).toFixed(1) + " MB" : Math.max(1, Math.round(n / 1024)) + " KB";
}

/** quick sanity check of a pasted cell: truncated pastes are the #1 reason a big cell does not run */
function lint(code: string): string[] {
  const w: string[] = [];
  if (!code.trim()) return w;
  const tq = (code.match(/"""/g) || []).length;
  if (tq % 2) w.push('三引号 """ 个数是奇数：代码很可能没有复制完整（被截断）。');
  const ts = (code.match(/'''/g) || []).length;
  if (ts % 2) w.push("三引号 ''' 个数是奇数：代码很可能没有复制完整（被截断）。");
  if (/MineKaggle\s+v1[34]/.test(code) && !/run_v1[34]\(\)\s*$/m.test(code.trimEnd().split("\n").slice(-4).join("\n"))) {
    w.push("没有看到单元末尾的 NS1x = run_v1x() 调用：请确认复制到了最后一行。");
  }
  return w;
}

export default function Simulator() {
  const [code, setCode] = useState("");
  const [lines, setLines] = useState<Line[]>([]);
  const [status, setStatus] = useState("尚未启动");
  const [running, setRunning] = useState(false);
  const [ready, setReady] = useState(false);
  const [files, setFiles] = useState<FileEntry[]>([]);
  const [gameUrl, setGameUrl] = useState<string | null>(null);
  const [gameName, setGameName] = useState("");
  const [htmls, setHtmls] = useState<string[]>([]);
  const [useMirror, setUseMirror] = useState(true);
  const [elapsed, setElapsed] = useState(0);
  const [gl, setGl] = useState("检测中…");
  const [cores, setCores] = useState("?");
  const workerRef = useRef<Worker | null>(null);
  const logRef = useRef<HTMLDivElement | null>(null);
  const t0 = useRef(0);
  const urlRef = useRef<string | null>(null);
  const frameWrap = useRef<HTMLDivElement | null>(null);

  const push = useCallback((l: Line) => setLines((p) => (p.length > 4000 ? [...p.slice(-3000), l] : [...p, l])), []);

  const startWorker = useCallback(() => {
    workerRef.current?.terminate();
    setReady(false);
    const w = new Worker("/mk-worker.mjs", { type: "module" });
    workerRef.current = w;
    w.onerror = (e) => {
      push({ t: "err", text: "Worker 启动失败: " + (e.message || "未知错误") });
      setRunning(false);
      setStatus("Worker 错误");
    };
    w.onmessage = (ev) => {
      const m = ev.data;
      switch (m.type) {
        case "ready":
          setReady(true);
          setStatus("就绪");
          break;
        case "status":
          setStatus(m.text);
          break;
        case "out":
          push({ t: "out", text: m.text });
          break;
        case "err":
          push({ t: "err", text: m.text });
          break;
        case "clear":
          setHtmls([]);
          break;
        case "display":
          // the 7 MB <iframe srcdoc> of the game is shown through the blob viewer instead
          if (typeof m.html === "string" && m.html.length < 400000 && !m.html.includes("<iframe srcdoc")) setHtmls((p) => [...p, m.html]);
          break;
        case "game": {
          const blob = new Blob([m.data], { type: "text/html" });
          if (urlRef.current) URL.revokeObjectURL(urlRef.current);
          const u = URL.createObjectURL(blob);
          urlRef.current = u;
          setGameUrl(u);
          setGameName(m.name);
          break;
        }
        case "files":
          setFiles(m.list);
          break;
        case "filedata": {
          const a = document.createElement("a");
          a.href = URL.createObjectURL(new Blob([m.data]));
          a.download = String(m.path).split("/").pop() || "file";
          a.click();
          break;
        }
        case "done":
          setRunning(false);
          setStatus(m.ok ? `完成 · ${(m.ms / 1000).toFixed(1)} s` : "出错");
          if (!m.ok) push({ t: "err", text: m.error || "未知错误" });
          else push({ t: "sys", text: `── 运行成功 (${(m.ms / 1000).toFixed(1)} s) ──` });
          break;
      }
    };
  }, [push]);

  useEffect(() => {
    startWorker();
    setCores(String(navigator.hardwareConcurrency || "?"));
    try {
      const c = document.createElement("canvas");
      const g = (c.getContext("webgl2") || c.getContext("webgl")) as WebGLRenderingContext | null;
      if (!g) setGl("❌ 此浏览器没有 WebGL：游戏无法渲染");
      else {
        const ext = g.getExtension("WEBGL_debug_renderer_info");
        const r = ext ? String(g.getParameter(ext.UNMASKED_RENDERER_WEBGL)) : "WebGL";
        setGl("✅ " + r.slice(0, 60));
      }
    } catch {
      setGl("未知");
    }
    return () => {
      workerRef.current?.terminate();
      if (urlRef.current) URL.revokeObjectURL(urlRef.current);
    };
  }, [startWorker]);

  useEffect(() => {
    logRef.current?.scrollTo({ top: logRef.current.scrollHeight });
  }, [lines]);

  useEffect(() => {
    if (!running) return;
    const id = setInterval(() => setElapsed((Date.now() - t0.current) / 1000), 250);
    return () => clearInterval(id);
  }, [running]);

  const run = useCallback(() => {
    if (!workerRef.current || running || !code.trim()) return;
    setLines([]);
    setHtmls([]);
    setFiles([]);
    setRunning(true);
    setElapsed(0);
    t0.current = Date.now();
    setStatus("运行中…");
    workerRef.current.postMessage({ type: "run", code, mirror: useMirror ? location.origin + "/repo" : "", env: {} });
  }, [code, running, useMirror]);

  const stop = useCallback(() => {
    push({ t: "sys", text: "── 已停止（Worker 已重启）──" });
    setRunning(false);
    startWorker();
  }, [push, startWorker]);

  const loadCell = useCallback(
    async (path: string, label: string) => {
      try {
        const r = await fetch(path, { cache: "no-store" });
        if (!r.ok) throw new Error("HTTP " + r.status);
        const txt = await r.text();
        setCode(txt);
        push({ t: "sys", text: `已载入 ${label}（${txt.split("\n").length} 行，${fmtBytes(txt.length)}）` });
      } catch (e) {
        push({ t: "err", text: "载入失败: " + String(e) });
      }
    },
    [push],
  );

  const copyCell = useCallback(async () => {
    const r = await fetch("/repo/v14/kaggle_cell.py", { cache: "no-store" });
    const txt = await r.text();
    try {
      await navigator.clipboard.writeText(txt);
      push({ t: "sys", text: "v14 单元已复制到剪贴板，去 Kaggle 粘贴即可。" });
    } catch {
      setCode(txt);
      push({ t: "sys", text: "浏览器不允许自动复制：已放进左侧编辑框，请全选后手动复制。" });
    }
  }, [push]);

  const fullscreen = () => frameWrap.current?.requestFullscreen?.().catch(() => undefined);
  const warnings = useMemo(() => lint(code), [code]);
  const gameFiles = files.filter(([p]) => /\.(html|bat|txt|json|py|png)$/.test(p));

  return (
    <div className="min-h-screen bg-[#0b0f14] text-slate-200">
      <header className="border-b border-white/10 bg-gradient-to-r from-[#0f1a14] via-[#0b1220] to-[#14101f] px-5 py-4">
        <div className="mx-auto flex max-w-[1600px] flex-wrap items-center gap-4">
          <div>
            <h1 className="text-xl font-semibold tracking-tight">
              <span className="text-emerald-300">MineKaggle</span> 浏览器 Kaggle 模拟器
              <span className="ml-2 rounded bg-emerald-400/15 px-2 py-0.5 text-xs font-medium text-emerald-300">v14 Helios</span>
            </h1>
            <p className="text-sm text-slate-400">把完整的 Kaggle 单元代码粘贴到左边，点「运行」——Python 在你的浏览器里（Pyodide / WebAssembly）执行，游戏直接显示在右边。</p>
          </div>
          <div className="ml-auto flex flex-wrap items-center gap-3 text-xs text-slate-400">
            <span>线程: {cores}</span>
            <span>WebGL: {gl}</span>
            <span className={ready ? "text-emerald-300" : "text-amber-300"}>● {status}</span>
          </div>
        </div>
      </header>

      <main className="mx-auto grid max-w-[1600px] gap-4 p-4 lg:grid-cols-[minmax(380px,5fr)_7fr]">
        <section className="flex min-h-[560px] flex-col gap-3">
          <div className="flex flex-wrap items-center gap-2">
            <button onClick={run} disabled={!ready || running || !code.trim()} className="rounded-md bg-emerald-500 px-4 py-2 text-sm font-semibold text-black transition hover:bg-emerald-400 disabled:cursor-not-allowed disabled:opacity-40">
              ▶ 运行
            </button>
            <button onClick={stop} disabled={!running} className="rounded-md bg-rose-500/80 px-3 py-2 text-sm font-medium text-white hover:bg-rose-500 disabled:opacity-30">
              ■ 停止
            </button>
            <button onClick={() => loadCell("/repo/v14/kaggle_cell.py", "v14 Helios 单元")} className="rounded-md border border-emerald-400/40 px-3 py-2 text-sm text-emerald-200 hover:bg-emerald-400/10">
              载入 v14 单元
            </button>
            <button onClick={() => loadCell("/repo/v13/kaggle_cell.py", "v13.1 原版单元")} className="rounded-md border border-white/15 px-3 py-2 text-sm text-slate-300 hover:bg-white/5">
              载入 v13.1 原版
            </button>
            <button onClick={() => setCode(SAMPLE_HELLO)} className="rounded-md border border-white/15 px-3 py-2 text-sm text-slate-300 hover:bg-white/5">
              Hello 测试
            </button>
            <button onClick={copyCell} className="rounded-md border border-white/15 px-3 py-2 text-sm text-slate-300 hover:bg-white/5">
              复制 v14 单元
            </button>
            <button onClick={() => setCode("")} className="rounded-md px-2 py-2 text-sm text-slate-500 hover:text-slate-300">
              清空
            </button>
            <label className="ml-auto flex cursor-pointer items-center gap-2 text-xs text-slate-400">
              <input type="checkbox" checked={useMirror} onChange={(e) => setUseMirror(e.target.checked)} className="accent-emerald-400" />
              优先使用本站镜像 (/repo)
            </label>
          </div>

          <textarea
            value={code}
            onChange={(e) => setCode(e.target.value)}
            spellCheck={false}
            placeholder={"在这里粘贴完整的 Kaggle 代码（Ctrl/Cmd+A 全选 → Ctrl/Cmd+C 复制 → 这里 Ctrl/Cmd+V）。\n\n或者点上面的「载入 v14 单元」。"}
            className="min-h-[300px] flex-1 resize-y rounded-lg border border-white/10 bg-[#0d131b] p-3 font-mono text-[12px] leading-5 text-slate-200 outline-none placeholder:text-slate-600 focus:border-emerald-400/50"
          />
          <div className="flex flex-wrap items-center justify-between gap-2 text-xs text-slate-500">
            <span>
              {code ? `${code.split("\n").length} 行 · ${fmtBytes(code.length)}` : "编辑框为空"}
              {running && <span className="ml-3 text-amber-300">运行 {elapsed.toFixed(1)} s</span>}
            </span>
            <span>支持 `# %%` 分单元 · `!pip` / `%magic` 行会被忽略并提示</span>
          </div>
          {warnings.map((w) => (
            <div key={w} className="rounded-md border border-amber-400/30 bg-amber-400/10 px-3 py-2 text-xs text-amber-200">
              ⚠ {w}
            </div>
          ))}

          <div ref={logRef} className="h-[300px] overflow-auto rounded-lg border border-white/10 bg-black/60 p-3 font-mono text-[11.5px] leading-[1.45]">
            {lines.length === 0 && <div className="text-slate-600">控制台输出会显示在这里……</div>}
            {lines.map((l, i) => (
              <div key={i} className={l.t === "err" ? "whitespace-pre-wrap text-rose-300" : l.t === "sys" ? "whitespace-pre-wrap text-emerald-300" : "whitespace-pre-wrap text-slate-300"}>
                {l.text}
              </div>
            ))}
          </div>
        </section>

        <section className="flex min-h-[560px] flex-col gap-3">
          <div ref={frameWrap} className="relative flex min-h-[640px] flex-1 flex-col overflow-hidden rounded-lg border border-white/10 bg-black">
            {gameUrl ? (
              <>
                <div className="flex items-center gap-2 border-b border-white/10 bg-[#10151c] px-3 py-1.5 text-xs text-slate-300">
                  <span className="font-medium text-emerald-300">{gameName}</span>
                  <span className="text-slate-500">点击游戏画面捕获鼠标 · Esc 释放 · 先点一下画面再按键</span>
                  <button onClick={fullscreen} className="ml-auto rounded bg-white/10 px-2 py-1 hover:bg-white/20">
                    全屏
                  </button>
                  <a href={gameUrl} target="_blank" rel="noreferrer" className="rounded bg-white/10 px-2 py-1 hover:bg-white/20">
                    新标签页打开
                  </a>
                </div>
                <iframe key={gameUrl} src={gameUrl} title="MineKaggle" allow="fullscreen; autoplay; pointer-lock; clipboard-write; gamepad" allowFullScreen className="h-full min-h-[600px] w-full flex-1 border-0 bg-black" />
              </>
            ) : (
              <div className="flex flex-1 flex-col items-center justify-center gap-3 p-8 text-center text-slate-500">
                <div className="text-5xl">⛏️</div>
                <div className="text-lg text-slate-300">游戏画面显示在这里</div>
                <ol className="max-w-md list-decimal space-y-1 text-left text-sm">
                  <li>点「载入 v14 单元」，或把你自己的完整 Kaggle 代码粘贴到左边</li>
                  <li>点「▶ 运行」，等控制台出现 “done”（约几秒）</li>
                  <li>游戏会自动出现；点击画面开始玩</li>
                </ol>
                <p className="max-w-md text-xs text-slate-600">浏览器里没有 gcc / rustc / node，所以 Forge（C/Rust 多核烘焙）会自动跳过，其余功能与 Kaggle 上完全一致；在 Kaggle 上它会吃满全部 CPU 核心。</p>
              </div>
            )}
          </div>

          {htmls.length > 0 && (
            <div className="space-y-2">
              {htmls.map((h, i) => (
                <iframe key={i} srcDoc={h} sandbox="allow-scripts" title={"display-" + i} className="h-24 w-full rounded-md border border-white/10 bg-[#10151c]" />
              ))}
            </div>
          )}

          {gameFiles.length > 0 && (
            <div className="rounded-lg border border-white/10 bg-[#0d131b] p-3">
              <div className="mb-2 text-xs font-medium text-slate-400">/kaggle/working（点击下载）</div>
              <div className="flex flex-wrap gap-2">
                {gameFiles.map(([p, n]) => (
                  <button key={p} onClick={() => workerRef.current?.postMessage({ type: "file", path: p })} className="rounded border border-white/10 px-2 py-1 text-xs text-slate-300 hover:bg-white/5">
                    {p.split("/").pop()} <span className="text-slate-500">{fmtBytes(n)}</span>
                  </button>
                ))}
              </div>
            </div>
          )}
        </section>
      </main>

      <footer className="mx-auto max-w-[1600px] px-4 pb-8 text-xs leading-6 text-slate-500">
        <details className="rounded-lg border border-white/10 bg-[#0d131b] p-4">
          <summary className="cursor-pointer text-sm text-slate-300">v14 Helios 改了什么 · 配置开关 · 在真正的 Kaggle 上怎么用</summary>
          <div className="mt-3 space-y-2">
            <p>
              <b className="text-slate-300">不变：</b> v11 核心 <code>mc</code> 一个字节都没改（SHA-256 校验），v12 / v13 层原样保留；世界、存档、操作、联机、配方、旧着色器全部照旧。加载链：v14 → v13 → v12 → 纯 v11，任何一层校验失败就自动退回上一层。
            </p>
            <p>
              <b className="text-slate-300">Forge（C + Rust，吃满 CPU）：</b> <code>forge.c</code> 用 pthreads 在所有核心上烘焙整个 512×512 区域的光照图——12 个太阳方位的地平线图（远山投影，超出阴影贴图也有；低/中画质原本没有阴影，现在也有）、蒙特卡洛天空遮蔽（每轮每格 8 条抖动射线，最多 160 轮）、地形凸凹。全程整数运算，<code>forge.rs</code> 必须输出逐字节相同的结果（固定样例 + 真实窗口两次校验）才会启用；页面里再做一次 FNV-1a 校验。
            </p>
            <p>
              <b className="text-slate-300">CPU：</b> 烘焙阶段每个核 ≈ 99%（日志逐行打印实测）。游戏显示后，一个 nice 10 的守护进程继续精修光照图（CPU_TARGET 默认 95%，状态每 20 秒落盘，下次运行自动续上，11 小时后自行结束）。<code>stop_forge()</code> 可随时结束。这是真实计算，不是空转；精修在约 100 轮后收益递减——想要“永远有活干”就保持 KEEPALIVE，不想要就设为 False。
            </p>
            <p>
              <b className="text-slate-300">Helios 着色器：</b> 世界片元着色器的 V14 变体（全部在 <code>#ifdef</code> 里）：地形 AO、远山投影、凹凸、天空色度半球环境光（阴影偏蓝、黄昏偏暖）、带太阳前向散射和波长相关消光的空气透视。页面先编译旧着色器再尝试 V14；驱动拒绝就保持 v13 画面。
            </p>
            <p>
              <b className="text-slate-300">开关：</b> <code>CONFIG14[&quot;V14&quot;]=False</code> 完全回到 v13.1；<code>[&quot;HELIOS&quot;]=False</code> 用旧着色器；<code>[&quot;FORGE&quot;]=False</code> 不做原生烘焙；<code>[&quot;KEEPALIVE&quot;]=False</code> 不开守护进程；<code>[&quot;FORGE_SECONDS&quot;]</code>、<code>[&quot;CPU_TARGET&quot;]</code> 调整强度。
            </p>
            <p>
              <b className="text-slate-300">Kaggle 上：</b> 新建 Notebook → 右侧 Internet 打开 → 点上面的「复制 v14 单元」→ 粘贴到一个代码单元 → Run。v14 的文件已内嵌在单元里，不需要往 GitHub 再传任何东西（<code>mc</code> 与 v12/v13 仍从你的仓库读取；也可把仓库文件夹作为 Dataset 挂到 /kaggle/input 离线运行）。
            </p>
          </div>
        </details>
      </footer>
    </div>
  );
}
