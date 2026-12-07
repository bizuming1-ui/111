import { useMemo, useRef, useState } from "react";
import { DEFAULT_PUBLIC, iceServers, publicBase, saveSettings, type Settings } from "../lib/config";
import { PairLink, parseJoin, type JoinInfo } from "../lib/peer";
import { NtfyRelay, DEFAULT_RELAY } from "../lib/relay";
import { copyText, usePeer } from "../lib/usePeer";
import { Center, Dot, PairScreen } from "./PairScreen";

export function RealDevice({ settings, onSettings, joinFromQr }: { settings: Settings; onSettings: (s: Settings) => void; joinFromQr: JoinInfo | null }) {
  const [host, setHost] = useState<PairLink | null>(null);
  const [guest, setGuest] = useState<PairLink | null>(null);
  const [paste, setPaste] = useState("");
  const [pasteErr, setPasteErr] = useState("");
  const started = useRef(false);
  const base = useMemo(() => publicBase(settings), [settings]);

  const mk = (role: "host" | "guest", relayUrl: string) =>
    new PairLink(role, {
      relay: new NtfyRelay(relayUrl),
      ice: iceServers(settings),
      baseUrl: base.url,
      relayUrl,
      rtc: "real",
    });

  const startHost = () => {
    host?.close(false);
    const p = mk("host", settings.relayUrl);
    setHost(p);
    void p.startHost();
  };

  const startGuest = (join: JoinInfo) => {
    guest?.close(false);
    const p = mk("guest", join.relayUrl ?? settings.relayUrl);
    setGuest(p);
    void p.startGuest(join);
  };

  // Opened by scanning a QR with the system camera: connect immediately (once) and scrub the secret from the address bar.
  if (joinFromQr && !started.current) {
    started.current = true;
    queueMicrotask(() => {
      startGuest(joinFromQr);
      history.replaceState(null, "", location.pathname + location.search);
    });
  }

  const gs = usePeer(guest);
  const hs = usePeer(host);

  if (joinFromQr || guest) {
    return (
      <div className="mx-auto max-w-md">
        <Header title="📲 正在连接到对方" sub="你扫描了对方的二维码，本页会自动完成配对。请保持屏幕常亮。" />
        <Card>
          <PairScreen
            peer={guest}
            testFile={false}
            hint="信令经加密中继交换，随后切到手机之间的点对点通道。通常 3–8 秒。"
            restartLabel="返回"
            onRestart={() => {
              setGuest(null);
              location.hash = "";
              location.reload();
            }}
            idle={
              <Center>
                <p className="text-sm text-slate-300">准备中…</p>
              </Center>
            }
          />
        </Card>
        {gs?.phase === "failed" && <p className="mt-3 text-center text-xs text-slate-500">提示：二维码是一次性的。失败后请让对方点「重新生成二维码」，再扫一次。</p>}
      </div>
    );
  }

  return (
    <div className="mx-auto grid max-w-5xl gap-6 lg:grid-cols-2">
      <div className="space-y-5">
        <Header title="📱 真机连接" sub="两台手机各自打开本页：A 出码，B 用系统相机扫码。无需安装 App。" />
        <DeployBanner base={base} />
        <Card>
          {host ? (
            <PairScreen peer={host} onRestart={startHost} restartLabel="重新生成二维码" idle={null} testFile={false} />
          ) : (
            <Center>
              <div className="text-4xl">🔗</div>
              <h3 className="text-lg font-semibold text-white">我是 A：显示二维码</h3>
              <p className="text-xs leading-relaxed text-slate-400">点击后生成一次性二维码。对方用 iPhone 自带相机扫描，点开链接即可。</p>
              <button className="rounded-full bg-emerald-500 px-6 py-2.5 text-sm font-semibold text-slate-950 active:bg-emerald-400" onClick={startHost}>
                生成二维码
              </button>
            </Center>
          )}
        </Card>
        {hs?.joinUrl && hs.phase === "waiting" && <p className="break-all rounded-xl bg-slate-900 p-3 font-mono text-[11px] text-slate-500">{hs.joinUrl.replace(/#j=([^.]{4})[^&]*/, "#j=$1…（密钥已隐藏）")}</p>}
      </div>

      <div className="space-y-5">
        <Card pad>
          <h3 className="mb-1 text-sm font-semibold text-white">我是 B：扫码加入</h3>
          <p className="mb-3 text-xs leading-relaxed text-slate-400">在 iPhone 上直接打开「相机」对准 A 的二维码，点击弹出的链接，Safari 会自动打开并完成连接——不需要先打开本页。</p>
          <p className="mb-2 text-[11px] text-slate-500">相机打不开链接？把 A 的邀请链接粘贴到这里：</p>
          <div className="flex gap-2">
            <input
              className="min-w-0 flex-1 rounded-xl bg-slate-800 px-3 py-2 text-xs text-white outline-none placeholder:text-slate-600 focus:ring-1 focus:ring-emerald-400"
              placeholder="https://…/#j=…"
              value={paste}
              onChange={(e) => setPaste(e.target.value)}
            />
            <button
              className="rounded-xl bg-slate-700 px-3 text-xs font-semibold text-white active:bg-slate-600"
              onClick={() => {
                const j = parseJoin(paste.trim());
                if (!j) return setPasteErr("链接无效：需要包含 #j=… 的邀请链接");
                setPasteErr("");
                startGuest(j);
              }}
            >
              连接
            </button>
          </div>
          {pasteErr && <p className="mt-1 text-xs text-rose-300">{pasteErr}</p>}
        </Card>
        <SettingsPanel settings={settings} onChange={onSettings} />
      </div>
    </div>
  );
}

function DeployBanner({ base }: { base: ReturnType<typeof publicBase> }) {
  if (base.source === "fallback")
    return (
      <div className="rounded-2xl border border-amber-400/30 bg-amber-400/10 p-3.5 text-xs leading-relaxed text-amber-100">
        <b>⚠ 你正在预览/本地环境，不是 GitHub Pages。</b>
        <br />
        手机无法打开预览域名（会显示 “Preview Unavailable”）。二维码已改为指向 <span className="font-mono">{base.url}</span>，该地址在你部署到 GitHub Pages 之后才能打开 → 请先看「部署教程」。
      </div>
    );
  return (
    <div className="flex items-center gap-2 rounded-2xl border border-emerald-400/20 bg-emerald-400/5 p-3 text-xs text-emerald-100">
      <Dot ok /> 二维码将指向 <span className="truncate font-mono">{base.url}</span>
    </div>
  );
}

export function SettingsPanel({ settings, onChange }: { settings: Settings; onChange: (s: Settings) => void }) {
  const [open, setOpen] = useState(false);
  const [copied, setCopied] = useState(false);
  const set = (p: Partial<Settings>) => {
    const next = { ...settings, ...p };
    saveSettings(next);
    onChange(next);
  };
  const field = (label: string, key: keyof Settings, ph: string) => (
    <label className="block text-[11px] text-slate-400">
      {label}
      <input
        className="mt-1 w-full rounded-lg bg-slate-800 px-2.5 py-1.5 font-mono text-xs text-white outline-none placeholder:text-slate-600 focus:ring-1 focus:ring-emerald-400"
        value={settings[key]}
        placeholder={ph}
        onChange={(e) => set({ [key]: e.target.value.trim() })}
      />
    </label>
  );
  return (
    <Card pad>
      <button className="flex w-full items-center justify-between text-sm font-semibold text-white" onClick={() => setOpen(!open)}>
        ⚙ 高级设置 <span className="text-slate-500">{open ? "−" : "+"}</span>
      </button>
      {open && (
        <div className="mt-3 space-y-3">
          {field("公开地址（二维码指向，留空=自动）", "publicUrl", DEFAULT_PUBLIC)}
          {field("信令中继（ntfy 兼容服务）", "relayUrl", DEFAULT_RELAY)}
          {field("TURN 地址（可选，逗号分隔，如 turn:host:3478）", "turnUrl", "turn:turn.example.com:3478")}
          <div className="grid grid-cols-2 gap-2">
            {field("TURN 用户名", "turnUser", "")}
            {field("TURN 密码", "turnCred", "")}
          </div>
          <button
            className="rounded-lg bg-slate-800 px-3 py-1.5 text-xs text-slate-300"
            onClick={async () => {
              setCopied(await copyText(JSON.stringify({ ...settings, turnCred: "***" })));
              setTimeout(() => setCopied(false), 1200);
            }}
          >
            {copied ? "已复制" : "复制当前配置（排错用）"}
          </button>
        </div>
      )}
    </Card>
  );
}

function Header({ title, sub }: { title: string; sub: string }) {
  return (
    <div className="mb-4">
      <h2 className="text-xl font-bold text-white">{title}</h2>
      <p className="mt-1 text-sm text-slate-400">{sub}</p>
    </div>
  );
}

function Card({ children, pad }: { children: React.ReactNode; pad?: boolean }) {
  return <div className={`overflow-hidden rounded-3xl border border-white/5 bg-slate-900/80 shadow-xl shadow-black/30 ${pad ? "p-4" : ""}`}>{children}</div>;
}
