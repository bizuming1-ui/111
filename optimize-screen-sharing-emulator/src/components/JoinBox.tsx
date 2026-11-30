"use client";

import { useState } from "react";

export default function JoinBox() {
  const [v, setV] = useState("");
  const go = () => {
    const m = /([a-z0-9]{10})\s*$/i.exec(v.trim().replace(/\/+$/, ""));
    if (m) location.href = "/v/" + m[1].toLowerCase();
  };
  return (
    <form onSubmit={(e) => { e.preventDefault(); go(); }} className="flex gap-2">
      <input value={v} onChange={(e) => setV(e.target.value)} placeholder="粘贴观看网址或房间号" className="min-w-0 flex-1 rounded-lg border border-white/10 bg-black/30 px-3 py-2 text-sm outline-none focus:border-cyan-400" />
      <button className="rounded-lg border border-white/20 px-4 py-2 text-sm hover:bg-white/10">加入观看</button>
    </form>
  );
}
