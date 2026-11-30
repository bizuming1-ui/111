"use client";

import { useCallback, useEffect, useRef, useState } from "react";
import { startPoll } from "@/lib/poll";

const ICE: RTCConfiguration = { iceServers: [{ urls: ["stun:stun.l.google.com:19302", "stun:stun.cloudflare.com:3478"] }] };
type Status = "connecting" | "waiting" | "webrtc" | "relay" | "ended" | "error";
type Sig = { type: string; sdp?: RTCSessionDescriptionInit; candidate?: RTCIceCandidateInit };

export default function Viewer({ code, title, mode, ended }: { code: string; title: string; mode: string; ended: boolean }) {
  const [status, setStatus] = useState<Status>(ended ? "ended" : "connecting");
  const [relay, setRelay] = useState(mode === "agent");
  const [viewers, setViewers] = useState(0);
  const [metrics, setMetrics] = useState({ res: "", kbps: 0, fps: 0, rtt: 0 });
  const [muted, setMuted] = useState(true);
  const [copied, setCopied] = useState(false);

  const boxRef = useRef<HTMLDivElement>(null);
  const videoRef = useRef<HTMLVideoElement>(null);
  const imgRef = useRef<HTMLImageElement>(null);
  const pcRef = useRef<RTCPeerConnection | null>(null);
  const idRef = useRef("");
  const timer = useRef<number | null>(null);
  const hostUp = useRef(false);
  const lastBytes = useRef(0);
  if (!idRef.current) idRef.current = Math.random().toString(36).slice(2, 10) + Date.now().toString(36);

  const closePc = useCallback(() => {
    pcRef.current?.close();
    pcRef.current = null;
    if (timer.current) window.clearTimeout(timer.current);
  }, []);

  /* ---------- 信令 + WebRTC ---------- */
  useEffect(() => {
    if (ended) return;
    const id = idRef.current;
    const send = (data: unknown) =>
      fetch(`/api/rooms/${code}/signal`, { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ role: "viewer", from: id, data }) }).catch(() => {});
    let pending: RTCIceCandidateInit[] = [];
    let remoteSet = false;

    const goRelay = () => {
      if (!hostUp.current) return;
      setRelay(true);
      setStatus("relay");
    };

    const handleOffer = async (sdp: RTCSessionDescriptionInit) => {
      closePc();
      remoteSet = false;
      pending = [];
      const pc = new RTCPeerConnection(ICE);
      pcRef.current = pc;
      pc.ontrack = (e) => {
        if (videoRef.current && videoRef.current.srcObject !== e.streams[0]) {
          videoRef.current.srcObject = e.streams[0];
          void videoRef.current.play().catch(() => {});
        }
      };
      pc.onicecandidate = (e) => {
        if (e.candidate) void send({ type: "ice", candidate: e.candidate });
      };
      let dropTimer: number | null = null;
      pc.onconnectionstatechange = () => {
        if (pc.connectionState === "connected") {
          if (dropTimer) window.clearTimeout(dropTimer);
          if (timer.current) window.clearTimeout(timer.current);
          setRelay(false);
          setStatus("webrtc");
        } else if (pc.connectionState === "failed") goRelay();
        else if (pc.connectionState === "disconnected") dropTimer = window.setTimeout(goRelay, 4000);
      };
      // 公网 / 手机网络下直连常失败：6 秒内没连上就自动切到服务器中转（一定能看到画面）
      timer.current = window.setTimeout(() => {
        if (pc.connectionState !== "connected") goRelay();
      }, 6000);
      await pc.setRemoteDescription(sdp);
      remoteSet = true;
      for (const c of pending) await pc.addIceCandidate(c).catch(() => {});
      pending = [];
      const answer = await pc.createAnswer();
      await pc.setLocalDescription(answer);
      await send({ type: "answer", sdp: pc.localDescription });
    };

    const stop = startPoll(
      (after) => `/api/rooms/${code}/events?role=viewer&id=${id}&after=${after}`,
      ({ event, data }) => {
        switch (event) {
          case "hello": {
            hostUp.current = data.hostOnline;
            setViewers(data.viewers);
            setStatus(mode === "agent" ? (data.hostOnline ? "relay" : "waiting") : data.hostOnline ? "connecting" : "waiting");
            break;
          }
          case "host-online":
            hostUp.current = true;
            setStatus(mode === "agent" ? "relay" : "connecting");
            break;
          case "host-offline":
            hostUp.current = false;
            closePc();
            if (videoRef.current) videoRef.current.srcObject = null;
            if (mode !== "agent") setRelay(false);
            setStatus("waiting");
            break;
          case "signal": {
            const sig = data.data as Sig;
            if (sig.type === "offer" && sig.sdp) void handleOffer(sig.sdp);
            else if (sig.type === "ice" && sig.candidate) {
              if (remoteSet && pcRef.current) void pcRef.current.addIceCandidate(sig.candidate).catch(() => {});
              else pending.push(sig.candidate);
            }
            break;
          }
          case "stats":
            setViewers(data.viewers);
            hostUp.current = data.hostOnline;
            if (mode === "agent") setStatus((cur) => (cur === "ended" ? cur : data.hostOnline ? "relay" : "waiting"));
            break;
          case "ended":
            closePc();
            setStatus("ended");
            break;
        }
      },
      (code) => setStatus(code === 410 ? "ended" : "error")
    );

    const leave = () => navigator.sendBeacon?.(`/api/rooms/${code}/signal`, new Blob([JSON.stringify({ role: "viewer", from: id, leave: true })], { type: "application/json" }));
    window.addEventListener("pagehide", leave);

    const stat = window.setInterval(async () => {
      const pc = pcRef.current;
      if (!pc || pc.connectionState !== "connected") return;
      const rep = await pc.getStats();
      let bytes = 0, fps = 0, w = 0, h = 0, rtt = 0;
      rep.forEach((r) => {
        if (r.type === "inbound-rtp" && r.kind === "video") {
          bytes = r.bytesReceived;
          fps = r.framesPerSecond ?? 0;
          w = r.frameWidth ?? 0;
          h = r.frameHeight ?? 0;
        }
        if (r.type === "candidate-pair" && r.state === "succeeded" && r.currentRoundTripTime) rtt = r.currentRoundTripTime * 1000;
      });
      const prev = lastBytes.current || bytes;
      lastBytes.current = bytes;
      setMetrics((m) => ({ res: w ? `${w}×${h}` : m.res, fps: Math.round(fps), kbps: Math.max(0, Math.round(((bytes - prev) * 8) / 1000)), rtt: Math.round(rtt) }));
    }, 1000);

    return () => {
      window.removeEventListener("pagehide", leave);
      window.clearInterval(stat);
      closePc();
      stop();
      leave();
    };
  }, [code, ended, mode, closePc]);

  /* ---------- 兼容模式：长轮询取 JPEG 帧（穿透任何代理 / 隧道） ---------- */
  const relayOn = relay && status !== "ended" && status !== "error";
  useEffect(() => {
    if (!relayOn) return;
    const ac = new AbortController();
    let seq = 0;
    let url: string | null = null;
    void (async () => {
      let fails = 0;
      while (!ac.signal.aborted) {
        try {
          const res = await fetch(`/api/rooms/${code}/frame?id=${idRef.current}&after=${seq}`, { signal: ac.signal, cache: "no-store" });
          if (res.status === 410) {
            setStatus("ended");
            return;
          }
          if (res.status === 200) {
            const next = Number(res.headers.get("x-seq")) || seq + 1;
            const blob = await res.blob();
            const prev = url;
            url = URL.createObjectURL(blob);
            if (imgRef.current) imgRef.current.src = url;
            if (prev) URL.revokeObjectURL(prev);
            seq = next;
            fails = 0;
          } else if (res.status === 204) {
            seq = Math.min(seq, Number(res.headers.get("x-seq")) || seq); // 服务重启后帧序号归零
          } else throw new Error(String(res.status));
        } catch {
          if (ac.signal.aborted) return;
          await new Promise((r) => setTimeout(r, Math.min(500 * ++fails, 5000)));
        }
      }
    })();
    return () => {
      ac.abort();
      if (url) URL.revokeObjectURL(url);
    };
  }, [relayOn, code]);

  const fullscreen = () => {
    const el = boxRef.current;
    if (!el) return;
    if (document.fullscreenElement) void document.exitFullscreen();
    else void el.requestFullscreen?.();
  };
  const copy = async () => {
    try {
      await navigator.clipboard.writeText(location.href);
    } catch {
      /* ignore */
    }
    setCopied(true);
    setTimeout(() => setCopied(false), 1500);
  };
  const toggleRelay = () => {
    if (relay && mode !== "agent") {
      setRelay(false);
      setStatus(pcRef.current?.connectionState === "connected" ? "webrtc" : "connecting");
    } else {
      setRelay(true);
      setStatus("relay");
    }
  };

  const label: Record<Status, string> = {
    connecting: "正在建立连接…",
    waiting: "等待主持人开始共享…",
    webrtc: "WebRTC 实时直连",
    relay: "兼容模式（服务器中转）",
    ended: "共享已结束",
    error: "无法连接到该房间",
  };
  const live = status === "webrtc" || status === "relay";

  return (
    <div className="mx-auto flex min-h-screen w-full max-w-6xl flex-col gap-4 px-4 py-6">
      <header className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <a href="/" className="text-xs text-slate-500 hover:text-cyan-300">← ScreenBeam</a>
          <h1 className="text-xl font-semibold">{title}</h1>
        </div>
        <div className="flex items-center gap-2 text-sm">
          <span className="rounded-full bg-white/10 px-3 py-1">👁 {viewers} 人在看</span>
          <button onClick={copy} className="rounded-lg border border-white/15 px-3 py-1.5 hover:bg-white/10">{copied ? "已复制 ✓" : "复制链接"}</button>
        </div>
      </header>

      <div ref={boxRef} className="relative overflow-hidden rounded-2xl border border-white/10 bg-black">
        <video ref={videoRef} muted={muted} playsInline autoPlay className={`aspect-video w-full bg-black object-contain ${relay ? "hidden" : ""}`} />
        {/* eslint-disable-next-line @next/next/no-img-element */}
        <img ref={imgRef} alt="共享屏幕" className={`aspect-video w-full bg-black object-contain ${relayOn ? "" : "hidden"}`} />
        {!live && (
          <div className="absolute inset-0 grid place-items-center bg-black/70 text-center">
            <div>
              <div className="mx-auto mb-3 h-8 w-8 animate-spin rounded-full border-2 border-cyan-400 border-t-transparent" style={{ display: status === "ended" || status === "error" ? "none" : "block" }} />
              <p className="text-lg text-slate-200">{label[status]}</p>
              {status === "ended" && <a href="/share" className="mt-3 inline-block rounded-lg bg-cyan-400 px-4 py-2 text-sm font-semibold text-slate-950">我也要共享</a>}
            </div>
          </div>
        )}
        {live && (
          <div className="absolute inset-x-0 bottom-0 flex items-center justify-between gap-2 bg-gradient-to-t from-black/80 to-transparent p-3 text-xs">
            <span className="rounded-full bg-black/60 px-3 py-1 text-slate-200">
              <i className="mr-1.5 inline-block h-2 w-2 rounded-full bg-emerald-400" />
              {label[status]}
              {status === "webrtc" && metrics.res && ` · ${metrics.res} · ${metrics.fps}fps · ${metrics.kbps} kbps · RTT ${metrics.rtt}ms`}
            </span>
            <span className="flex gap-2">
              {!relay && <button onClick={() => { setMuted((m) => !m); if (videoRef.current) videoRef.current.muted = !muted; }} className="rounded-lg bg-black/60 px-3 py-1.5 hover:bg-black/80">{muted ? "🔇 开启声音" : "🔊 静音"}</button>}
              {mode !== "agent" && <button onClick={toggleRelay} className="rounded-lg bg-black/60 px-3 py-1.5 hover:bg-black/80">{relay ? "切回直连" : "兼容模式"}</button>}
              <button onClick={fullscreen} className="rounded-lg bg-black/60 px-3 py-1.5 hover:bg-black/80">⛶ 全屏</button>
            </span>
          </div>
        )}
      </div>
      <p className="text-xs text-slate-500">默认使用 WebRTC 点对点低延迟传输；6 秒内无法直连会自动切换到服务器中转的兼容模式。</p>
    </div>
  );
}
