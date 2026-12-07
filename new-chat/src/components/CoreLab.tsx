import { useEffect, useMemo, useState } from "react";
import { createTsCore, hex, loadCore, wasmInfo, type Core } from "../core";
import evidence from "../generated/crosscheck.json";
import { CORE_ERRORS, FRAME_NAMES } from "../lib/protocol";
import { Panel } from "./Simulator";

const FIELD_CLS = ["bg-violet-500/30 text-violet-200", "bg-slate-500/40 text-slate-200", "bg-sky-500/30 text-sky-200", "bg-teal-500/30 text-teal-200", "bg-amber-500/30 text-amber-200", "bg-slate-700/60 text-slate-300", "bg-rose-500/30 text-rose-200"];
const FIELDS = ["magic", "version", "type", "flags", "seq", "length", "payload", "crc32"];
function fieldOf(i: number, n: number): number {
  if (i < 2) return 0;
  if (i === 2) return 1;
  if (i === 3) return 2;
  if (i < 6) return 3;
  if (i < 10) return 4;
  if (i < 14) return 5;
  if (i >= n - 4) return 7;
  return 6;
}
const colorOf = (f: number) => FIELD_CLS[[0, 1, 2, 3, 4, 2, 5, 6][f]];

const timeIt = (fn: () => void) => {
  const t = performance.now();
  fn();
  return performance.now() - t;
};

export function CoreLab() {
  const [core, setCore] = useState<Core | null>(null);
  const ts = useMemo(() => createTsCore(), []);
  useEffect(() => {
    void loadCore().then(setCore);
  }, []);
  return (
    <div className="mx-auto max-w-5xl space-y-5">
      <div>
        <h2 className="text-xl font-bold text-white">🧬 内核实验室</h2>
        <p className="mt-1 text-sm text-slate-400">协议内核用 Rust 写成并编译为 25 KB 的 WASM，在手机浏览器里真实运行；C、Python、TypeScript 各有一份独立实现用来互相审计。</p>
      </div>
      <div className="grid gap-5 lg:grid-cols-2">
        <Anatomy core={core} />
        <Differential core={core} ts={ts} />
      </div>
      <Bench core={core} ts={ts} />
      <Evidence core={core} />
    </div>
  );
}

function Anatomy({ core }: { core: Core | null }) {
  const [text, setText] = useState("hello 你好");
  const [flips, setFlips] = useState<number[]>([]);
  const frame = useMemo(() => {
    if (!core) return new Uint8Array(0);
    const f = core.encodeFrame(2, 0, 7, new TextEncoder().encode(text.slice(0, 40)));
    const g = f.slice();
    flips.forEach((i) => i < g.length && (g[i] ^= 1));
    return g;
  }, [core, text, flips]);
  const res = core && frame.length ? core.decodeFrame(frame) : null;
  return (
    <Panel title="帧解剖" subtitle="点任意字节翻转 1 个比特，看 Rust 内核如何拒绝">
      <input className="mb-3 w-full rounded-lg bg-slate-800 px-3 py-1.5 text-sm text-white outline-none focus:ring-1 focus:ring-emerald-400" value={text} onChange={(e) => (setText(e.target.value), setFlips([]))} />
      <div className="flex flex-wrap gap-1 font-mono text-xs">
        {[...frame].map((b, i) => (
          <button
            key={i}
            title={`${FIELDS[fieldOf(i, frame.length)]} · 点击翻转`}
            onClick={() => setFlips((f) => (f.includes(i) ? f.filter((x) => x !== i) : [...f, i]))}
            className={`rounded px-1 py-0.5 ${colorOf(fieldOf(i, frame.length))} ${flips.includes(i) ? "ring-2 ring-white" : ""}`}
          >
            {b.toString(16).padStart(2, "0")}
          </button>
        ))}
      </div>
      <div className="mt-2 flex flex-wrap gap-x-3 gap-y-1 text-[10px] text-slate-400">
        {FIELDS.map((f, i) => (
          <span key={f} className="flex items-center gap-1">
            <i className={`inline-block h-2 w-2 rounded-sm ${colorOf(i).split(" ")[0]}`} />
            {f}
          </span>
        ))}
      </div>
      <div className={`mt-3 rounded-lg p-2.5 text-xs ${res?.ok ? "bg-emerald-500/10 text-emerald-300" : "bg-rose-500/10 text-rose-300"}`}>
        {!res ? "加载内核…" : res.ok ? `✓ 解码成功 · type=${FRAME_NAMES[res.frame.type] ?? res.frame.type} · seq=${res.frame.seq} · ${res.frame.payload.length} B` : `✗ 拒绝：${CORE_ERRORS[res.code] ?? res.code}`}
      </div>
    </Panel>
  );
}

