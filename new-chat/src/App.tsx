import { useState } from "react";
import { CoreLab } from "./components/CoreLab";
import { Doctor } from "./components/Doctor";
import { RealDevice } from "./components/RealDevice";
import { Simulator } from "./components/Simulator";
import { Tutorial } from "./components/Tutorial";
import { loadSettings, publicBase } from "./lib/config";
import { parseJoin } from "./lib/peer";

// Read the invite BEFORE anything can touch the URL: opening the site by scanning a QR lands here with #j=<id>.<k>
const INITIAL_JOIN = parseJoin(location.hash);

type Tab = "sim" | "real" | "doctor" | "core" | "guide";
const TABS: [Tab, string, string][] = [
  ["sim", "🧪", "模拟器"],
  ["real", "📱", "真机连接"],
  ["doctor", "🩺", "诊断"],
  ["core", "🧬", "内核实验室"],
  ["guide", "🚀", "部署教程"],
];

export default function App() {
  const [tab, setTab] = useState<Tab>(INITIAL_JOIN ? "real" : window.innerWidth < 900 ? "real" : "sim");
  const [settings, setSettings] = useState(loadSettings);
  const base = publicBase(settings);

  return (
    <div className="min-h-screen bg-[radial-gradient(1200px_600px_at_20%_-10%,rgba(16,185,129,0.12),transparent),radial-gradient(900px_500px_at_100%_0%,rgba(56,189,248,0.10),transparent)] bg-slate-950 pb-10 text-slate-200">
      <header className="sticky top-0 z-30 border-b border-white/5 bg-slate-950/80 backdrop-blur">
        <div className="mx-auto flex max-w-[1400px] flex-wrap items-center gap-x-6 gap-y-2 px-4 py-3">
          <div className="flex items-center gap-2.5">
            <span className="flex h-8 w-8 items-center justify-center rounded-xl bg-gradient-to-br from-emerald-400 to-sky-400 text-base text-slate-950">⇄</span>
            <div className="leading-tight">
              <div className="text-sm font-bold text-white">PairLink 浏览器模拟器</div>
              <div className="text-[10px] text-slate-500">iPhone 扫码对连 · Rust · C · Python · TypeScript</div>
            </div>
          </div>
          <nav className="-mx-1 flex min-w-0 flex-1 gap-1 overflow-x-auto px-1">
            {TABS.map(([id, ic, label]) => (
              <button
                key={id}
                onClick={() => setTab(id)}
                className={`flex shrink-0 items-center gap-1.5 rounded-xl px-3 py-1.5 text-sm transition ${tab === id ? "bg-slate-800 text-white" : "text-slate-400 hover:bg-slate-900 hover:text-slate-200"}`}
              >
                <span>{ic}</span>
                {label}
              </button>
            ))}
          </nav>
          <span
            className={`hidden shrink-0 items-center gap-1.5 rounded-full px-3 py-1 text-[11px] sm:flex ${base.source === "fallback" ? "bg-amber-400/10 text-amber-300" : "bg-emerald-400/10 text-emerald-300"}`}
            title={base.url}
          >
            <span className="h-1.5 w-1.5 rounded-full bg-current" />
            {base.source === "fallback" ? "预览环境 · 手机打不开" : "已公开部署"}
          </span>
        </div>
      </header>

      <main className="mx-auto max-w-[1400px] px-4 pt-6">
        <div className={tab === "sim" ? "" : "hidden"}>
          <Simulator settings={settings} />
        </div>
        <div className={tab === "real" ? "" : "hidden"}>
          <RealDevice settings={settings} onSettings={setSettings} joinFromQr={INITIAL_JOIN} />
        </div>
        {tab === "doctor" && <Doctor settings={settings} />}
        {tab === "core" && <CoreLab />}
        {tab === "guide" && <Tutorial />}
      </main>
    </div>
  );
}
