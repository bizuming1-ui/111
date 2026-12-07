"use client";

import QRCode from "qrcode";
import { useEffect, useState } from "react";

/** Renders `value` as an SVG QR code entirely client-side (the URL fragment never leaves the browser). */
export function QrCode({ value }: { value: string }) {
  const [svg, setSvg] = useState("");

  useEffect(() => {
    let live = true;
    QRCode.toString(value, { type: "svg", margin: 1, errorCorrectionLevel: "M", color: { dark: "#0b1020", light: "#ffffff" } })
      .then((s) => live && setSvg(s))
      .catch(() => live && setSvg(""));
    return () => {
      live = false;
    };
  }, [value]);

  return (
    <div
      role="img"
      aria-label="配对二维码"
      className="mx-auto aspect-square w-full max-w-[17rem] rounded-2xl bg-white p-3 shadow-[0_0_60px_rgba(125,211,252,0.25)] [&>svg]:h-full [&>svg]:w-full"
      dangerouslySetInnerHTML={{ __html: svg }}
    />
  );
}
