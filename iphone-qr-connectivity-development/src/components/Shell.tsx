import type { ReactNode } from "react";

export function Logo({ className = "h-9 w-9" }: { className?: string }) {
  return (
    <svg viewBox="0 0 48 48" className={className} aria-hidden>
      <defs>
        <linearGradient id="pl-g" x1="0" y1="0" x2="1" y2="1">
          <stop offset="0" stopColor="#38bdf8" />
          <stop offset="1" stopColor="#a78bfa" />
        </linearGradient>
      </defs>
      <rect x="3" y="7" width="16" height="30" rx="4" fill="none" stroke="url(#pl-g)" strokeWidth="3" />
      <rect x="29" y="11" width="16" height="30" rx="4" fill="none" stroke="url(#pl-g)" strokeWidth="3" />
      <path d="M20 22h8M25 18l4 4-4 4" fill="none" stroke="url(#pl-g)" strokeWidth="3" strokeLinecap="round" strokeLinejoin="round" />
    </svg>
  );
}

export function Shell({ children }: { children: ReactNode }) {
  return (
    <main className="flex min-h-dvh justify-center px-4 pb-[max(1.25rem,env(safe-area-inset-bottom))] pt-[max(1.25rem,env(safe-area-inset-top))]">
      <div className="flex w-full max-w-md flex-col gap-4">
        <header className="flex items-center gap-3">
          <Logo />
          <div className="leading-tight">
            <h1 className="text-lg font-semibold tracking-tight text-white">PairLink</h1>
            <p className="text-xs text-slate-400">扫码对连 · iPhone ⇄ iPhone · 端到端加密</p>
          </div>
        </header>
        {children}
      </div>
    </main>
  );
}

export function Card({ children, className = "" }: { children: ReactNode; className?: string }) {
  return <section className={`rounded-3xl border border-white/10 bg-white/[0.06] p-5 shadow-2xl backdrop-blur ${className}`}>{children}</section>;
}
