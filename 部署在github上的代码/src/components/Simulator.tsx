"use client";

import { useCallback, useEffect, useMemo, useRef, useState } from "react";

type FileEntry = [string, number];
type Line = { t: "out" | "err" | "sys"; text: string };
type Tab = "game" | "out" | "files" | "help";

const SAMPLE_HELLO = `# 随便贴一段 Kaggle 代码试试（# %% 分隔多个单元格；!pip install 会走 micropip）
import sys, platform, os, time
print("Python", sys.version.split()[0], platform.platform())
print("浏览器报告的 CPU 线程:", os.cpu_count())
t = time.time(); s = sum(i * i for i in range(2_000_000)); print("2M 次循环", round((time.time() - t) * 1000), "ms ->", s)

# %%
import numpy as np
a = np.random.rand(300, 300); print("numpy", np.__version__, "| 300x300 矩阵乘法 trace =", round(float((a @ a).trace()), 3))

# %%
from IPython.display import HTML, display
display(HTML("<h3 style='font-family:system-ui;color:#7CFC9A'>Hello from the browser Kaggle 👋</h3>"))
`;

function fmtBytes(n: number) {
  return n > 1048576 ? (n / 1048576).toFixed(1) + " MB" : Math.max(1, Math.round(n / 1024)) + " KB";
}

