"use client";

import { useCallback, useEffect, useRef, useState } from "react";
import { startPoll } from "@/lib/poll";
import { useTunnel } from "@/lib/useTunnel";
import TunnelBadge from "./TunnelBadge";

type Stats = { viewers: number; relay: number; hostOnline: boolean };
const ICE: RTCConfiguration = { iceServers: [{ urls: ["stun:stun.l.google.com:19302", "stun:stun.cloudflare.com:3478"] }] };

const QUALITY = {
  smooth: { label: "流畅 · 1.5 Mbps / 30fps", bitrate: 1_500_000, fps: 30 },
  balanced: { label: "均衡 · 3 Mbps / 30fps", bitrate: 3_000_000, fps: 30 },
  sharp: { label: "清晰 · 6 Mbps / 30fps（适合文字）", bitrate: 6_000_000, fps: 30 },
  ultra: { label: "极致 · 10 Mbps / 60fps", bitrate: 10_000_000, fps: 60 },
} as const;
type QKey = keyof typeof QUALITY;

/** 兼容模式的自适应控制器（AIMD）：与 native/qos.cpp 使用同一算法 */
class Qos {
  quality = 0.7;
  fps = 8;
  update(ms: number, bytes: number, ok: boolean) {
    if (!ok || ms > 600 || bytes > 400_000) {
      this.quality = Math.max(0.3, this.quality * 0.85);
      this.fps = Math.max(2, this.fps * 0.8);
    } else if (ms < 150) {
      this.quality = Math.min(0.85, this.quality + 0.02);
      this.fps = Math.min(15, this.fps + 0.5);
    }
  }
}

