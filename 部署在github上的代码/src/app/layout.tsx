import type { Metadata } from "next";
import type { ReactNode } from "react";
import "./globals.css";

export const metadata: Metadata = {
  title: "MineKaggle v17 Lumen · 浏览器 Kaggle 模拟器",
  description: "粘贴完整的 Kaggle 代码，在浏览器里用 Pyodide 直接运行 MineKaggle v17 Lumen，并打开生成的游戏页面。",
};

export default function RootLayout({ children }: { children: ReactNode }) {
  return (
    <html lang="zh-CN">
      <body className="bg-zinc-950 text-zinc-100 antialiased">{children}</body>
    </html>
  );
}
