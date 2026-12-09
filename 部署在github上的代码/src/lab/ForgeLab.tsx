import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import forge15Src from '../repo/v15/js/forge15.js?raw';

/* Forge lab: the JavaScript twin of forge15.c / forge15.rs (integer-only, byte-identical) running on every core of THIS tab through Web Workers.
   It bakes the same light atlas channels (64-block AO + the new 144-block wide sky occlusion) on a procedural terrain and shows them converging. */

// eslint-disable-next-line @typescript-eslint/no-explicit-any
declare const Forge15: any;

function labGlue() {
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  const ctx: any = self;
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  let st: any = null;
  const loop = async (target: number) => {
    while (!st.stop && st.passes < target) {
      const t = performance.now();
      for (let i = 0; i < st.rows.length; i++) Forge15.aoRow(st.hs, st.w, st.pad, st.size, st.rows[i], st.passes, st.acc[i], st.accw[i], st.best);
      st.passes++;
      st.busy += performance.now() - t;
      ctx.postMessage({ type: 'prog', passes: st.passes, busy: st.busy });
      await new Promise((r) => setTimeout(r, 0));
    }
    ctx.postMessage({ type: 'idle', passes: st.passes });
  };
  ctx.onmessage = (e: MessageEvent) => {
    const m = e.data;
    if (m.type === 'init') {
      const size = m.size as number;
      const best = new Int32Array(size);
      const sun = new Uint8Array(size * 12), h0 = new Uint8Array(size), cav = new Uint8Array(size);
      const t0 = performance.now();
      for (const tx of m.rows as number[]) Forge15.staticRow(m.hs, m.w, m.pad, size, tx, sun, h0, cav, best);
      st = { hs: m.hs, w: m.w, pad: m.pad, size, rows: m.rows, best, acc: (m.rows as number[]).map(() => new Uint32Array(size)), accw: (m.rows as number[]).map(() => new Uint32Array(size)), passes: 0, stop: false, busy: performance.now() - t0 };
      ctx.postMessage({ type: 'ready', ms: performance.now() - t0 });
    } else if (m.type === 'run') {
      st.stop = false;
      void loop(m.target);
    } else if (m.type === 'stop') {
      if (st) st.stop = true;
    } else if (m.type === 'snap') {
      const size = st.size, n = st.rows.length;
      const ao = new Uint8Array(n * size), wao = new Uint8Array(n * size);
      for (let i = 0; i < n; i++) for (let z = 0; z < size; z++) {
        ao[i * size + z] = Forge15.aoByte(st.acc[i][z], st.passes, 8);
        wao[i * size + z] = Forge15.aoByte(st.accw[i][z], st.passes, 4);
      }
      ctx.postMessage({ type: 'snap', rows: st.rows, ao, wao, passes: st.passes }, [ao.buffer, wao.buffer]);
    }
  };
}

const WORKER_SRC = forge15Src + '\n(' + labGlue.toString() + ')();';

// eslint-disable-next-line @typescript-eslint/no-explicit-any
let F15: any = null;
const getF = () => (F15 ??= new Function(forge15Src + '; return Forge15;')());

function makeTerrain(w: number): Uint8Array {
  const F = getF();
  const lat = (o: number, gx: number, gz: number) => (F.hmix(77 + o, gx + 4096, gz + 4096) & 1023) / 1023;
  const noise = (o: number, x: number, z: number, cell: number) => {
    const fx = x / cell, fz = z / cell, gx = Math.floor(fx), gz = Math.floor(fz);
    const tx = fx - gx, tz = fz - gz, sx = tx * tx * (3 - 2 * tx), sz = tz * tz * (3 - 2 * tz);
    const a = lat(o, gx, gz), b = lat(o, gx + 1, gz), c = lat(o, gx, gz + 1), d = lat(o, gx + 1, gz + 1);
    return a + (b - a) * sx + (c - a) * sz + (a - b - c + d) * sx * sz;
  };
  const cols = new Uint8Array(w * w * 3);
  for (let x = 0; x < w; x++) for (let z = 0; z < w; z++) {
    const n = noise(0, x, z, 180) * 0.5 + noise(1, x, z, 70) * 0.28 + noise(2, x, z, 28) * 0.15 + noise(3, x, z, 11) * 0.07;
    const ridge = 1 - Math.abs(2 * noise(4, x, z, 120) - 1);
    const h = 14 + Math.max(0, n - 0.30) * 62 + ridge * ridge * ridge * 16 * Math.max(0, n - 0.35) * 2.2;
    cols[(x * w + z) * 3] = Math.max(0, Math.min(63, Math.round(h)));
  }
  return cols;
}

