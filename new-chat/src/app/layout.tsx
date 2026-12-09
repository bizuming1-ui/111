import type { Metadata } from "next";
import type { ReactNode } from "react";
import Link from "next/link";
import "./globals.css";

export const metadata: Metadata = {
  title: "MineKaggle Lab · v12 Prism",
  description: "MineKaggle v12 深度解析、GitHub 资源包、以及可在浏览器里运行完整 Kaggle 代码的模拟器。",
};

const links = [
  { href: "/", label: "总览 · 深度解析" },
  { href: "/simulator", label: "浏览器模拟器" },
  { href: "/publish", label: "发布到 GitHub" },
];

export default function RootLayout({ children }: { children: ReactNode }) {
  return (
    <html lang="zh-CN">
      <body className="min-h-screen bg-[#0b1017] text-slate-200 antialiased">
        <header className="sticky top-0 z-30 border-b border-white/10 bg-[#0b1017]/90 backdrop-blur">
          <nav className="mx-auto flex max-w-6xl items-center gap-6 px-5 py-3">
            <Link href="/" className="text-lg font-bold tracking-tight text-white">
              MINE<span className="text-emerald-400">KAGGLE</span>
              <span className="ml-2 rounded bg-emerald-400/15 px-1.5 py-0.5 align-middle text-[11px] font-semibold text-emerald-300">v12 Prism</span>
            </Link>
            <div className="ml-auto flex gap-1 text-sm">
              {links.map((l) => (
                <Link key={l.href} href={l.href} className="rounded-md px-3 py-1.5 text-slate-300 transition hover:bg-white/10 hover:text-white">
                  {l.label}
                </Link>
              ))}
            </div>
          </nav>
        </header>
        {children}
        <footer className="mx-auto max-w-6xl px-5 py-10 text-xs text-slate-500">
          MineKaggle Lab · 原版 v11 保存在 legacy/mc_v11,v12 只增不改,任何失败都回退到 v11 的行为。
        </footer>
      </body>
    </html>
  );
}