function Differential({ core, ts }: { core: Core | null; ts: Core }) {
  const [out, setOut] = useState<{ n: number; bad: number; ms: number } | null>(null);
  const run = () => {
    if (!core) return;
    const t = performance.now();
    let n = 0;
    let bad = 0;
    const rnd = (k: number) => crypto.getRandomValues(new Uint8Array(k));
    const eq = (a: unknown, b: unknown) => JSON.stringify(a, (_, v) => (v instanceof Uint8Array ? hex(v) : v)) === JSON.stringify(b, (_, v) => (v instanceof Uint8Array ? hex(v) : v));
    for (let i = 0; i < 400; i++) {
      const p = rnd(i % 50 === 0 ? 3000 : (i * 7) % 200);
      const seq = (rnd(4).reduce((a, b) => a * 256 + b, 0) >>> 0) % 4294967295;
      const f1 = core.encodeFrame(2, i & 0xffff, seq, p);
      const f2 = ts.encodeFrame(2, i & 0xffff, seq, p);
      const m = f1.slice();
      if (i % 2) m[rnd(1)[0] % m.length] ^= 1 << (rnd(1)[0] % 8);
      const cut = i % 5 === 0 ? m.slice(0, rnd(1)[0] % m.length) : m;
      const checks: [unknown, unknown][] = [
        [f1, f2],
        [core.crc32(p), ts.crc32(p)],
        [core.sha256(p), ts.sha256(p)],
        [core.decodeFrame(cut), ts.decodeFrame(cut)],
        [core.sas(p.slice(0, 65), p.slice(0, 33), p.slice(0, 16)), ts.sas(p.slice(0, 65), p.slice(0, 33), p.slice(0, 16))],
      ];
      for (const [x, y] of checks) {
        n++;
        if (!eq(x, y)) bad++;
      }
    }
    setOut({ n, bad, ms: Math.round(performance.now() - t) });
  };
  return (
    <Panel title="实时差分测试" subtitle="此刻在你的浏览器里：Rust/WASM 对比 TypeScript">
      <p className="mb-3 text-xs leading-relaxed text-slate-400">随机载荷、随机比特翻转、随机截断，对 CRC32 / SHA-256 / 帧编解码 / 安全码做逐字节比对。</p>
      <button disabled={!core || core.engine !== "rust-wasm"} onClick={run} className="rounded-xl bg-emerald-500 px-4 py-2 text-xs font-semibold text-slate-950 hover:bg-emerald-400 disabled:opacity-40">
        运行 2000 项比对
      </button>
      {core && core.engine !== "rust-wasm" && <p className="mt-2 text-xs text-amber-300">当前使用 TypeScript 回退内核，无法对比。</p>}
      {out && (
        <div className={`mt-3 rounded-lg p-3 text-sm ${out.bad ? "bg-rose-500/10 text-rose-300" : "bg-emerald-500/10 text-emerald-300"}`}>
          {out.bad ? `✗ ${out.bad} 项不一致` : `✓ ${out.n} 项全部一致`} <span className="text-xs text-slate-400">· {out.ms} ms</span>
        </div>
      )}
      <p className="mt-3 font-mono text-[10px] text-slate-600">wasm sha256 {wasmInfo.sha256.slice(0, 32)}…</p>
    </Panel>
  );
}

function Bench({ core, ts }: { core: Core | null; ts: Core }) {
  const [res, setRes] = useState<{ wasm: number; ts: number; web: number } | null>(null);
  const [busy, setBusy] = useState(false);
  const run = async () => {
    if (!core) return;
    setBusy(true);
    await new Promise((r) => setTimeout(r, 30));
    const data = new Uint8Array(8 * 1024 * 1024);
    for (let o = 0; o < data.length; o += 65536) crypto.getRandomValues(data.subarray(o, o + 65536));
    const w = timeIt(() => core.sha256(data));
    const t = timeIt(() => ts.sha256(data));
    const t0 = performance.now();
    await crypto.subtle.digest("SHA-256", data);
    setRes({ wasm: w, ts: t, web: performance.now() - t0 });
    setBusy(false);
  };
  const max = res ? Math.max(res.wasm, res.ts, res.web) : 1;
  const rows: [string, number | undefined, string][] = [
    ["Rust → WASM", res?.wasm, "bg-orange-400"],
    ["TypeScript", res?.ts, "bg-sky-400"],
    ["WebCrypto（原生）", res?.web, "bg-emerald-400"],
  ];
  return (
    <Panel title="基准：SHA-256 × 8 MB" subtitle="文件传输用 Rust 内核做流式校验——这是它在手机上的真实开销" right={<button onClick={() => void run()} disabled={busy || !core} className="rounded-lg bg-slate-800 px-3 py-1 text-xs text-slate-200 hover:bg-slate-700 disabled:opacity-40">{busy ? "测试中…" : "运行"}</button>}>
      <div className="space-y-2">
        {rows.map(([n, v, c]) => (
          <div key={n} className="flex items-center gap-3 text-xs">
            <span className="w-32 shrink-0 text-slate-300">{n}</span>
            <div className="h-3 flex-1 overflow-hidden rounded bg-slate-800">
              <div className={`h-full ${c}`} style={{ width: v ? `${Math.max(2, (v / max) * 100)}%` : 0 }} />
            </div>
            <span className="w-20 text-right font-mono text-slate-400">{v ? `${v.toFixed(1)} ms` : "—"}</span>
          </div>
        ))}
      </div>
    </Panel>
  );
}

