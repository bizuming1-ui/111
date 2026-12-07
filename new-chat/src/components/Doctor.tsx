import { useCallback, useEffect, useState } from "react";
import { loadCore, wasmInfo } from "../core";
import { publicBase, iceServers, type Settings } from "../lib/config";
import { probeRelay } from "../lib/relay";
import { Panel } from "./Simulator";

type Level = "run" | "ok" | "warn" | "bad";
interface Check {
  id: string;
  name: string;
  level: Level;
  detail: string;
  fix?: string;
}

/** Probes which ICE candidate types a STUN server yields (host = LAN works, srflx = NAT traversal works). */
function probeIce(servers: RTCIceServer[], ms = 4500): Promise<{ types: string[]; ms: number }> {
  return new Promise((resolve) => {
    const t0 = performance.now();
    const types = new Set<string>();
    const pc = new RTCPeerConnection({ iceServers: servers });
    pc.createDataChannel("probe");
    const done = () => {
      pc.close();
      resolve({ types: [...types], ms: Math.round(performance.now() - t0) });
    };
    pc.onicecandidate = (e) => {
      if (!e.candidate) return done();
      const m = / typ (\w+)/.exec(e.candidate.candidate);
      if (m) types.add(m[1]);
    };
    pc.createOffer().then((o) => pc.setLocalDescription(o));
    setTimeout(done, ms);
  });
}

export function Doctor({ settings }: { settings: Settings }) {
  const [checks, setChecks] = useState<Check[]>([]);
  const [running, setRunning] = useState(false);

  const run = useCallback(async () => {
    setRunning(true);
    const out: Check[] = [];
    const add = (c: Check) => {
      out.push(c);
      setChecks([...out]);
    };
    const base = publicBase(settings);
    setChecks([]);

    add({ id: "ctx", name: "安全上下文 (HTTPS)", level: window.isSecureContext ? "ok" : "bad", detail: window.isSecureContext ? location.protocol + "//" + location.host : "当前不是 HTTPS，WebCrypto 不可用", fix: "必须通过 https:// 访问（GitHub Pages 自带 HTTPS）。" });
    add({ id: "host", name: "手机能否打开本页", level: base.source === "fallback" ? "warn" : "ok", detail: base.source === "fallback" ? `当前是预览/本地地址；二维码将指向 ${base.url}` : `二维码指向 ${base.url}`, fix: "把站点部署到 GitHub Pages（见「部署教程」），或在高级设置里填写公开地址。" });
    add({ id: "crypto", name: "WebCrypto (AES-GCM/ECDH/HKDF)", level: crypto?.subtle ? "ok" : "bad", detail: crypto?.subtle ? "可用" : "不可用" });
    try {
      const core = await loadCore();
      add({ id: "core", name: "Rust/WASM 协议内核", level: core.engine === "rust-wasm" ? "ok" : "warn", detail: `${core.engine} · ${wasmInfo.bytes} B · sha256 ${wasmInfo.sha256.slice(0, 12)}…`, fix: core.engine === "rust-wasm" ? undefined : "已自动回退到 TypeScript 内核，功能不受影响。" });
    } catch (e) {
      add({ id: "core", name: "协议内核", level: "bad", detail: String(e) });
    }
    add({ id: "rtc", name: "WebRTC (RTCPeerConnection)", level: typeof RTCPeerConnection !== "undefined" ? "ok" : "bad", detail: typeof RTCPeerConnection !== "undefined" ? "可用" : "此浏览器不支持" });
    add({ id: "es", name: "EventSource (SSE)", level: typeof EventSource !== "undefined" ? "ok" : "bad", detail: typeof EventSource !== "undefined" ? "可用" : "不支持，无法订阅信令中继" });

    add({ id: "relay", name: `信令中继 ${new URL(settings.relayUrl).host}`, level: "run", detail: "往返测试中…" });
    const r = await probeRelay(settings.relayUrl);
    out[out.length - 1] = { id: "relay", name: `信令中继 ${new URL(settings.relayUrl).host}`, level: r.ok ? "ok" : "bad", detail: r.ok ? `发布→订阅往返成功 · ${r.ms} ms` : (r.error ?? "失败"), fix: r.ok ? undefined : "你的网络可能拦截了该中继。换一个 ntfy 兼容中继（高级设置）或自建，见教程「排错」。" };
    setChecks([...out]);

    if (typeof RTCPeerConnection !== "undefined") {
      add({ id: "ice", name: "ICE / STUN 候选", level: "run", detail: "收集中…" });
      const i = await probeIce(iceServers(settings));
      const hasHost = i.types.includes("host");
      const hasSrflx = i.types.includes("srflx");
      out[out.length - 1] = {
        id: "ice",
        name: "ICE / STUN 候选",
        level: hasSrflx ? "ok" : hasHost ? "warn" : "bad",
        detail: `类型：${i.types.join(", ") || "无"} · ${i.ms} ms`,
        fix: hasSrflx ? undefined : "没有 srflx：跨网络（Wi-Fi ↔ 蜂窝）可能失败；同一 Wi-Fi 下仍可连接。需要跨网络请配置 TURN。",
      };
      setChecks([...out]);
    }
    const nav = navigator as Navigator & { wakeLock?: unknown };
    add({ id: "wl", name: "屏幕常亮 (Wake Lock)", level: nav.wakeLock ? "ok" : "warn", detail: nav.wakeLock ? "可用" : "不支持：配对期间请手动保持亮屏" });
    setRunning(false);
  }, [settings]);

  useEffect(() => {
    void run();
  }, [run]);

  const tone: Record<Level, string> = { run: "bg-sky-400 animate-pulse", ok: "bg-emerald-400", warn: "bg-amber-400", bad: "bg-rose-500" };
  const bad = checks.filter((c) => c.level === "bad").length;
  const warn = checks.filter((c) => c.level === "warn").length;
  return (
    <div className="mx-auto max-w-3xl space-y-5">
      <div>
        <h2 className="text-xl font-bold text-white">🩺 连接诊断</h2>
        <p className="mt-1 text-sm text-slate-400">在<b className="text-slate-200">真正要使用的手机</b>上打开本页运行一次：能提前发现 90% 的“扫码后连不上”问题。</p>
      </div>
      <Panel
        title={running ? "检测中…" : bad ? `发现 ${bad} 个问题` : warn ? `通过（${warn} 条提醒）` : "全部通过 ✓"}
        right={
          <button className="rounded-lg bg-slate-800 px-3 py-1 text-xs text-slate-200 hover:bg-slate-700" onClick={() => void run()} disabled={running}>
            重新检测
          </button>
        }
      >
        <ul className="divide-y divide-white/5">
          {checks.map((c) => (
            <li key={c.id} className="flex gap-3 py-2.5">
              <span className={`mt-1.5 h-2.5 w-2.5 shrink-0 rounded-full ${tone[c.level]}`} />
              <div className="min-w-0">
                <div className="text-sm font-medium text-slate-100">{c.name}</div>
                <div className="break-words text-xs text-slate-400">{c.detail}</div>
                {c.fix && c.level !== "ok" && <div className="mt-1 text-xs text-amber-300">→ {c.fix}</div>}
              </div>
            </li>
          ))}
        </ul>
      </Panel>
    </div>
  );
}
