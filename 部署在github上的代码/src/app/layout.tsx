import type { Metadata } from "next";
import type { ReactNode } from "react";
import "./globals.css";

export const metadata: Metadata = {
  title: "MineKaggle v14 Helios · 浏览器 Kaggle 模拟器",
  description: "粘贴完整的 Kaggle 单元代码，在浏览器里用 Pyodide 直接运行 MineKaggle v14（Forge C/Rust 光照烘焙 + Helios 着色器）。",
};

export default function RootLayout({ children }: { children: ReactNode }) {
  return (
    <html lang="zh-CN">
      <body className="bg-[#0b0f14] text-slate-200 antialiased">{children}</body>
    </html>
  );
}
