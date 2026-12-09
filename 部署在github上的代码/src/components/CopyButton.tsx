"use client";

import { useState } from "react";

export default function CopyButton({ text, label = "复制" }: { text: string; label?: string }) {
  const [state, setState] = useState<"idle" | "ok" | "fail">("idle");
  const copy = async () => {
    try {
      await navigator.clipboard.writeText(text);
      setState("ok");
    } catch {
      // clipboard API blocked (insecure context / iframe): fall back to a hidden textarea
      const ta = document.createElement("textarea");
      ta.value = text;
      ta.style.position = "fixed";
      ta.style.opacity = "0";
      document.body.appendChild(ta);
      ta.select();
      const ok = document.execCommand("copy");
      document.body.removeChild(ta);
      setState(ok ? "ok" : "fail");
    }
    setTimeout(() => setState("idle"), 2500);
  };
  return (
    <button onClick={copy} className="rounded-md bg-emerald-500 px-3 py-1.5 text-sm font-medium text-slate-950 hover:bg-emerald-400">
      {state === "ok" ? "已复制 ✔" : state === "fail" ? "复制失败, 请手动选择" : label}
    </button>
  );
}
