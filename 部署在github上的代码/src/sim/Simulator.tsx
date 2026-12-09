import { useEffect, useMemo, useRef, useState } from 'react';
import cellV15 from '../examples/kaggle_v15_cell.py?raw';
import cellV14 from '../examples/kaggle_v14_original.py?raw';
import { useSim } from './useSim';

const HELLO = `# 任意 Kaggle 风格的 Python 代码都能在这里运行(Pyodide / WebAssembly)
# import 到的 numpy / pandas / scipy / matplotlib 等会自动下载;"!pip install xxx" 会走 micropip
import os, sys, time
import numpy as np

print("Python", sys.version.split()[0], "| 平台:", sys.platform)
print("/kaggle/working:", os.listdir("/kaggle/working"), "| /kaggle/input:", os.listdir("/kaggle/input"))

rng = np.random.default_rng(42)
A = rng.standard_normal((400, 400))
t = time.time()
B = A @ A.T
print("矩阵乘法 400x400: %.1f ms, trace = %.3f" % ((time.time() - t) * 1000, np.trace(B)))

with open("/kaggle/working/result.txt", "w") as f:
    f.write("trace=%f\\n" % np.trace(B))
print("已写入 /kaggle/working/result.txt(右侧「输出文件」可下载)")
`;

const EXAMPLES: { id: string; label: string; hint: string; code: string }[] = [
  { id: 'v15', label: 'v15 Helios II 单元格', hint: '本次升级版(推荐)', code: cellV15 },
  { id: 'v14', label: '原版 v14 单元格', hint: '你 GitHub 里的 kaggle上运行的代码', code: cellV14 },
  { id: 'hello', label: 'NumPy 小测试', hint: '检验模拟器本身', code: HELLO },
];

export function download(name: string, data: BlobPart, type = 'application/octet-stream') {
  const a = document.createElement('a');
  a.href = URL.createObjectURL(new Blob([data], { type }));
  a.download = name;
  a.click();
  setTimeout(() => URL.revokeObjectURL(a.href), 4000);
}

