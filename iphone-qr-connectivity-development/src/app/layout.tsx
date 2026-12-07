import type { Metadata, Viewport } from "next";
import type { ReactNode } from "react";
import "./globals.css";

export const metadata: Metadata = {
  title: "PairLink · 扫码对连",
  description: "用 iPhone 相机扫一扫二维码，两台手机即刻建立端到端加密的点对点连接，传消息、传文件。",
  referrer: "no-referrer",
  robots: { index: false, follow: false },
  appleWebApp: { capable: true, title: "PairLink", statusBarStyle: "black-translucent" },
  formatDetection: { telephone: false },
};

export const viewport: Viewport = {
  width: "device-width",
  initialScale: 1,
  viewportFit: "cover",
  themeColor: "#050816",
};

export default function RootLayout({ children }: { children: ReactNode }) {
  return (
    <html lang="zh-CN">
      <body className="bg-[#050816] text-slate-100 antialiased">{children}</body>
    </html>
  );
}
