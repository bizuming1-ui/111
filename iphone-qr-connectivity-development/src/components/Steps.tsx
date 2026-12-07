import type { Phase } from "@/lib/peer";
import { Card } from "./Shell";

const STEPS = [
  { title: "二维码已被认领", hint: "一次性会话，只允许一台设备加入" },
  { title: "交换加密信令", hint: "SDP/ICE 用二维码里的密钥加密，服务器只看到密文" },
  { title: "建立点对点通道", hint: "WebRTC 数据通道（DTLS）直连两台手机" },
  { title: "密钥握手与验证", hint: "ECDH P-256 + 二维码密钥确认，并生成安全码" },
];

function activeIndex(phase: Phase): number {
  switch (phase) {
    case "creating":
      return 0;
    case "claimed":
      return 1;
    case "connecting":
      return 2;
    case "handshake":
      return 3;
    default:
      return 4;
  }
}

export function Steps({ phase, peer }: { phase: Phase; peer?: string | null }) {
  const active = activeIndex(phase);
  return (
    <Card>
      <p className="mb-4 text-sm text-slate-300">{peer ? `正在与 ${peer} 建立安全连接…` : "正在建立安全连接…"}</p>
      <ol className="space-y-3">
        {STEPS.map((s, i) => {
          const done = i < active;
          const cur = i === active;
          return (
            <li key={s.title} className="flex gap-3">
              <span
                className={`mt-0.5 grid h-6 w-6 shrink-0 place-items-center rounded-full text-xs font-semibold ${
                  done ? "bg-emerald-400 text-emerald-950" : cur ? "animate-pulse bg-sky-400 text-sky-950" : "bg-white/10 text-slate-400"
                }`}
              >
                {done ? "✓" : i + 1}
              </span>
              <div>
                <p className={`text-sm font-medium ${done || cur ? "text-white" : "text-slate-500"}`}>{s.title}</p>
                <p className="text-xs text-slate-400">{s.hint}</p>
              </div>
            </li>
          );
        })}
      </ol>
    </Card>
  );
}
