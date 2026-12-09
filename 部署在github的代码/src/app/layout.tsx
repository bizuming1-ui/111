import type { Metadata } from "next";
import type { ReactNode } from "react";
import "./globals.css";

export const metadata: Metadata = {
  title: "MineKaggle v12 · 浏览器 Kaggle 模拟器",
  description: "在浏览器里粘贴并运行完整的 Kaggle 代码 (Pyodide) · v12 Aether 加载器 · GitHub 材质包",
};

export default function RootLayout({ children }: { children: ReactNode }) {
  return (
    <html lang="zh-CN">
      <body className="bg-slate-950 text-slate-100 antialiased">{children}</body>
    </html>
  );
}
