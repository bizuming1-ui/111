import type { Metadata, Viewport } from "next";
import type { ReactNode } from "react";
import "./globals.css";

export const metadata: Metadata = {
  title: "ScreenBeam · 一键共享屏幕，生成网址实时观看",
  description: "WebRTC 低延迟屏幕共享 + 兼容模式中转 + 原生采集代理；内置 PowerShell 7.7.0 浏览器模拟器；接入 DeepSeek，AI 经本机代理安全地控制你的电脑。",
};
export const viewport: Viewport = { themeColor: "#070b14" };

export default function RootLayout({ children }: { children: ReactNode }) {
  return (
    <html lang="zh-CN">
      <body className="text-slate-100 antialiased">{children}</body>
    </html>
  );
}
