import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { CELLS, MIRROR_COUNT, spawnWorker, type CellId } from "../sim/runtime";
import { Help } from "./Help";

type FileEntry = [string, number];
type Line = { t: "out" | "err" | "sys"; text: string };
type Tab = "game" | "out" | "files" | "help";
type Live = {
  fps: number;
  drops: number;
  cobble: number;
  scale: number | null;
  q: number | null;
  mk: { on: boolean; merged: number; picked: number; thrown: number; cull: number; magnet: number; grab: number; qMax: number } | null;
} | null;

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

const fmtBytes = (n: number) => (n > 1048576 ? (n / 1048576).toFixed(1) + " MB" : Math.max(1, Math.round(n / 1024)) + " KB");

/** a truncated paste is the #1 reason a big cell does not run: catch it before Python does */
function lint(code: string): string[] {
  const w: string[] = [];
  if (!code.trim()) return w;
  if (/MineKaggle\s+v1[3-6]/.test(code)) {
    const tail = code.trimEnd().split("\n").slice(-6).join("\n");
    if (!/(run_v1[3-6]\(\)|NS1[3-6]\s*=\s*run_v1[3-6]\(\))\s*$/m.test(tail)) {
      w.push("没有看到单元末尾的 NS16 = run_v16() 调用：代码很可能没有复制完整（被截断），请确认复制到了最后一行。");
    }
    return w;
  }
  if ((code.match(/"""/g) || []).length % 2) w.push('三引号 """ 个数是奇数：代码很可能没有复制完整（被截断）。');
  if ((code.match(/'''/g) || []).length % 2) w.push("三引号 ''' 个数是奇数：代码很可能没有复制完整（被截断）。");
  return w;
}

function Slider(props: { label: string; value: number; min: number; max: number; step: number; unit?: string; onChange: (v: number) => void }) {
  return (
    <label className="flex items-center gap-2 text-xs text-slate-400">
      <span className="w-28 shrink-0">{props.label}</span>
      <input
        type="range"
        min={props.min}
        max={props.max}
        step={props.step}
        value={props.value}
        onChange={(e) => props.onChange(Number(e.target.value))}
        className="h-1 flex-1 accent-emerald-400"
      />
      <span className="w-16 text-right font-mono text-slate-200">
        {props.value}
        {props.unit || ""}
      </span>
    </label>
  );
}

export default function Simulator() {
  const [code, setCode] = useState(CELLS.v16);
  const [cellId, setCellId] = useState<string>("v16");
  const [lines, setLines] = useState<Line[]>([]);
  const [status, setStatus] = useState("正在启动 Worker…");
  const [running, setRunning] = useState(false);
  const [ready, setReady] = useState(false);
  const [files, setFiles] = useState<FileEntry[]>([]);
  const [gameUrl, setGameUrl] = useState<string | null>(null);
  const [gameName, setGameName] = useState("");
  const [htmls, setHtmls] = useState<string[]>([]);
  const [elapsed, setElapsed] = useState(0);
  const [gl, setGl] = useState("检测中…");
  const [cores, setCores] = useState("?");
  const [heap, setHeap] = useState("");
  const [tab, setTab] = useState<Tab>("out");
  const [live, setLive] = useState<Live>(null);
  // run options (forwarded to the cell as MK16_CONFIG)
  const [profile, setProfile] = useState<"light" | "balanced" | "max">("max");
  const [pickup, setPickup] = useState(true);
  const [quality, setQuality] = useState(true);
  const [magnet, setMagnet] = useState(7.5);
  const [grab, setGrab] = useState(1.75);
  const [qMax, setQMax] = useState(40);

  const workerRef = useRef<Worker | null>(null);
  const logRef = useRef<HTMLDivElement | null>(null);
  const t0 = useRef(0);
  const urlRef = useRef<string | null>(null);
  const frameWrap = useRef<HTMLDivElement | null>(null);
  const frameRef = useRef<HTMLIFrameElement | null>(null);

  const push = useCallback((l: Line) => setLines((p) => (p.length > 5000 ? [...p.slice(-4000), l] : [...p, l])), []);

  const startWorker = useCallback(async () => {
    workerRef.current?.terminate();
    setReady(false);
    setStatus("正在启动 Worker…");
    let w: Worker;
    try {
      w = await spawnWorker();
    } catch (e) {
      push({ t: "err", text: "Worker 启动失败: " + String(e) });
      setStatus("Worker 错误");
      return;
    }
    workerRef.current = w;
    w.onerror = (e) => {
      push({ t: "err", text: "Worker 错误: " + (e.message || "未知错误") + (e.lineno ? ` (行 ${e.lineno}:${e.colno})` : "") });
      setRunning(false);
      setStatus("Worker 错误");
    };
    w.onmessage = (ev) => {
      const m = ev.data;
      switch (m.type) {
        case "ready":
          setReady(true);
          setStatus("就绪（首次运行时才会下载 Python，约 5–15 秒）");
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
    void startWorker();
    setCores(String(navigator.hardwareConcurrency || "?"));
    try {
      const c = document.createElement("canvas");
      const g = (c.getContext("webgl2") || c.getContext("webgl")) as WebGLRenderingContext | null;
      if (!g) setGl("❌ 此浏览器没有 WebGL：游戏无法渲染");
      else {
        const ext = g.getExtension("WEBGL_debug_renderer_info");
        const r = ext ? String(g.getParameter(ext.UNMASKED_RENDERER_WEBGL)) : "WebGL";
        setGl("✅ " + r.slice(0, 56));
      }
    } catch {
      setGl("未知");
    }
    push({ t: "sys", text: `已载入 v16 Vanguard 单元（${CELLS.v16.split("\n").length} 行，${fmtBytes(CELLS.v16.length)}，内含完整 v15）。镜像 ${MIRROR_COUNT} 个仓库文件已就绪。点「▶ 运行」即可。` });
    return () => {
      workerRef.current?.terminate();
      if (urlRef.current) URL.revokeObjectURL(urlRef.current);
    };
  }, [startWorker, push]);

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

  // live numbers from the running game (the blob page is same-origin, so its globals can be read)
  const evalInGame = useCallback((src: string): unknown => {
    try {
      const w = frameRef.current?.contentWindow as (Window & { eval: (s: string) => unknown }) | null | undefined;
      return w ? w.eval(src) : undefined;
    } catch {
      return undefined;
    }
  }, []);

  useEffect(() => {
    if (tab !== "game" || !gameUrl) return;
    const id = setInterval(() => {
      const r = evalInGame(
        "(typeof G!=='undefined'&&G.inv&&G.renderer)?JSON.stringify({fps:G.fps,drops:G.drops.length,cobble:G.inv.count(4),scale:G.renderer.scale,q:G.renderer.q,mk:(typeof MK16!=='undefined')?{on:MK16.on,merged:MK16.S.merged,picked:MK16.S.picked,thrown:MK16.S.thrown,cull:MK16.S.cullDraw,magnet:MK16.C.magnet,grab:MK16.C.grab,qMax:MK16.C.qMax}:null}):''",
      );
      if (typeof r === "string" && r) {
        try {
          setLive(JSON.parse(r));
        } catch {
          /* ignore */
        }
      } else setLive(null);
    }, 700);
    return () => clearInterval(id);
  }, [tab, gameUrl, evalInGame]);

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
    const cfg = { PROFILE: profile, PICKUP: pickup, QUALITY: quality, GAME: { magnet, grab, qMax } };
    workerRef.current.postMessage({ type: "run", code, env: { MK16_CONFIG: JSON.stringify(cfg) } });
  }, [code, running, profile, pickup, quality, magnet, grab, qMax]);

  const stop = useCallback(() => {
    push({ t: "sys", text: "── 已停止（Worker 已重启）──" });
    setRunning(false);
    void startWorker();
  }, [push, startWorker]);

  const loadCell = useCallback(
    (id: CellId, label: string) => {
      setCode(CELLS[id]);
      setCellId(id);
      push({ t: "sys", text: `已载入 ${label}（${CELLS[id].split("\n").length} 行，${fmtBytes(CELLS[id].length)}）` });
    },
    [push],
  );

  const copyCell = useCallback(async () => {
    try {
      await navigator.clipboard.writeText(CELLS.v16);
      push({ t: "sys", text: "v16 单元已复制到剪贴板：去 Kaggle 新建 Notebook，打开 Internet，粘贴到一个代码单元，Run。" });
    } catch {
      setCode(CELLS.v16);
      setCellId("v16");
      push({ t: "sys", text: "浏览器不允许自动复制：已放进左侧编辑框，请在编辑框里 Ctrl+A、Ctrl+C。" });
    }
  }, [push]);

  const downloadCell = useCallback(() => {
    const a = document.createElement("a");
    a.href = URL.createObjectURL(new Blob([code], { type: "text/x-python" }));
    a.download = cellId === "custom" ? "kaggle_cell.py" : `minekaggle_${cellId}_cell.py`;
    a.click();
  }, [code, cellId]);

  const onUpload = useCallback(async (fl: FileList | null) => {
    if (!fl || !workerRef.current) return;
    for (const f of Array.from(fl)) {
      const data = await f.arrayBuffer();
      workerRef.current.postMessage({ type: "upload", dataset: "uploads", name: f.name, data }, [data]);
    }
  }, []);

  const tune = (key: "magnet" | "grab" | "qMax", v: number) => {
    evalInGame(`MK16.C.${key}=${v}`);
    if (key === "magnet") setMagnet(v);
    else if (key === "grab") setGrab(v);
    else setQMax(v);
  };
  const giveItems = () => evalInGame("G.inv.add(4,64);HUD.refreshHotbar();G.invChanged&&G.invChanged();0");
  const scatter = () =>
    evalInGame(
      "(function(){var p=G.player;for(var i=0;i<60;i++){var a=Math.random()*6.283,d=2+Math.random()*9;G.dropItem(p.x+Math.cos(a)*d,p.y+0.5,p.z+Math.sin(a)*d,4,1);}return 0})()",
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
        <div className="mx-auto flex max-w-[1750px] flex-wrap items-center gap-4">
          <div>
            <h1 className="text-xl font-semibold tracking-tight">
              <span className="text-emerald-300">MineKaggle</span> 浏览器 Kaggle 模拟器
              <span className="ml-2 rounded bg-emerald-400/15 px-2 py-0.5 text-xs font-medium text-emerald-300">v16 Vanguard</span>
            </h1>
            <p className="text-sm text-slate-400">把完整的 Kaggle 单元代码粘贴到左边，点「运行」——Python 在你的浏览器里执行（Pyodide / WebAssembly），游戏显示在右边。</p>
          </div>
          <div className="ml-auto flex flex-wrap items-center gap-3 text-xs text-slate-400">
            <span>线程: {cores}</span>
            {heap && <span>JS 堆: {heap}</span>}
            <span>WebGL: {gl}</span>
            <span className={ready ? "text-emerald-300" : "text-amber-300"}>
              ● {status}
              {running ? ` · ${elapsed.toFixed(0)} s` : ""}
            </span>
          </div>
        </div>
      </header>

      <main className="mx-auto grid max-w-[1750px] gap-4 p-4 lg:grid-cols-[minmax(380px,5fr)_7fr]">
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
            <button onClick={() => loadCell("v16", "v16 Vanguard 单元")} className="rounded-md border border-emerald-400/40 px-3 py-2 text-sm text-emerald-200 hover:bg-emerald-400/10">
              载入 v16 单元
            </button>
            <button onClick={() => loadCell("v15", "v15 Meridian 单元")} className={btn}>
              v15
            </button>
            <button onClick={() => loadCell("v14", "v14 Helios 单元")} className={btn}>
              v14
            </button>
            <button onClick={() => loadCell("v13", "v13.1 单元")} className={btn}>
              v13.1
            </button>
            <button
              onClick={() => {
                setCode(SAMPLE_HELLO);
                setCellId("custom");
              }}
              className={btn}
            >
              Hello / numpy 测试
            </button>
            <button onClick={copyCell} className={btn}>
              复制 v16 单元
            </button>
            <button onClick={downloadCell} className={btn}>
              下载 .py
            </button>
            <button
              onClick={() => {
                setCode("");
                setCellId("custom");
              }}
              className="rounded-md px-2 py-2 text-sm text-slate-500 hover:text-slate-300"
            >
              清空
            </button>
          </div>

          <details open className="rounded-lg border border-white/10 bg-[#0e141c] p-3">
            <summary className="cursor-pointer text-sm font-medium text-slate-200">运行选项（通过 MK16_CONFIG 传给 v16 单元，无需改代码）</summary>
            <div className="mt-3 grid gap-2">
              <div className="flex flex-wrap items-center gap-3 text-xs text-slate-400">
                <label className="flex items-center gap-2">
                  档位 PROFILE
                  <select value={profile} onChange={(e) => setProfile(e.target.value as typeof profile)} className="rounded border border-white/15 bg-[#0b1018] px-2 py-1 text-slate-200">
                    <option value="light">light（无后台负载）</option>
                    <option value="balanced">balanced（85% CPU / 30% 内存）</option>
                    <option value="max">max（97% CPU / 60% 内存）</option>
                  </select>
                </label>
                <label className="flex cursor-pointer items-center gap-2">
                  <input type="checkbox" checked={pickup} onChange={(e) => setPickup(e.target.checked)} className="accent-emerald-400" />
                  长按 Q / 大范围拾取
                </label>
                <label className="flex cursor-pointer items-center gap-2">
                  <input type="checkbox" checked={quality} onChange={(e) => setQuality(e.target.checked)} className="accent-emerald-400" />
                  画质余量（高档）
                </label>
              </div>
              <Slider label="磁吸半径 magnet" value={magnet} min={1.6} max={16} step={0.5} unit=" 格" onChange={setMagnet} />
              <Slider label="拾取半径 grab" value={grab} min={0.95} max={4} step={0.05} unit=" 格" onChange={setGrab} />
              <Slider label="长按丢弃上限" value={qMax} min={8} max={120} step={2} unit=" /s" onChange={setQMax} />
              <p className="text-[11px] leading-relaxed text-slate-500">
                浏览器标签页里没有子进程 / 多线程，所以 CPU·内存负载引擎（pulse16）只在真正的 Kaggle 上启动；模拟器里照常验证全部补丁、加载链路和游戏功能。游戏运行后可在「游戏」页实时调参。
              </p>
            </div>
          </details>

          <div className="flex flex-wrap items-center gap-4 text-xs text-slate-400">
            <label className="cursor-pointer rounded border border-white/10 px-2 py-1 hover:bg-white/5">
              上传数据集文件 → /kaggle/input/uploads
              <input type="file" multiple className="hidden" onChange={(e) => void onUpload(e.target.files)} />
            </label>
            <span className="ml-auto">
              {nLines} 行 · {fmtBytes(code.length)}
            </span>
          </div>
          {warnings.map((w) => (
            <div key={w} className="rounded border border-amber-400/40 bg-amber-400/10 px-3 py-2 text-xs text-amber-200">
              ⚠ {w}
            </div>
          ))}
          <textarea
            value={code}
            onChange={(e) => {
              setCode(e.target.value);
              setCellId("custom");
            }}
            spellCheck={false}
            placeholder="在这里粘贴完整的 Kaggle 代码……"
            className="min-h-[360px] flex-1 resize-y rounded-lg border border-white/10 bg-[#0e141c] p-3 font-mono text-[12.5px] leading-[1.45] text-slate-200 outline-none focus:border-emerald-400/50"
          />
        </section>

        <section className="flex min-h-[560px] flex-col">
          <div className="flex items-end gap-1 border-b border-white/10">
            {tabBtn("game", "🎮 游戏")}
            {tabBtn("out", "📟 输出")}
            {tabBtn("files", `📁 文件${gameFiles.length ? ` (${gameFiles.length})` : ""}`)}
            {tabBtn("help", "ℹ 用法 / v16 说明")}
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
              <div className="flex flex-col gap-3">
                <div ref={frameWrap} className="h-[min(70vh,780px)] min-h-[440px] overflow-hidden rounded-lg border border-white/10 bg-black">
                  {gameUrl ? (
                    <iframe
                      ref={frameRef}
                      key={gameUrl}
                      src={gameUrl}
                      title="MineKaggle"
                      className="h-full w-full border-0"
                      allow="fullscreen; autoplay; clipboard-write; gamepad; accelerometer"
                      allowFullScreen
                    />
                  ) : (
                    <div className="grid h-full place-items-center p-8 text-center text-sm text-slate-500">
                      运行 v16 单元后，游戏会出现在这里。
                      <br />
                      点击画面开始（鼠标锁定），WASD 移动，Esc 退出锁定。
                    </div>
                  )}
                </div>
                {gameUrl && (
                  <div className="grid gap-3 rounded-lg border border-white/10 bg-[#0e141c] p-3 text-xs text-slate-400 xl:grid-cols-2">
                    <div className="space-y-1">
                      <div className="font-medium text-slate-200">实时指标（读取游戏页）</div>
                      {live ? (
                        <div className="grid grid-cols-2 gap-x-4 gap-y-1 font-mono text-[12px] text-slate-300">
                          <span>FPS {live.fps.toFixed(0)}</span>
                          <span>分辨率比例 {live.scale?.toFixed(2)}</span>
                          <span>掉落物实体 {live.drops}</span>
                          <span>背包圆石 {live.cobble}</span>
                          {live.mk ? (
                            <>
                              <span>已拾取 {live.mk.picked}</span>
                              <span>已丢弃 {live.mk.thrown}</span>
                              <span>已合并 {live.mk.merged}</span>
                              <span>剔除绘制 {live.mk.cull}</span>
                            </>
                          ) : (
                            <span className="col-span-2 text-amber-300">此页没有 v16 模块（运行的是 v15 或更早的单元）</span>
                          )}
                        </div>
                      ) : (
                        <div className="text-slate-500">游戏还在加载或尚未开始（点「生存模式 / 创造模式」）。</div>
                      )}
                      <div className="flex flex-wrap gap-2 pt-1">
                        <button onClick={giveItems} className="rounded border border-white/15 px-2 py-1 hover:bg-white/5">
                          给我 64 个圆石（测试长按 Q）
                        </button>
                        <button onClick={scatter} className="rounded border border-white/15 px-2 py-1 hover:bg-white/5">
                          周围撒 60 个圆石（测试磁吸）
                        </button>
                      </div>
                    </div>
                    <div className="space-y-2">
                      <div className="font-medium text-slate-200">实时调参（立即生效）</div>
                      <Slider label="磁吸半径" value={magnet} min={1.6} max={16} step={0.5} unit=" 格" onChange={(v) => tune("magnet", v)} />
                      <Slider label="拾取半径" value={grab} min={0.95} max={4} step={0.05} unit=" 格" onChange={(v) => tune("grab", v)} />
                      <Slider label="长按丢弃上限" value={qMax} min={8} max={120} step={2} unit=" /s" onChange={(v) => tune("qMax", v)} />
                    </div>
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
                <p className="mb-3 text-slate-400">笔记本在 /kaggle/working 里留下的文件。minekaggle_v15.html 是独立游戏页（含 v16 补丁），下载后用 Chrome / Edge 直接打开帧率最高。</p>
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
