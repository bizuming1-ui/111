import { useState } from 'react';
import Simulator from './sim/Simulator';
import ForgeLab from './lab/ForgeLab';
import Analysis from './Analysis';

const TABS = [
  { id: 'sim', label: 'Kaggle 浏览器模拟器', icon: '▶' },
  { id: 'lab', label: 'Forge 实验室', icon: '⚙' },
  { id: 'doc', label: 'v15 解析与部署', icon: '📄' },
] as const;

export default function App() {
  const [tab, setTab] = useState<(typeof TABS)[number]['id']>('sim');
  return (
    <div className="min-h-screen bg-[radial-gradient(ellipse_at_top,#0f2a24_0%,#09090b_55%)] text-zinc-100">
      <header className="border-b border-white/10 bg-black/30 backdrop-blur">
        <div className="mx-auto flex max-w-[1700px] flex-wrap items-center gap-4 px-4 py-3">
          <div>
            <h1 className="text-lg font-bold tracking-tight">
              MineKaggle <span className="text-emerald-400">v15 Helios II</span>
            </h1>
            <p className="text-xs text-zinc-500">浏览器 Kaggle 模拟器 · C / Rust / JS 三语言光照烘焙 · 深度优化,而不是更大</p>
          </div>
          <nav className="ml-auto flex gap-1 rounded-xl border border-white/10 bg-white/5 p-1">
            {TABS.map((t) => (
              <button
                key={t.id}
                onClick={() => setTab(t.id)}
                className={'rounded-lg px-3 py-1.5 text-sm transition ' + (tab === t.id ? 'bg-emerald-500 font-semibold text-emerald-950' : 'text-zinc-300 hover:bg-white/10')}
              >
                <span className="mr-1">{t.icon}</span>
                {t.label}
              </button>
            ))}
          </nav>
        </div>
      </header>
      <main className="mx-auto max-w-[1700px] px-4 py-4">
        {/* the simulator stays mounted so a running notebook is never lost when switching tabs */}
        <div className={tab === 'sim' ? '' : 'hidden'}><Simulator /></div>
        {tab === 'lab' && <ForgeLab />}
        {tab === 'doc' && <Analysis />}
      </main>
    </div>
  );
}