/** a truncated paste is the #1 reason a big cell does not run: catch it before Python does */
function lint(code: string): string[] {
  const w: string[] = [];
  if (!code.trim()) return w;
  if (/MineKaggle\s+v1[3-5]/.test(code)) {
    // the MineKaggle cells embed quote characters inside strings, so quote parity means nothing there: the cell must simply end with its run call
    if (!/run_v1[3-5]\(\)\s*$/m.test(code.trimEnd().split("\n").slice(-6).join("\n"))) {
      w.push("没有看到单元末尾的 NS1x = run_v1x() 调用：代码很可能没有复制完整（被截断），请确认复制到了最后一行。");
    }
    return w;
  }
  if ((code.match(/"""/g) || []).length % 2) w.push('三引号 """ 个数是奇数：代码很可能没有复制完整（被截断）。');
  if ((code.match(/'''/g) || []).length % 2) w.push("三引号 ''' 个数是奇数：代码很可能没有复制完整（被截断）。");
  return w;
}

export default function Simulator() {
  const [code, setCode] = useState("");
  const [lines, setLines] = useState<Line[]>([]);
  const [status, setStatus] = useState("正在启动 Worker…");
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
  const [heap, setHeap] = useState("");
  const [tab, setTab] = useState<Tab>("out");
  const workerRef = useRef<Worker | null>(null);
  const logRef = useRef<HTMLDivElement | null>(null);
  const t0 = useRef(0);
  const urlRef = useRef<string | null>(null);
  const frameWrap = useRef<HTMLDivElement | null>(null);
  const loadedDefault = useRef(false);

  const push = useCallback((l: Line) => setLines((p) => (p.length > 5000 ? [...p.slice(-4000), l] : [...p, l])), []);

  const startWorker = useCallback(() => {
    workerRef.current?.terminate();
    setReady(false);
    setStatus("正在启动 Python (Pyodide / WebAssembly)…");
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
          setStatus("就绪（首次运行时才会加载 Python，约 3–6 秒）");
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
          // the multi-MB <iframe srcdoc> of the game itself is shown through the blob viewer instead
          if (typeof m.html === "string" && m.html.length < 400000 && !m.html.includes("<iframe srcdoc")) setHtmls((p) => [...p, m.html]);
          break;
        case "game": {
          const blob = new Blob([m.data], { type: "text/html" });
          if (urlRef.current) URL.revokeObjectURL(urlRef.current);
          const u = URL.createObjectURL(blob);
          urlRef.current = u;
          setGameUrl(u);
          setGameName(m.name);
          setTab("game");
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

  // the editor opens with the v15 cell already in it: press Run, or paste any other Kaggle code over it
  useEffect(() => {
    if (loadedDefault.current) return;
    loadedDefault.current = true;
    fetch("/repo/v15/kaggle_cell.py", { cache: "no-store" })
      .then((r) => (r.ok ? r.text() : Promise.reject(new Error("HTTP " + r.status))))
      .then((txt) => {
        setCode(txt);
        push({ t: "sys", text: `已载入 v15 Meridian 单元（${txt.split("\n").length} 行，${fmtBytes(txt.length)}）。点「▶ 运行」即可；也可以把别的 Kaggle 代码粘贴到左边替换。` });
      })
      .catch((e) => push({ t: "err", text: "载入 v15 单元失败: " + String(e) }));
  }, [push]);

  useEffect(() => {
    logRef.current?.scrollTo({ top: logRef.current.scrollHeight });
  }, [lines, tab]);

  useEffect(() => {
    if (!running) return;
    const id = setInterval(() => {
      setElapsed((Date.now() - t0.current) / 1000);
      const pm = (performance as unknown as { memory?: { usedJSHeapSize: number } }).memory;
      if (pm) setHeap(fmtBytes(pm.usedJSHeapSize));
    }, 250);
    return () => clearInterval(id);
  }, [running]);

  const run = useCallback(() => {
    if (!workerRef.current || running || !code.trim()) return;
    setLines([]);
    setHtmls([]);
    setFiles([]);
    setRunning(true);
    setElapsed(0);
    setTab("out");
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
    const r = await fetch("/repo/v15/kaggle_cell.py", { cache: "no-store" });
    const txt = await r.text();
    try {
      await navigator.clipboard.writeText(txt);
      push({ t: "sys", text: "v15 单元已复制到剪贴板，去 Kaggle 新建 Notebook 粘贴到一个代码单元即可。" });
    } catch {
      setCode(txt);
      push({ t: "sys", text: "浏览器不允许自动复制：已放进左侧编辑框，请全选后手动复制。" });
    }
  }, [push]);

  const onUpload = useCallback(
    async (fl: FileList | null) => {
      if (!fl || !workerRef.current) return;
      for (const f of Array.from(fl)) {
        const data = await f.arrayBuffer();
        workerRef.current.postMessage({ type: "upload", dataset: "uploads", name: f.name, data }, [data]);
      }
    },
    [],
  );

  const fullscreen = () => frameWrap.current?.requestFullscreen?.().catch(() => undefined);
  const warnings = useMemo(() => lint(code), [code]);
  const nLines = useMemo(() => (code ? code.split("\n").length : 0), [code]);
  const gameFiles = files.filter(([p]) => /\.(html|bat|txt|json|py|png|csv)$/.test(p));

  const btn = "rounded-md border border-white/15 px-3 py-2 text-sm text-slate-300 transition hover:bg-white/5";
  const tabBtn = (t: Tab, label: string) => (
    <button
      key={t}
      onClick={() => setTab(t)}
      className={"rounded-t-md px-4 py-2 text-sm " + (tab === t ? "bg-[#111823] text-emerald-300" : "text-slate-400 hover:text-slate-200")}
    >
      {label}
    </button>
  );

  return (
    <div className="min-h-screen">
      <header className="border-b border-white/10 bg-gradient-to-r from-[#0f1a14] via-[#0b1220] to-[#14101f] px-5 py-4">
        <div className="mx-auto flex max-w-[1700px] flex-wrap items-center gap-4">
          <div>
            <h1 className="text-xl font-semibold tracking-tight">
              <span className="text-emerald-300">MineKaggle</span> 浏览器 Kaggle 模拟器
              <span className="ml-2 rounded bg-emerald-400/15 px-2 py-0.5 text-xs font-medium text-emerald-300">v15 Meridian</span>
            </h1>
            <p className="text-sm text-slate-400">把完整的 Kaggle 单元代码粘贴到左边，点「运行」——Python 在你的浏览器里执行（Pyodide / WebAssembly），游戏显示在右边。</p>
          </div>
          <div className="ml-auto flex flex-wrap items-center gap-3 text-xs text-slate-400">
            <span>线程: {cores}</span>
            {heap && <span>JS 堆: {heap}</span>}
            <span>WebGL: {gl}</span>
            <span className={ready ? "text-emerald-300" : "text-amber-300"}>● {status}{running ? ` · ${elapsed.toFixed(0)} s` : ""}</span>
          </div>
        </div>
      </header>

      <main className="mx-auto grid max-w-[1700px] gap-4 p-4 lg:grid-cols-[minmax(380px,5fr)_7fr]">
        <section className="flex min-h-[560px] flex-col gap-3">
          <div className="flex flex-wrap items-center gap-2">
            <button
              onClick={run}
              disabled={!ready || running || !code.trim()}
              className="rounded-md bg-emerald-500 px-4 py-2 text-sm font-semibold text-black transition hover:bg-emerald-400 disabled:cursor-not-allowed disabled:opacity-40"
            >
              ▶ 运行
            </button>
            <button onClick={stop} disabled={!running} className="rounded-md bg-rose-500/80 px-3 py-2 text-sm font-medium text-white hover:bg-rose-500 disabled:opacity-30">
              ■ 停止
            </button>
            <button onClick={() => loadCell("/repo/v15/kaggle_cell.py", "v15 Meridian 单元")} className="rounded-md border border-emerald-400/40 px-3 py-2 text-sm text-emerald-200 hover:bg-emerald-400/10">
              载入 v15 单元
            </button>
            <button onClick={() => loadCell("/repo/v14/kaggle_cell.py", "v14 Helios 单元")} className={btn}>
              v14
            </button>
            <button onClick={() => loadCell("/repo/v13/kaggle_cell.py", "v13.1 单元")} className={btn}>
              v13.1
            </button>
            <button onClick={() => setCode(SAMPLE_HELLO)} className={btn}>
              Hello / numpy 测试
            </button>
            <button onClick={copyCell} className={btn}>
              复制 v15 单元
            </button>
            <button onClick={() => setCode("")} className="rounded-md px-2 py-2 text-sm text-slate-500 hover:text-slate-300">
              清空
            </button>
          </div>
          <div className="flex flex-wrap items-center gap-4 text-xs text-slate-400">
            <label className="flex cursor-pointer items-center gap-2">
              <input type="checkbox" checked={useMirror} onChange={(e) => setUseMirror(e.target.checked)} className="accent-emerald-400" />
              优先使用本站镜像（/repo，更快更稳；关闭则直连 GitHub / jsDelivr）
            </label>
            <label className="cursor-pointer rounded border border-white/10 px-2 py-1 hover:bg-white/5">
              上传数据集文件 → /kaggle/input/uploads
              <input type="file" multiple className="hidden" onChange={(e) => onUpload(e.target.files)} />
            </label>
            <span className="ml-auto">{nLines} 行 · {fmtBytes(code.length)}</span>
          </div>
          {warnings.map((w) => (
            <div key={w} className="rounded border border-amber-400/40 bg-amber-400/10 px-3 py-2 text-xs text-amber-200">
              ⚠ {w}
            </div>
          ))}
          <textarea
            value={code}
            onChange={(e) => setCode(e.target.value)}
            spellCheck={false}
            placeholder="在这里粘贴完整的 Kaggle 代码……"
            className="min-h-[420px] flex-1 resize-y rounded-lg border border-white/10 bg-[#0e141c] p-3 font-mono text-[12.5px] leading-[1.45] text-slate-200 outline-none focus:border-emerald-400/50"
          />
        </section>

        <section className="flex min-h-[560px] flex-col">
          <div className="flex items-end gap-1 border-b border-white/10">
            {tabBtn("game", "🎮 游戏")}
            {tabBtn("out", "📟 输出")}
            {tabBtn("files", `📁 文件${gameFiles.length ? ` (${gameFiles.length})` : ""}`)}
            {tabBtn("help", "ℹ 用法")}
            {gameUrl && tab === "game" && (
              <div className="ml-auto flex gap-2 pb-1">
                <button onClick={fullscreen} className="rounded border border-white/15 px-2 py-1 text-xs hover:bg-white/5">
                  全屏
                </button>
                <a href={gameUrl} target="_blank" rel="noreferrer" className="rounded border border-white/15 px-2 py-1 text-xs hover:bg-white/5">
                  新标签页打开
                </a>
                <a href={gameUrl} download={gameName || "minekaggle.html"} className="rounded border border-white/15 px-2 py-1 text-xs hover:bg-white/5">
                  下载 HTML
                </a>
              </div>
            )}
          </div>

          <div className="flex-1 rounded-b-lg bg-[#111823] p-3">
            {tab === "game" && (
              <div ref={frameWrap} className="h-[min(78vh,820px)] min-h-[480px] overflow-hidden rounded-lg border border-white/10 bg-black">
                {gameUrl ? (
                  <iframe
                    key={gameUrl}
                    src={gameUrl}
                    title="MineKaggle"
                    className="h-full w-full border-0"
                    allow="fullscreen; autoplay; clipboard-write; gamepad; accelerometer"
                    allowFullScreen
                  />
                ) : (
                  <div className="grid h-full place-items-center p-8 text-center text-sm text-slate-500">
                    运行 v15 单元后，游戏会出现在这里。
                    <br />
                    点击画面开始（鼠标锁定），WASD 移动，Esc 退出锁定。
                  </div>
                )}
              </div>
            )}

            {tab === "out" && (
              <div className="flex flex-col gap-3">
                <div ref={logRef} className="h-[min(60vh,640px)] min-h-[360px] overflow-auto rounded-lg border border-white/10 bg-black/60 p-3 font-mono text-[12px] leading-[1.5]">
                  {lines.length === 0 && <div className="text-slate-600">（输出会显示在这里）</div>}
                  {lines.map((l, i) => (
                    <div key={i} className={"whitespace-pre-wrap break-words " + (l.t === "err" ? "text-rose-300" : l.t === "sys" ? "text-emerald-300" : "text-slate-300")}>
                      {l.text}
                    </div>
                  ))}
                </div>
                {htmls.map((h, i) => (
                  <iframe key={i} sandbox="allow-scripts" srcDoc={h} title={"display " + i} className="h-40 w-full rounded border border-white/10 bg-white" />
                ))}
              </div>
            )}

            {tab === "files" && (
              <div className="text-sm">
                <p className="mb-3 text-slate-400">笔记本在 /kaggle/working 里留下的文件。minekaggle_v15.html 是独立游戏页，下载后用 Chrome / Edge 直接打开帧率最高。</p>
                {files.length === 0 && <div className="text-slate-600">（运行之后这里会列出文件）</div>}
                <ul className="divide-y divide-white/5">
                  {files.map(([p, n]) => (
                    <li key={p} className="flex items-center gap-3 py-2">
                      <span className="font-mono text-[12px] text-slate-300">{p}</span>
                      <span className="text-xs text-slate-500">{fmtBytes(n)}</span>
                      <button onClick={() => workerRef.current?.postMessage({ type: "file", path: p })} className="ml-auto rounded border border-white/15 px-2 py-1 text-xs hover:bg-white/5">
                        下载
                      </button>
                    </li>
                  ))}
                </ul>
              </div>
            )}

            {tab === "help" && <Help />}
          </div>
        </section>
      </main>
    </div>
  );
}

function Help() {
  return (
    <div className="space-y-4 text-sm leading-relaxed text-slate-300">
      <div>
        <h3 className="mb-1 font-semibold text-emerald-300">在这里运行</h3>
        <p>左边已经载入 v15 单元：点「▶ 运行」。想试别的 Kaggle 代码就整段粘贴覆盖；<code className="text-emerald-200"># %%</code> 会拆成多个单元，<code className="text-emerald-200">!pip install</code> 走 micropip，
          <code className="text-emerald-200">import numpy / pandas / scipy / sklearn</code> 会自动下载对应的 Pyodide 包。浏览器里没有 gcc / rustc / 子进程，游戏单元会自动改用位级一致的 JS 孪生实现。</p>
      </div>
      <div>
        <h3 className="mb-1 font-semibold text-emerald-300">在 Kaggle 上运行</h3>
        <ol className="list-decimal space-y-1 pl-5">
          <li>点「复制 v15 单元」，到 Kaggle 新建 Notebook，打开右侧 Internet 开关，粘贴到一个代码单元，Run。</li>
          <li>单元会从 GitHub 取 <code>mc</code> + v12/v13 层（SHA-256 校验），v14/v15 文件内嵌在单元里，不需要再上传。</li>
          <li>Aurora HD 材质包在你的 GitHub 里从未上传过（v14 因此一直回退到 v9 材质）。v15 会在机器上自动用 Rust 重新烘焙并按发布的 SHA-256 校验；
            想省掉这十几秒，把 <a className="text-emerald-300 underline" href="/repo/v12/packs/aurora.mkp" download>aurora.mkp (1.4 MB)</a> 上传到仓库 <code>部署在github上的代码/public/repo/v12/packs/aurora.mkp</code>。</li>
        </ol>
      </div>
      <div>
        <h3 className="mb-1 font-semibold text-emerald-300">CPU / 内存开关（CONFIG14，改单元顶部的字典）</h3>
        <table className="w-full text-left text-xs">
          <tbody className="divide-y divide-white/5">
            <tr><td className="py-1 pr-3 font-mono text-emerald-200">PROFILE</td><td>light = 6 秒烘焙且不留后台进程 · balanced = 默认（480 轮 / 15 秒 + nice-10 精修守护进程） · max = 4000 轮 / 40 秒，守护进程 CPU_TARGET 1.0</td></tr>
            <tr><td className="py-1 pr-3 font-mono text-emerald-200">FORGE_PASSES / SECONDS</td><td>蒙特卡洛光照轮数与时间上限，先到者生效；全部核心 ≈99%（日志逐轮打印实测值）</td></tr>
            <tr><td className="py-1 pr-3 font-mono text-emerald-200">CPU_TARGET / KEEPALIVE_NICE</td><td>守护进程占用核心的比例 / 优先级；你自己的 Notebook 计算永远优先</td></tr>
            <tr><td className="py-1 pr-3 font-mono text-emerald-200">telemetry()</td><td>在任意单元里调用：实测 CPU %、内存占用、守护进程状态；forge_status() / stop_forge() 同理</td></tr>
          </tbody>
        </table>
        <p className="mt-2 text-xs text-slate-400">CPU 由真实计算（Forge 光照烘焙与精修）占用，不会空转烧核，也不会无意义地霸占内存；Kaggle 的硬件上限（CPU 核数、30 GB 内存、会话时长）无法被任何代码突破。</p>
      </div>
    </div>
  );
}
