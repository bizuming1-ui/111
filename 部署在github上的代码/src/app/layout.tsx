import type { Metadata } from "next";
import type { ReactNode } from "react";
import "./globals.css";

export const metadata: Metadata = {
  title: "MineKaggle v15 Meridian · 浏览器 Kaggle 模拟器",
  description: "把完整的 Kaggle 单元代码粘贴进来，在浏览器里用 Python (Pyodide / WebAssembly) 运行；MineKaggle v15 Meridian 游戏直接显示。",
};

export default function RootLayout({ children }: { children: ReactNode }) {
  return (
    <html lang="zh-CN">
      <body className="bg-[#0b0f14] text-slate-200 antialiased">{children}</body>
    </html>
  );
}