export default function HostConsole() {
  const [title, setTitle] = useState("我的屏幕");
  const [q, setQ] = useState<QKey>("balanced");
  const [audio, setAudio] = useState(false);
  const [phase, setPhase] = useState<"idle" | "live" | "ended">("idle");
  const [error, setError] = useState("");
  const [room, setRoom] = useState<{ code: string; token: string; url: string } | null>(null);
  const [stats, setStats] = useState<Stats>({ viewers: 0, relay: 0, hostOnline: true });
  const [copied, setCopied] = useState(false);
  const { base } = useTunnel();
  // 分享网址永远使用公网域名；公网通道未就绪时为 null（绝不输出别人打不开的私有地址）
  const shareUrl = room && base ? `${base}/v/${room.code}` : null;
  const [relayInfo, setRelayInfo] = useState("");
  const [res, setRes] = useState("");

  const videoRef = useRef<HTMLVideoElement>(null);
  const streamRef = useRef<MediaStream | null>(null);
  const stopPollRef = useRef<(() => void) | null>(null);
  const sidRef = useRef(Math.random().toString(36).slice(2, 12));
  const pcs = useRef(new Map<string, RTCPeerConnection>());
  const roomRef = useRef(room);
  const qRef = useRef(q);
  const relayTimer = useRef<number | null>(null);
  const relayOn = useRef(false);

  useEffect(() => {
    roomRef.current = room;
  }, [room]);
  useEffect(() => {
    qRef.current = q;
    pcs.current.forEach(applyBitrate);
    function applyBitrate(pc: RTCPeerConnection) {
      pc.getSenders().forEach((s) => {
        if (s.track?.kind !== "video") return;
        const p = s.getParameters();
        if (!p.encodings?.length) p.encodings = [{}];
        p.encodings[0].maxBitrate = QUALITY[q].bitrate;
        p.encodings[0].maxFramerate = QUALITY[q].fps;
        s.setParameters(p).catch(() => {});
      });
    }
  }, [q]);

  const post = useCallback(async (path: string, body: unknown) => {
    const r = roomRef.current;
    if (!r) return;
    await fetch(`/api/rooms/${r.code}/${path}`, { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify(body) }).catch(() => {});
  }, []);

  const addViewer = useCallback(
    async (viewerId: string) => {
      const stream = streamRef.current;
      if (!stream || pcs.current.has(viewerId)) return;
      const pc = new RTCPeerConnection(ICE);
      pcs.current.set(viewerId, pc);
      const token = roomRef.current!.token;
      stream.getTracks().forEach((t) => pc.addTrack(t, stream));
      pc.onicecandidate = (e) => {
        if (e.candidate) void post("signal", { role: "host", token, to: viewerId, data: { type: "ice", candidate: e.candidate } });
      };
      pc.onconnectionstatechange = () => {
        if (["failed", "closed"].includes(pc.connectionState)) {
          pc.close();
          if (pcs.current.get(viewerId) === pc) pcs.current.delete(viewerId);
        }
      };
      pc.getSenders().forEach((s) => {
        if (s.track?.kind !== "video") return;
        const p = s.getParameters();
        if (!p.encodings?.length) p.encodings = [{}];
        p.encodings[0].maxBitrate = QUALITY[qRef.current].bitrate;
        p.encodings[0].maxFramerate = QUALITY[qRef.current].fps;
        s.setParameters(p).catch(() => {});
      });
      const offer = await pc.createOffer();
      await pc.setLocalDescription(offer);
      await post("signal", { role: "host", token, to: viewerId, data: { type: "offer", sdp: pc.localDescription } });
    },
    [post]
  );

  const stopRelay = useCallback(() => {
    relayOn.current = false;
    if (relayTimer.current) window.clearTimeout(relayTimer.current);
    relayTimer.current = null;
    setRelayInfo("");
  }, []);

  const startRelay = useCallback(() => {
    if (relayOn.current) return;
    relayOn.current = true;
    const qos = new Qos();
    const canvas = document.createElement("canvas");
    const small = document.createElement("canvas");
    small.width = 48;
    small.height = 27;
    const sctx = small.getContext("2d", { willReadFrequently: true })!;
    let last: Uint8ClampedArray | null = null;
    let lastSent = 0;
    const loop = async () => {
      if (!relayOn.current) return;
      const v = videoRef.current;
      const r = roomRef.current;
      const t0 = performance.now();
      let delay = 1000 / qos.fps;
      try {
        if (v && r && v.videoWidth) {
          // 静止画面检测：缩略图无变化则跳过，1 秒保活一帧
          sctx.drawImage(v, 0, 0, small.width, small.height);
          const cur = sctx.getImageData(0, 0, small.width, small.height).data;
          let diff = 0;
          if (last) for (let i = 0; i < cur.length; i += 4) diff += Math.abs(cur[i] - last[i]) + Math.abs(cur[i + 1] - last[i + 1]) + Math.abs(cur[i + 2] - last[i + 2]);
          const changed = !last || diff > 600;
          last = cur;
          if (changed || t0 - lastSent > 1000) {
            const scale = Math.min(1, 1600 / v.videoWidth);
            canvas.width = Math.round(v.videoWidth * scale);
            canvas.height = Math.round(v.videoHeight * scale);
            canvas.getContext("2d")!.drawImage(v, 0, 0, canvas.width, canvas.height);
            const blob: Blob | null = await new Promise((res) => canvas.toBlob(res, "image/jpeg", qos.quality));
            if (blob) {
              const resp = await fetch(`/api/rooms/${r.code}/frame?token=${r.token}`, { method: "POST", body: blob });
              qos.update(performance.now() - t0, blob.size, resp.ok);
              lastSent = performance.now();
              setRelayInfo(`${qos.fps.toFixed(1)} fps · Q${Math.round(qos.quality * 100)} · ${(blob.size / 1024).toFixed(0)} KB/帧`);
            }
          }
        }
      } catch {
        qos.update(9999, 0, false);
      }
      delay = Math.max(0, 1000 / qos.fps - (performance.now() - t0));
      relayTimer.current = window.setTimeout(loop, delay);
    };
    void loop();
  }, []);

  const stop = useCallback(async () => {
    stopRelay();
    stopPollRef.current?.();
    pcs.current.forEach((pc) => pc.close());
    pcs.current.clear();
    streamRef.current?.getTracks().forEach((t) => t.stop());
    streamRef.current = null;
    const r = roomRef.current;
    if (r) await fetch(`/api/rooms/${r.code}/end?token=${r.token}`, { method: "POST" }).catch(() => {});
    setPhase("ended");
  }, [stopRelay]);

  const start = async () => {
    setError("");
    if (!navigator.mediaDevices?.getDisplayMedia) {
      setError("当前浏览器不支持屏幕捕获（需要 HTTPS 与桌面版 Chrome / Edge / Firefox / Safari）。");
      return;
    }
    let stream: MediaStream;
    try {
      stream = await navigator.mediaDevices.getDisplayMedia({ video: { frameRate: { ideal: QUALITY[q].fps, max: 60 }, width: { ideal: 1920 } }, audio });
    } catch (e) {
      setError(e instanceof Error && e.name === "NotAllowedError" ? "你取消了屏幕选择。" : "无法捕获屏幕：" + (e instanceof Error ? e.message : String(e)));
      return;
    }
    const vt = stream.getVideoTracks()[0];
    if ("contentHint" in vt) vt.contentHint = "detail";
    const st = vt.getSettings();
    setRes(`${st.width ?? "?"}×${st.height ?? "?"} @ ${Math.round(st.frameRate ?? 0)}fps`);
    streamRef.current = stream;
    if (videoRef.current) {
      videoRef.current.srcObject = stream;
      void videoRef.current.play().catch(() => {});
    }
    const resp = await fetch("/api/rooms", { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ title, mode: "browser" }) });
    if (!resp.ok) {
      stream.getTracks().forEach((t) => t.stop());
      setError("创建房间失败，请重试。");
      return;
    }
    const data = (await resp.json()) as { code: string; token: string; url: string };
    roomRef.current = data;
    setRoom(data);
    setPhase("live");
    vt.addEventListener("ended", () => void stop());
    stopPollRef.current = startPoll(
      (after) => `/api/rooms/${data.code}/events?role=host&token=${data.token}&sid=${sidRef.current}&after=${after}`,
      ({ event, data: d }) => {
        if (event === "viewer-join") {
          pcs.current.get(d.viewerId)?.close();
          pcs.current.delete(d.viewerId);
          void addViewer(d.viewerId);
        } else if (event === "viewer-leave") {
          pcs.current.get(d.viewerId)?.close();
          pcs.current.delete(d.viewerId);
        } else if (event === "signal") {
          const sig = d.data as { type: string; sdp?: RTCSessionDescriptionInit; candidate?: RTCIceCandidateInit };
          const pc = pcs.current.get(d.from);
          if (!pc) return;
          if (sig.type === "answer" && sig.sdp) void pc.setRemoteDescription(sig.sdp).catch(() => {});
          else if (sig.type === "ice" && sig.candidate) void pc.addIceCandidate(sig.candidate).catch(() => {});
        } else if (event === "stats") {
          setStats(d as Stats);
          if (d.relay > 0) startRelay();
          else stopRelay();
        } else if (event === "replaced") void stop();
      },
      () => void stop()
    );
  };

  useEffect(() => {
    return () => {
      stopPollRef.current?.();
      stopRelay();
      pcs.current.forEach((pc) => pc.close());
      streamRef.current?.getTracks().forEach((t) => t.stop());
    };
  }, [stopRelay]);

  const copy = async () => {
    if (!shareUrl) return;
    try {
      if (shareUrl) await navigator.clipboard.writeText(shareUrl);
    } catch {
      /* 剪贴板不可用 */
    }
    setCopied(true);
    setTimeout(() => setCopied(false), 1500);
  };

  return (
    <div className="mx-auto grid w-full max-w-6xl gap-6 px-5 py-8 lg:grid-cols-[380px_1fr]">
      <section className="space-y-5 rounded-2xl border border-white/10 bg-white/[0.04] p-6">
        <div>
          <h1 className="text-2xl font-semibold">共享我的屏幕</h1>
          <p className="mt-1 text-sm text-slate-400">点击开始后选择窗口 / 整个屏幕，系统会生成一个网址，发给任何人即可实时观看。</p>
        </div>
        <TunnelBadge compact={phase === "live"} />
        {phase !== "live" && (
          <>
            <label className="block space-y-1.5 text-sm">
              <span className="text-slate-300">房间标题</span>
              <input value={title} onChange={(e) => setTitle(e.target.value)} maxLength={60} className="w-full rounded-lg border border-white/10 bg-black/30 px-3 py-2 outline-none focus:border-cyan-400" />
            </label>
            <label className="block space-y-1.5 text-sm">
              <span className="text-slate-300">画质</span>
              <select value={q} onChange={(e) => setQ(e.target.value as QKey)} className="w-full rounded-lg border border-white/10 bg-black/30 px-3 py-2 outline-none focus:border-cyan-400">
                {Object.entries(QUALITY).map(([k, v]) => (
                  <option key={k} value={k}>{v.label}</option>
                ))}
              </select>
            </label>
            <label className="flex items-center gap-2 text-sm text-slate-300">
              <input type="checkbox" checked={audio} onChange={(e) => setAudio(e.target.checked)} /> 同时共享系统 / 标签页声音
            </label>
            <button onClick={start} className="w-full rounded-xl bg-gradient-to-r from-cyan-400 to-blue-500 px-4 py-3 font-semibold text-slate-950 shadow-lg shadow-cyan-500/20 transition hover:brightness-110">
              {phase === "ended" ? "重新开始共享" : "开始共享屏幕"}
            </button>
          </>
        )}
        {error && <p className="rounded-lg border border-red-400/30 bg-red-500/10 px-3 py-2 text-sm text-red-300">{error}</p>}
        {phase === "live" && room && (
          <div className="space-y-4">
            <div className="rounded-xl border border-cyan-400/30 bg-cyan-400/10 p-4">
              <div className="text-xs uppercase tracking-wider text-cyan-300">分享网址（任何人可打开）</div>
              {shareUrl ? (
                <>
                  <div className="mt-1 break-all font-mono text-sm text-white">{shareUrl}</div>
                  <div className="mt-3 flex gap-2">
                    <button onClick={copy} className="flex-1 rounded-lg bg-cyan-400 px-3 py-2 text-sm font-semibold text-slate-950">{copied ? "已复制 ✓" : "复制网址"}</button>
                    <a href={shareUrl} target="_blank" rel="noreferrer" className="rounded-lg border border-white/20 px-3 py-2 text-sm">预览</a>
                  </div>
                </>
              ) : (
                <p className="mt-2 text-sm text-amber-200">公网通道正在建立，地址生成后会自动显示在这里…</p>
              )}
            </div>
            <label className="block space-y-1.5 text-sm">
              <span className="text-slate-300">实时调整画质</span>
              <select value={q} onChange={(e) => setQ(e.target.value as QKey)} className="w-full rounded-lg border border-white/10 bg-black/30 px-3 py-2">
                {Object.entries(QUALITY).map(([k, v]) => (
                  <option key={k} value={k}>{v.label}</option>
                ))}
              </select>
            </label>
            <dl className="grid grid-cols-2 gap-3 text-sm">
              <div className="rounded-lg bg-black/30 p-3"><dt className="text-slate-400">观看人数</dt><dd className="text-2xl font-semibold">{stats.viewers}</dd></div>
              <div className="rounded-lg bg-black/30 p-3"><dt className="text-slate-400">兼容模式观众</dt><dd className="text-2xl font-semibold">{stats.relay}</dd></div>
              <div className="col-span-2 rounded-lg bg-black/30 p-3 text-xs text-slate-300">采集：{res || "—"}{relayInfo && <><br />兼容推流：{relayInfo}</>}</div>
            </dl>
            <button onClick={stop} className="w-full rounded-xl border border-red-400/40 bg-red-500/10 px-4 py-3 font-semibold text-red-300 hover:bg-red-500/20">停止共享</button>
          </div>
        )}
        {phase === "ended" && <p className="text-sm text-slate-400">共享已结束，观看者会看到“已结束”提示。</p>}
      </section>
      <section className="relative overflow-hidden rounded-2xl border border-white/10 bg-black">
        <video ref={videoRef} muted playsInline className="aspect-video w-full bg-black object-contain" />
        {phase !== "live" && <div className="absolute inset-0 grid place-items-center text-slate-500">屏幕预览将显示在这里</div>}
        {phase === "live" && <span className="absolute left-3 top-3 flex items-center gap-2 rounded-full bg-red-600/90 px-3 py-1 text-xs font-semibold"><i className="h-2 w-2 animate-pulse rounded-full bg-white" /> LIVE</span>}
      </section>
    </div>
  );
}
