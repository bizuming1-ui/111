"use client";

import { useCallback, useEffect, useRef, useState } from "react";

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
  const [relayKey, setRelayKey] = useState(0);

  const boxRef = useRef<HTMLDivElement>(null);
  const videoRef = useRef<HTMLVideoElement>(null);
  const pcRef = useRef<RTCPeerConnection | null>(null);
  const idRef = useRef("");
  const timer = useRef<number | null>(null);
  const hostUp = useRef(false);
  const relayRef = useRef(relay);
  useEffect(() => {
    relayRef.current = relay;
  }, [relay]);

  const closePc = useCallback(() => {
    pcRef.current?.close();
    pcRef.current = null;
    if (timer.current) window.clearTimeout(timer.current);
  }, []);

  useEffect(() => {
    if (ended) return;
    if (!idRef.current) idRef.current = Math.random().toString(36).slice(2, 10) + Date.now().toString(36);
    const id = idRef.current;
    const send = (data: unknown) =>
      fetch(`/api/rooms/${code}/signal`, { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ role: "viewer", from: id, data }) }).catch(() => {});
    const es = new EventSource(`/api/rooms/${code}/events?role=viewer&id=${id}`);
    let pending: RTCIceCandidateInit[] = [];
    let remoteSet = false;

    const goRelay = () => {
      if (!hostUp.current) return;
      setRelay(true);
      setRelayKey((k) => k + 1);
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
      timer.current = window.setTimeout(() => {
        if (pc.connectionState !== "connected") goRelay();
      }, 9000);
      await pc.setRemoteDescription(sdp);
      remoteSet = true;
      for (const c of pending) await pc.addIceCandidate(c).catch(() => {});
      pending = [];
      const answer = await pc.createAnswer();
      await pc.setLocalDescription(answer);
      await send({ type: "answer", sdp: pc.localDescription });
    };

    es.addEventListener("hello", (e) => {
      const d = JSON.parse((e as MessageEvent).data) as { hostOnline: boolean; viewers: number };
      hostUp.current = d.hostOnline;
      setViewers(d.viewers);
      if (mode === "agent") setStatus(d.hostOnline ? "relay" : "waiting");
      else setStatus(d.hostOnline ? "connecting" : "waiting");
    });
    es.addEventListener("host-online", () => {
      hostUp.current = true;
      setStatus(mode === "agent" ? "relay" : "connecting");
    });
    es.addEventListener("host-offline", () => {
      hostUp.current = false;
      closePc();
      if (videoRef.current) videoRef.current.srcObject = null;
      if (mode !== "agent") setRelay(false);
      setStatus("waiting");
    });
    es.addEventListener("signal", (e) => {
      const { data } = JSON.parse((e as MessageEvent).data) as { data: Sig };
      if (data.type === "offer" && data.sdp) void handleOffer(data.sdp);
      else if (data.type === "ice" && data.candidate) {
        if (remoteSet && pcRef.current) void pcRef.current.addIceCandidate(data.candidate).catch(() => {});
        else pending.push(data.candidate);
      }
    });
    es.addEventListener("stats", (e) => {
      const s = JSON.parse((e as MessageEvent).data) as { viewers: number; hostOnline: boolean };
      setViewers(s.viewers);
      if (mode === "agent") {
        hostUp.current = s.hostOnline;
        setStatus((cur) => (cur === "ended" ? cur : s.hostOnline ? "relay" : "waiting"));
      }
    });
    es.addEventListener("ended", () => {
      closePc();
      es.close();
      setStatus("ended");
    });
    es.onerror = () => {
      if (es.readyState === EventSource.CLOSED) setStatus((s) => (s === "ended" ? s : "error"));
    };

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
      setMetrics((m) => {
        const prev = (stat as unknown as { last?: number }).last ?? bytes;
        (stat as unknown as { last?: number }).last = bytes;
        return { res: w ? `${w}×${h}` : m.res, fps: Math.round(fps), kbps: Math.max(0, Math.round(((bytes - prev) * 8) / 1000)), rtt: Math.round(rtt) };
      });
    }, 1000);

    return () => {
      window.clearInterval(stat);
      closePc();
      es.close();
    };
  }, [code, ended, mode, closePc]);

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
      setRelayKey((k) => k + 1);
      setStatus("relay");
    }
  };

  const label: Record<Status, string> = {
    connecting: "正在建立连接…",
    waiting: "等待主持人开始共享…",
    webrtc: "WebRTC 实时直连",
    relay: "兼容模式（服务器中转 MJPEG）",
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
        {relay && status !== "ended" && (
          // eslint-disable-next-line @next/next/no-img-element
          <img key={relayKey} src={`/api/rooms/${code}/stream?k=${relayKey}`} alt="共享屏幕" className="aspect-video w-full bg-black object-contain" />
        )}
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
      <p className="text-xs text-slate-500">默认使用 WebRTC 点对点低延迟传输；网络受限时自动切换到服务器中转的兼容模式。</p>
    </div>
  );
}