function lineClass(k: string, t: string) {
  if (k === 'err') return 'text-red-300';
  if (k === 'sys') return 'text-cyan-300';
  if (/\bFAIL(ED)?\b|MISMATCH|Traceback|Error\b/.test(t)) return 'text-red-300';
  if (/\bSKIP\b|skipped|ignored/.test(t)) return 'text-amber-300';
  if (/\bOK\b|== the one validated|sha256 ok|applied/.test(t)) return 'text-emerald-300';
  if (/^\[v1\d /.test(t)) return 'text-sky-300';
  return 'text-zinc-300';
}

function Telemetry({ running }: { running: boolean }) {
  const [heap, setHeap] = useState<number | null>(null);
  const [sec, setSec] = useState(0);
  useEffect(() => {
    if (!running) return;
    setSec(0);
    const t0 = Date.now();
    const id = setInterval(() => {
      setSec((Date.now() - t0) / 1000);
      const pm = (performance as unknown as { memory?: { usedJSHeapSize: number } }).memory;
      if (pm) setHeap(pm.usedJSHeapSize);
    }, 500);
    return () => clearInterval(id);
  }, [running]);
  const dm = (navigator as unknown as { deviceMemory?: number }).deviceMemory;
  const Chip = ({ k, v }: { k: string; v: string }) => (
    <span className="rounded-md border border-white/10 bg-white/5 px-2 py-0.5 text-xs text-zinc-300">
      <span className="text-zinc-500">{k} </span>
      {v}
    </span>
  );
  return (
    <div className="flex flex-wrap gap-1.5">
      <Chip k="浏览器核心" v={String(navigator.hardwareConcurrency || '?')} />
      <Chip k="设备内存" v={dm ? '≥' + dm + ' GB' : '未知'} />
      {heap !== null && <Chip k="JS 堆" v={(heap / 1048576).toFixed(0) + ' MB'} />}
      {running && <Chip k="已运行" v={sec.toFixed(1) + ' s'} />}
    </div>
  );
}

export default function Simulator() {
  const sim = useSim();
  const [code, setCode] = useState(cellV15);
  const [exId, setExId] = useState('v15');
  const [filter, setFilter] = useState('');
  const gutter = useRef<HTMLDivElement>(null);
  const area = useRef<HTMLTextAreaElement>(null);
  const logRef = useRef<HTMLDivElement>(null);
  const fileIn = useRef<HTMLInputElement>(null);
  const gameBox = useRef<HTMLDivElement>(null);

  const lines = useMemo(() => code.split('\n').length, [code]);
  const gutterText = useMemo(() => Array.from({ length: lines }, (_, i) => i + 1).join('\n'), [lines]);
  const shown = useMemo(() => (filter ? sim.logs.filter((l) => l.t.toLowerCase().includes(filter.toLowerCase())) : sim.logs), [sim.logs, filter]);

  useEffect(() => {
    const el = logRef.current;
    if (el) el.scrollTop = el.scrollHeight;
  }, [shown.length]);

  useEffect(() => {
    if (sim.game) gameBox.current?.scrollIntoView({ behavior: 'smooth', block: 'start' });
  }, [sim.game]);

  const loadExample = (id: string) => {
    const e = EXAMPLES.find((x) => x.id === id);
    if (e) {
      setCode(e.code);
      setExId(id);
    }
  };

  const small = sim.displays.filter((d) => d.length < 400000);

  return (
    <div className="space-y-4">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div className="flex items-center gap-2">
          <span className={'h-2.5 w-2.5 rounded-full ' + (sim.running ? 'animate-pulse bg-amber-400' : sim.ready ? 'bg-emerald-400' : 'bg-zinc-500')} />
          <span className="text-sm text-zinc-300">{sim.status}</span>
        </div>
        <Telemetry running={sim.running} />
      </div>

      <div className="grid gap-4 xl:grid-cols-2">
        {/* ---------------------------------------------------------------- editor */}
        <section className="flex min-h-0 flex-col overflow-hidden rounded-xl border border-white/10 bg-zinc-900/70">
          <div className="flex flex-wrap items-center gap-2 border-b border-white/10 p-2.5">
            <button
              onClick={() => sim.run(code)}
              disabled={!sim.ready || sim.running}
              className="rounded-lg bg-emerald-500 px-4 py-1.5 text-sm font-semibold text-emerald-950 shadow transition hover:bg-emerald-400 disabled:cursor-not-allowed disabled:opacity-40"
            >
              {sim.running ? '运行中…' : '▶ 运行'}
            </button>
            <button onClick={sim.reset} className="rounded-lg border border-white/15 px-3 py-1.5 text-sm text-zinc-200 hover:bg-white/10" title="强制停止并重启 Python">
              ⟲ 重启环境
            </button>
            <button
              onClick={async () => {
                try {
                  setCode(await navigator.clipboard.readText());
                  setExId('');
                } catch {
                  area.current?.focus();
                }
              }}
              className="rounded-lg border border-white/15 px-3 py-1.5 text-sm text-zinc-200 hover:bg-white/10"
            >
              📋 粘贴剪贴板
            </button>
            <button onClick={() => fileIn.current?.click()} className="rounded-lg border border-white/15 px-3 py-1.5 text-sm text-zinc-200 hover:bg-white/10" title="放进 /kaggle/input">
              ⬆ 上传数据集文件
            </button>
            <input
              ref={fileIn}
              type="file"
              multiple
              className="hidden"
              onChange={async (e) => {
                for (const f of Array.from(e.target.files || [])) await sim.upload(f);
                e.target.value = '';
              }}
            />
            <span className="ml-auto text-xs text-zinc-500">{lines} 行 · {(code.length / 1024).toFixed(1)} KB</span>
          </div>
          <div className="flex flex-wrap gap-1.5 border-b border-white/10 bg-black/20 px-2.5 py-2">
            <span className="mr-1 self-center text-xs text-zinc-500">示例</span>
            {EXAMPLES.map((e) => (
              <button
                key={e.id}
                title={e.hint}
                onClick={() => loadExample(e.id)}
                className={'rounded-full border px-3 py-1 text-xs transition ' + (exId === e.id ? 'border-emerald-400/60 bg-emerald-400/15 text-emerald-200' : 'border-white/10 text-zinc-400 hover:bg-white/10')}
              >
                {e.label}
              </button>
            ))}
            <button onClick={() => { setCode(''); setExId(''); area.current?.focus(); }} className="rounded-full border border-white/10 px-3 py-1 text-xs text-zinc-400 hover:bg-white/10">
              清空
            </button>
          </div>
          <div className="relative flex h-[440px] font-mono text-[12.5px] leading-5">
            <div ref={gutter} className="w-12 shrink-0 select-none overflow-hidden bg-black/30 py-3 pr-2 text-right text-zinc-600 whitespace-pre">
              {gutterText}
            </div>
            <textarea
              ref={area}
              value={code}
              spellCheck={false}
              wrap="off"
              placeholder="在这里粘贴完整的 Kaggle 代码(Ctrl+V),然后点击「运行」…"
              onChange={(e) => { setCode(e.target.value); setExId(''); }}
              onScroll={(e) => { if (gutter.current) gutter.current.scrollTop = e.currentTarget.scrollTop; }}
              className="h-full w-full resize-none overflow-auto bg-transparent px-3 py-3 whitespace-pre text-zinc-100 outline-none placeholder:text-zinc-600"
            />
          </div>
        </section>

        {/* ---------------------------------------------------------------- console */}
        <section className="flex min-h-0 flex-col overflow-hidden rounded-xl border border-white/10 bg-zinc-900/70">
          <div className="flex items-center gap-2 border-b border-white/10 p-2.5">
            <span className="text-sm font-semibold text-zinc-200">控制台</span>
            {sim.result && (
              <span className={'rounded-full px-2 py-0.5 text-xs ' + (sim.result.ok ? 'bg-emerald-400/15 text-emerald-300' : 'bg-red-400/15 text-red-300')}>
                {sim.result.ok ? '成功' : '失败'} · {(sim.result.ms / 1000).toFixed(1)} s
              </span>
            )}
            <input value={filter} onChange={(e) => setFilter(e.target.value)} placeholder="过滤…" className="ml-auto w-32 rounded-md border border-white/10 bg-black/30 px-2 py-1 text-xs text-zinc-200 outline-none focus:border-emerald-400/50" />
            <button onClick={() => download('console.log', sim.logs.map((l) => l.t).join('\n'), 'text/plain')} className="rounded-md border border-white/10 px-2 py-1 text-xs text-zinc-300 hover:bg-white/10">保存</button>
            <button onClick={sim.clearLogs} className="rounded-md border border-white/10 px-2 py-1 text-xs text-zinc-300 hover:bg-white/10">清除</button>
          </div>
          <div ref={logRef} className="h-[440px] overflow-auto bg-black/40 p-3 font-mono text-[12px] leading-[1.45]">
            {shown.length === 0 && <div className="text-zinc-600">输出会显示在这里。首次运行需要下载 Pyodide(约 10 MB),之后由浏览器缓存。</div>}
            {shown.map((l, i) => (
              <div key={i} className={'break-words whitespace-pre-wrap ' + lineClass(l.k, l.t)}>
                {l.t}
              </div>
            ))}
          </div>
          {sim.files.length > 0 && (
            <div className="border-t border-white/10 p-2.5">
              <div className="mb-1.5 text-xs text-zinc-500">输出文件 /kaggle/working</div>
              <div className="flex flex-wrap gap-1.5">
                {sim.files.map(([p, n]) => (
                  <button
                    key={p}
                    onClick={async () => download(p.split('/').pop() || 'file', await sim.fetchFile(p))}
                    className="rounded-md border border-white/10 bg-white/5 px-2 py-1 text-xs text-zinc-200 hover:bg-white/10"
                  >
                    ⬇ {p.replace('/kaggle/working/', '')} <span className="text-zinc-500">{n > 1048576 ? (n / 1048576).toFixed(1) + ' MB' : Math.round(n / 1024) + ' KB'}</span>
                  </button>
                ))}
              </div>
            </div>
          )}
        </section>
      </div>

      {/* ------------------------------------------------------------------ rich output (IPython.display) */}
      {small.map((h, i) => (
        <iframe key={i} title={'display-' + i} sandbox="allow-scripts" srcDoc={h} className="h-72 w-full rounded-xl border border-white/10 bg-white" />
      ))}

      {/* ------------------------------------------------------------------ the game */}
      <div ref={gameBox}>
        {sim.game ? (
          <section className="overflow-hidden rounded-xl border border-emerald-400/30 bg-zinc-900/70">
            <div className="flex flex-wrap items-center gap-2 border-b border-white/10 p-2.5">
              <span className="text-sm font-semibold text-emerald-300">🎮 {sim.game.name}</span>
              <span className="text-xs text-zinc-500">{(sim.game.size / 1048576).toFixed(1)} MB</span>
              <div className="ml-auto flex gap-2">
                <button onClick={() => { const f = document.getElementById('mk-game'); void f?.requestFullscreen?.(); }} className="rounded-md bg-emerald-500 px-3 py-1 text-xs font-semibold text-emerald-950 hover:bg-emerald-400">全屏</button>
                <button onClick={() => window.open(sim.game?.url, '_blank')} className="rounded-md border border-white/15 px-3 py-1 text-xs text-zinc-200 hover:bg-white/10">新窗口打开</button>
                <button
                  onClick={async () => { const r = await fetch(sim.game?.url || ''); download(sim.game?.name || 'game.html', await r.blob(), 'text/html'); }}
                  className="rounded-md border border-white/15 px-3 py-1 text-xs text-zinc-200 hover:bg-white/10"
                >
                  下载 HTML
                </button>
              </div>
            </div>
            <iframe
              id="mk-game"
              title="MineKaggle"
              src={sim.game.url}
              allow="fullscreen; autoplay; clipboard-read; clipboard-write; microphone; camera; pointer-lock"
              sandbox="allow-scripts allow-same-origin allow-pointer-lock allow-popups allow-forms allow-modals allow-downloads"
              className="h-[78vh] min-h-[520px] w-full bg-black"
            />
            <p className="border-t border-white/10 p-2.5 text-xs text-zinc-500">
              浏览器标签里没有 gcc / rustc / node:模拟器使用逐字节一致的 JS 孪生生成同一个世界。完整的 C / Rust / JS 三语言光照图烘焙只在真正的 Kaggle(有 gcc)里运行 —— 在 Kaggle 里生成的 minekaggle_v15.html 下载后用 Chrome / Edge 打开画质最高。
            </p>
          </section>
        ) : (
          <div className="rounded-xl border border-dashed border-white/10 p-6 text-center text-sm text-zinc-500">运行完成后,游戏窗口会出现在这里(可全屏)。</div>
        )}
      </div>
    </div>
  );
}
