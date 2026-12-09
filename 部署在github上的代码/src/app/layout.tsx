import type { Metadata } from "next";
import type { ReactNode } from "react";
import "./globals.css";

export const metadata: Metadata = {
  title: "MineKaggle · 浏览器 Kaggle 模拟器 + 加载器修复",
  description: "在浏览器里运行完整的 Kaggle 单元 (Pyodide), 并修复 v13 加载器的 OSError: cannot obtain mc。",
};

export default function RootLayout({ children }: { children: ReactNode }) {
  return (
    <html lang="zh-CN">
      <body className="bg-slate-950 text-slate-100 antialiased">{children}</body>
    </html>
  );
}
