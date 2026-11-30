import Link from "next/link";
import JoinBox from "@/components/JoinBox";
import TunnelBadge from "@/components/TunnelBadge";

const stack = [
  ["TypeScript / Next.js", "WebRTC 信令（SSE + POST）、主持人控制台、观看页、MJPEG 扇出、PowerShell 解释器"],
  ["Python", "agent/agent.py：原生桌面采集代理（mss + Pillow），生成网址并推流"],
  ["C", "native/framediff.c：瓦片级帧差分，跳过静止画面并输出脏矩形"],
  ["C++", "native/qos.cpp：AIMD 自适应码率 / 帧率 / 缩放控制器"],
  ["Rust", "probe/：零依赖 MJPEG 探针，测量 FPS、吞吐与首帧延迟"],
  ["PowerShell 7 + C#", "agent/screenbeam-agent.ps1：粘贴即用的本机控制代理（SendInput / UI Automation / Chrome DevTools），由 DeepSeek 规划动作"],
  ["C（输入注入）", "native/inputsim.c：Windows SendInput 鼠标键盘 / 窗口枚举，供 Python 备用代理 agent/control.py 调用"],
];

export default function Home() {
  return (
    <main className="mx-auto max-w-6xl px-5 py-14">
      <nav className="mb-16 flex items-center justify-between">
        <div className="flex items-center gap-2 text-lg font-semibold"><span className="grid h-8 w-8 place-items-center rounded-lg bg-gradient-to-br from-cyan-400 to-blue-600 text-slate-950">◉</span> ScreenBeam</div>
        <div className="flex items-center gap-5">
          <Link href="/control" className="text-sm text-cyan-300 hover:text-cyan-200">AI 控制电脑 →</Link>
          <Link href="/powershell" className="text-sm text-slate-300 hover:text-cyan-300">PowerShell 7.7.0 模拟器 →</Link>
        </div>
      </nav>

      <section className="grid items-center gap-10 lg:grid-cols-[1.2fr_1fr]">
        <div>
          <p className="mb-3 inline-block rounded-full border border-cyan-400/30 bg-cyan-400/10 px-3 py-1 text-xs text-cyan-300">WebRTC 直连 · 自动降级 · 无需安装</p>
          <h1 className="text-4xl font-bold leading-tight sm:text-5xl">共享你的屏幕，<br />发一个网址，对方<span className="bg-gradient-to-r from-cyan-300 to-blue-400 bg-clip-text text-transparent">实时看到</span></h1>
          <p className="mt-5 max-w-xl text-slate-400">点击开始 → 选择窗口或整个屏幕 → 得到形如 <code className="rounded bg-white/10 px-1.5 py-0.5 text-cyan-200">/v/k7m2x9qa4p</code> 的网址。观看者打开即看，默认 WebRTC 低延迟，网络受限时自动切换服务器中转；分享网址自动走公网通道，对方无需任何令牌即可打开。</p>
          <div className="mt-8 flex flex-wrap gap-3">
            <Link href="/share" className="rounded-xl bg-gradient-to-r from-cyan-400 to-blue-500 px-6 py-3 font-semibold text-slate-950 shadow-lg shadow-cyan-500/25 hover:brightness-110">开始共享屏幕</Link>
            <Link href="/control" className="rounded-xl border border-cyan-400/40 bg-cyan-400/10 px-6 py-3 font-semibold text-cyan-200 hover:bg-cyan-400/20">AI 控制我的电脑</Link>
            <Link href="/powershell" className="rounded-xl border border-white/20 px-6 py-3 font-semibold hover:bg-white/10">打开 PowerShell 模拟器</Link>
          </div>
          <div className="mt-8 max-w-xl"><TunnelBadge /></div>
          <div className="mt-4 max-w-md rounded-xl border border-white/10 bg-white/[0.03] p-4">
            <p className="mb-2 text-sm text-slate-300">已有分享网址？</p>
            <JoinBox />
          </div>
        </div>
        <div className="rounded-2xl border border-white/10 bg-gradient-to-b from-white/[0.06] to-white/[0.02] p-6">
          <h2 className="mb-4 text-sm font-semibold uppercase tracking-wider text-slate-400">多语言协同架构</h2>
          <ul className="space-y-3">
            {stack.map(([k, v]) => (
              <li key={k} className="rounded-lg border border-white/5 bg-black/20 p-3">
                <div className="text-sm font-semibold text-cyan-300">{k}</div>
                <div className="text-xs text-slate-400">{v}</div>
              </li>
            ))}
          </ul>
        </div>
      </section>

      <section className="mt-16 grid gap-4 sm:grid-cols-2 lg:grid-cols-4">
        {[
          ["低延迟直连", "浏览器采集 + WebRTC 点对点；主持人可实时切换 1.5–10 Mbps 画质，文字内容使用 detail 提示保持清晰。"],
          ["自动降级中转", "6 秒内未能直连、或连接失败时，观看者自动切到 HTTP 长轮询中转（穿透任何代理 / 隧道）；静止画面自动跳帧，AIMD 自适应帧率与画质。"],
          ["原生采集代理", "运行 agent/agent.py 即可共享整台电脑桌面（不受浏览器限制），C/C++ 扩展负责差分与码率控制。"],
          ["DeepSeek 控制电脑", "说一句话，AI 规划 → 你放行 → 本机 PowerShell 7 代理执行（命令 / 窗口 / 鼠标键盘 / 浏览器）→ 回传结果继续。危险操作必须你点允许。"],
        ].map(([t, d]) => (
          <div key={t} className="rounded-xl border border-white/10 bg-white/[0.03] p-5">
            <h3 className="mb-1 font-semibold">{t}</h3>
            <p className="text-sm text-slate-400">{d}</p>
          </div>
        ))}
      </section>
    </main>
  );
}