function Evidence({ core }: { core: Core | null }) {
  const e = evidence;
  const langs = [
    ["Rust → WASM", "native/rust/src/lib.rs", "协议内核：成帧、CRC-32、流式 SHA-256、SAS。25 KB，在浏览器里运行", "bg-orange-500/20 text-orange-300"],
    ["C", "native/c/pairlink_ref.c", "独立参考实现，用于差分测试", "bg-sky-500/20 text-sky-300"],
    ["Python", "tools/pairlink_ref.py", "基于 zlib/hashlib 的第三参考实现", "bg-yellow-500/20 text-yellow-300"],
    ["TypeScript", "src/", "应用、WebRTC、WebCrypto、协议引擎；ts-core.ts 是 WASM 不可用时的回退内核", "bg-indigo-500/20 text-indigo-300"],
    ["JavaScript (Node)", "tools/*.mjs", "交叉验证、端到端模拟、WASM 内嵌脚本", "bg-emerald-500/20 text-emerald-300"],
  ];
  return (
    <Panel title="四语言交叉验证（构建期证据）" subtitle={`make verify 于 ${new Date(e.generatedAt).toLocaleString()} 生成 · 同一份报告随站点发布`}>
      <div className="grid gap-4 md:grid-cols-[1fr_1.2fr]">
        <div>
          <div className={`rounded-xl p-4 ${e.allAgree ? "bg-emerald-500/10" : "bg-rose-500/10"}`}>
            <div className="text-3xl font-bold text-emerald-300">{e.cases.toLocaleString()}</div>
            <div className="text-xs text-slate-300">条用例，{e.implementations.length} 个实现逐行一致</div>
            <div className="mt-2 text-[11px] text-slate-400">{e.implementations.join(" = ")}</div>
          </div>
          <dl className="mt-3 grid grid-cols-2 gap-x-3 gap-y-1 text-[11px] text-slate-400">
            <dt>crc32</dt><dd className="text-right font-mono text-slate-300">{e.byKind.crc32}</dd>
            <dt>sha256 / 流式</dt><dd className="text-right font-mono text-slate-300">{e.byKind.sha256} / {e.byKind.sha256Stream}</dd>
            <dt>帧编码</dt><dd className="text-right font-mono text-slate-300">{e.byKind.frameEncode}</dd>
            <dt>帧解码（接受 / 拒绝）</dt><dd className="text-right font-mono text-slate-300">{e.decodeAccepted} / {e.decodeRejected}</dd>
            <dt>覆盖错误码</dt><dd className="text-right font-mono text-slate-300">{e.errorCodes.join(" ")}</dd>
          </dl>
          <p className="mt-3 break-all font-mono text-[10px] text-slate-600">
            {e.wasmSha256 === wasmInfo.sha256 ? "✓ 报告对应的 wasm 与当前页面内嵌的完全相同" : "⚠ wasm 已变更，请重新运行 make verify"}
            <br />引擎：{core?.engine ?? "…"}
          </p>
        </div>
        <ul className="space-y-2">
          {langs.map(([n, p, d, c]) => (
            <li key={n} className="flex gap-3 rounded-xl bg-slate-950/50 p-2.5">
              <span className={`h-fit shrink-0 rounded-md px-2 py-0.5 text-[11px] font-semibold ${c}`}>{n}</span>
              <div className="min-w-0 text-[11px] leading-snug text-slate-400">
                <div className="font-mono text-slate-300">{p}</div>
                {d}
              </div>
            </li>
          ))}
        </ul>
      </div>
    </Panel>
  );
}
