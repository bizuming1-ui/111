import QRCode from "qrcode";
import { useEffect, useState } from "react";

export function QrView({ text, size = 220 }: { text: string; size?: number }) {
  const [svg, setSvg] = useState("");
  useEffect(() => {
    let on = true;
    QRCode.toString(text, { type: "svg", margin: 1, errorCorrectionLevel: "M", color: { dark: "#0b1220", light: "#ffffff" } }).then((s) => on && setSvg(s));
    return () => {
      on = false;
    };
  }, [text]);
  return (
    <div
      className="rounded-2xl bg-white p-1.5 shadow-lg shadow-emerald-500/10 [&>svg]:block [&>svg]:h-full [&>svg]:w-full"
      style={{ width: size, height: size }}
      role="img"
      aria-label="配对二维码"
      dangerouslySetInnerHTML={{ __html: svg }}
    />
  );
}
