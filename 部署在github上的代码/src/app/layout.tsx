import type { Metadata } from "next";
import type { ReactNode } from "react";
import "./globals.css";

export const metadata: Metadata = {
  title: "MineKaggle 浏览器模拟器 · v14 Helios",
  description: "在浏览器里粘贴并运行完整的 Kaggle 代码单元格: MineKaggle v14 Helios (Python + C + JavaScript + Rust + TypeScript)。",
};

export default function RootLayout({ children }: { children: ReactNode }) {
  return (
    <html lang="zh-CN">
      <body className="bg-[#0b0f14] text-slate-200 antialiased">{children}</body>
    </html>
  );
}