interface Stats { passes: number; ms: number; busy: number; tps: number }

export default function ForgeLab() {
  const maxThreads = Math.min(16, navigator.hardwareConcurrency || 4);
  const [size, setSize] = useState(384);
  const [target, setTarget] = useState(256);
  const [threads, setThreads] = useState(maxThreads);
  const [state, setState] = useState<'idle' | 'prep' | 'run'>('idle');
  const [stats, setStats] = useState<Stats | null>(null);
  const selfFnv = useMemo(() => {
    try { return getF().selftest() as string; } catch { return '?'; }
  }, []);
  const cvH = useRef<HTMLCanvasElement>(null);
  const cvA = useRef<HTMLCanvasElement>(null);
  const cvW = useRef<HTMLCanvasElement>(null);
  const cvC = useRef<HTMLCanvasElement>(null);
  const workers = useRef<Worker[]>([]);
  const timer = useRef<number>(0);
  const prog = useRef<{ passes: number[]; busy: number[]; rows: number[]; t0: number }>({ passes: [], busy: [], rows: [], t0: 0 });
  const terrain = useRef<{ size: number; cols: Uint8Array; w: number; pad: number } | null>(null);
  const bufs = useRef<{ ao: Uint8Array; wao: Uint8Array } | null>(null);

  const stopAll = useCallback(() => {
    clearInterval(timer.current);
    workers.current.forEach((w) => w.terminate());
    workers.current = [];
  }, []);
  useEffect(() => stopAll, [stopAll]);

  const paint = useCallback(() => {
    const T = terrain.current;
    const b = bufs.current;
    if (!T || !b) return;
    const n = T.size;
    const mk = (cv: HTMLCanvasElement | null, f: (i: number, h: number) => [number, number, number]) => {
      if (!cv) return;
      cv.width = n; cv.height = n;
      const g = cv.getContext('2d');
      if (!g) return;
      const img = g.createImageData(n, n);
      for (let x = 0; x < n; x++) for (let z = 0; z < n; z++) {
        const i = x * n + z, h = T.cols[((x + T.pad) * T.w + z + T.pad) * 3], p = (z * n + x) * 4;
        const [r, gg, bb] = f(i, h);
        img.data[p] = r; img.data[p + 1] = gg; img.data[p + 2] = bb; img.data[p + 3] = 255;
      }
      g.putImageData(img, 0, 0);
    };
    const land = (h: number): [number, number, number] => {
      if (h <= 22) return [40, 80, 140];
      const t = (h - 22) / 41;
      return [Math.round(70 + 150 * t), Math.round(120 + 80 * (1 - Math.abs(t - 0.4))), Math.round(60 + 140 * t * t)];
    };
    mk(cvH.current, (_i, h) => land(h));
    mk(cvA.current, (i) => { const v = b.ao[i]; return [v, v, v]; });
    mk(cvW.current, (i) => { const v = b.wao[i]; return [v, v, v]; });
    mk(cvC.current, (i, h) => {
      const [r, g, bl] = land(h);
      const k = (b.ao[i] / 255) * (0.8 + 0.2 * (b.wao[i] / 255)) * 1.15;
      return [Math.min(255, r * k), Math.min(255, g * k), Math.min(255, bl * k)];
    });
  }, []);

  const start = useCallback(() => {
    stopAll();
    setState('prep');
    setStats(null);
    setTimeout(() => {
      const pad = 150, w = size + 2 * pad;
      const cols = makeTerrain(w);
      terrain.current = { size, cols, w, pad };
      const hs: Uint8Array = getF().heights(cols, w);
      bufs.current = { ao: new Uint8Array(size * size), wao: new Uint8Array(size * size) };
      const N = Math.max(1, Math.min(threads, size));
      prog.current = { passes: new Array(N).fill(0), busy: new Array(N).fill(0), rows: new Array(N).fill(0), t0: 0 };
      const url = URL.createObjectURL(new Blob([WORKER_SRC], { type: 'text/javascript' }));
      let ready = 0;
      for (let i = 0; i < N; i++) {
        const rows: number[] = [];
        for (let r = i; r < size; r += N) rows.push(r);
        prog.current.rows[i] = rows.length;
        const wk = new Worker(url);
        workers.current.push(wk);
        wk.onmessage = (ev: MessageEvent) => {
          const m = ev.data;
          if (m.type === 'ready') {
            ready++;
            if (ready === N) {
              prog.current.t0 = performance.now();
              setState('run');
              workers.current.forEach((x) => x.postMessage({ type: 'run', target }));
              timer.current = window.setInterval(() => workers.current.forEach((x) => x.postMessage({ type: 'snap' })), 450);
            }
          } else if (m.type === 'prog') {
            prog.current.passes[i] = m.passes;
            prog.current.busy[i] = m.busy;
            const P = prog.current, el = performance.now() - P.t0;
            const rp = P.passes.reduce((s, p, k) => s + p * P.rows[k], 0);
            setStats({ passes: Math.min(...P.passes), ms: el, busy: P.busy.reduce((a, b) => a + b, 0) / (N * Math.max(el, 1)), tps: (rp * size) / (Math.max(el, 1) / 1000) });
          } else if (m.type === 'snap') {
            const b = bufs.current;
            if (!b) return;
            (m.rows as number[]).forEach((tx, k) => {
              b.ao.set((m.ao as Uint8Array).subarray(k * size, k * size + size), tx * size);
              b.wao.set((m.wao as Uint8Array).subarray(k * size, k * size + size), tx * size);
            });
            paint();
          } else if (m.type === 'idle') {
            if (prog.current.passes.every((p) => p >= target)) {
              clearInterval(timer.current);
              workers.current.forEach((x) => x.postMessage({ type: 'snap' }));
              setState('idle');
            }
          }
        };
        wk.postMessage({ type: 'init', hs: hs.slice(), w, pad, size, rows });
      }
    }, 30);
  }, [size, target, threads, stopAll, paint]);

  const stop = () => {
    workers.current.forEach((w) => w.postMessage({ type: 'stop' }));
    clearInterval(timer.current);
    workers.current.forEach((w) => w.postMessage({ type: 'snap' }));
    setState('idle');
  };

  const v14ref = (512 * 512) / 0.432; // texel-passes per second of ONE v14 C core on the real window (measured: 432 ms / pass)
  const Sel = ({ label, value, set, opts }: { label: string; value: number; set: (n: number) => void; opts: number[] }) => (
    <label className="flex items-center gap-2 text-sm text-zinc-300">
      {label}
      <select disabled={state !== 'idle'} value={value} onChange={(e) => set(Number(e.target.value))} className="rounded-md border border-white/15 bg-zinc-800 px-2 py-1 text-zinc-100">
        {opts.map((o) => (<option key={o} value={o}>{o}</option>))}
      </select>
    </label>
  );
  const tOpts = Array.from(new Set([1, 2, 4, 8, maxThreads].filter((n) => n <= maxThreads))).sort((a, b) => a - b);

  return (
    <div className="space-y-4">
      <div className="rounded-xl border border-white/10 bg-zinc-900/70 p-4">
        <h2 className="text-lg font-semibold text-zinc-100">Forge 实验室 <span className="text-sm font-normal text-zinc-500">· 在你的浏览器里跑 v15 光照烘焙内核</span></h2>
        <p className="mt-1 text-sm leading-relaxed text-zinc-400">
          这是 forge15.c / forge15.rs 的 JavaScript 孪生(纯整数运算,三种语言逐字节一致),用 Web Worker 占满本标签页的所有核心,对一张程序生成的地形烘焙 64 格天空遮蔽 + 新增的 144 格远程天空遮蔽,并实时显示收敛过程。
          忙碌率是各工作线程真实计算时间 / 墙钟时间,不是估算。
        </p>
        <div className="mt-3 flex flex-wrap items-center gap-4">
          <Sel label="窗口(格)" value={size} set={setSize} opts={[256, 384, 512]} />
          <Sel label="目标轮数" value={target} set={setTarget} opts={[64, 128, 256, 512, 1024]} />
          <Sel label="线程" value={threads} set={setThreads} opts={tOpts} />
          {state === 'run' ? (
            <button onClick={stop} className="rounded-lg bg-red-500 px-4 py-1.5 text-sm font-semibold text-white hover:bg-red-400">■ 停止</button>
          ) : (
            <button onClick={start} disabled={state === 'prep'} className="rounded-lg bg-emerald-500 px-4 py-1.5 text-sm font-semibold text-emerald-950 hover:bg-emerald-400 disabled:opacity-50">{state === 'prep' ? '准备地形…' : '▶ 开始烘焙'}</button>
          )}
          <span className="text-xs text-zinc-500">JS 孪生自检 fnv=<b className={selfFnv === 'a10fe9f8' ? 'text-emerald-300' : 'text-red-300'}>{selfFnv}</b> {selfFnv === 'a10fe9f8' ? '= C = Rust ✓' : '≠ C / Rust(a10fe9f8)'}</span>
        </div>
        <div className="mt-4 grid grid-cols-2 gap-2 text-center sm:grid-cols-5">
          {[
            ['已完成轮数', stats ? stats.passes + ' / ' + target : '—'],
            ['用时', stats ? (stats.ms / 1000).toFixed(1) + ' s' : '—'],
            ['线程忙碌率', stats ? (stats.busy * 100).toFixed(0) + ' %' : '—'],
            ['吞吐', stats ? (stats.tps / 1e6).toFixed(2) + ' M 纹素·轮/s' : '—'],
            ['≈ v14 C 单核的', stats ? (stats.tps / v14ref).toFixed(1) + ' 倍' : '—'],
          ].map(([k, v]) => (
            <div key={k} className="rounded-lg border border-white/10 bg-black/30 px-2 py-2">
              <div className="text-[11px] text-zinc-500">{k}</div>
              <div className="font-mono text-sm text-emerald-300">{v}</div>
            </div>
          ))}
        </div>
        <div className="mt-2 h-1.5 overflow-hidden rounded-full bg-white/10">
          <div className="h-full bg-emerald-400 transition-all" style={{ width: stats ? Math.min(100, (stats.passes / target) * 100) + '%' : '0%' }} />
        </div>
      </div>
      <div className="grid gap-3 sm:grid-cols-2 xl:grid-cols-4">
        {([['合成预览 (高度 × AO × 远程遮蔽)', cvC], ['高度图', cvH], ['天空遮蔽 · 64 格 (图集 G)', cvA], ['远程天空遮蔽 · 144 格 (v15 新增 · 图集 A)', cvW]] as const).map(([t, ref]) => (
          <figure key={t} className="overflow-hidden rounded-xl border border-white/10 bg-zinc-900/70">
            <canvas ref={ref} className="aspect-square w-full bg-black [image-rendering:pixelated]" />
            <figcaption className="px-3 py-2 text-xs text-zinc-400">{t}</figcaption>
          </figure>
        ))}
      </div>
    </div>
  );
}
