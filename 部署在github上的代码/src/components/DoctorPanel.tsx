"use client";

import { useState } from "react";

type Doctor = {
  ok: boolean;
  error?: string;
  repo?: string;
  ref?: string;
  via?: string;
  fileCount?: number;
  root?: string | null;
  loaders?: { old: { found: boolean }; fixed: { found: boolean; autoDiscovery: boolean } };
  files?: { path: string; expected: number; actual: number | null; status: string; kind: string }[];
  missing?: number;
  notes?: string[];
};

export default function DoctorPanel({ defaultRepo }: { defaultRepo: string }) {
  const [repo, setRepo] = useState(defaultRepo);
  const [ref, setRef] = useState("main");
  const [busy, setBusy] = useState(false);
  const [res, setRes] = useState<Doctor | null>(null);

  const check = async () => {
    setBusy(true);
    setRes(null);
    try {
      const r = await fetch(`/api/doctor?repo=${encodeURIComponent(repo.trim())}&ref=${encodeURIComponent(ref.trim() || "main")}`, { cache: "no-store" });
      setRes((await r.json()) as Doctor);
    } catch (e) {
      setRes({ ok: false, error: (e as Error).message });
    }
    setBusy(false);
  };

  const mark = (ok: boolean) => (ok ? <span className="text-emerald-300">✔ 能找到 mc</span> : <span className="text-red-300">✘ 找不到 mc (全部 404)</span>);

  return (
    <div className="rounded-xl border border-slate-800 bg-slate-900/60 p-4">
      <div className="flex flex-wrap items-end gap-2">
        <label className="text-xs text-slate-400">GitHub 仓库
          <input value={repo} onChange={e => setRepo(e.target.value)} className="mt-1 block w-64 rounded border border-slate-700 bg-slate-950 px-2 py-1 text-sm text-slate-100" />
        </label>
        <label className="text-xs text-slate-400">分支 / 标签
          <input value={ref} onChange={e => setRef(e.target.value)} className="mt-1 block w-28 rounded border border-slate-700 bg-slate-950 px-2 py-1 text-sm text-slate-100" />
        </label>
        <button onClick={check} disabled={busy} className="rounded-md bg-sky-500 px-4 py-1.5 text-sm font-medium text-slate-950 hover:bg-sky-400 disabled:opacity-50">
          {busy ? "检查中…" : "检查我的 GitHub 仓库"}
        </button>
      </div>

      {res && !res.ok && (
        <div className="mt-3 rounded border border-red-800 bg-red-950/50 p-3 text-sm text-red-200">
          {res.error}
          {res.loaders && <div className="mt-2 text-xs">旧版加载器: {mark(res.loaders.old.found)} · 修复版: {mark(res.loaders.fixed.found)}</div>}
        </div>
      )}

      {res?.ok && (
        <div className="mt-3 space-y-3 text-sm">
          <div className="text-xs text-slate-400">
            {res.repo}@{res.ref} · {res.fileCount} 个文件 (经 {res.via}) · mc 所在目录: <code className="rounded bg-slate-800 px-1 text-slate-200">{res.root || "<仓库根目录>"}</code>
          </div>
          <div className="grid gap-2 sm:grid-cols-2">
            <div className="rounded border border-slate-800 p-2">旧版加载器 (报错的那份): {res.loaders && mark(res.loaders.old.found)}</div>
            <div className="rounded border border-slate-800 p-2">修复版加载器 (v13.1): {res.loaders && mark(res.loaders.fixed.found || res.loaders.fixed.autoDiscovery)}</div>
          </div>
          <table className="w-full text-xs">
            <thead><tr className="text-left text-slate-500"><th className="py-1">清单里的文件</th><th>期望大小</th><th>仓库里</th><th>状态</th></tr></thead>
            <tbody>
              {res.files?.map(f => (
                <tr key={f.path} className="border-t border-slate-800">
                  <td className="py-1 font-mono text-slate-300">{f.path}</td>
                  <td>{f.expected}</td>
                  <td>{f.actual ?? "—"}</td>
                  <td className={f.status === "ok" ? "text-emerald-300" : "text-amber-300"}>{f.status === "ok" ? "✔ 正常" : f.status === "missing" ? "缺失" : "大小不符"}</td>
                </tr>
              ))}
            </tbody>
          </table>
          {res.notes?.map((n, i) => <div key={i} className="rounded bg-slate-800/70 p-2 text-xs text-slate-200">• {n}</div>)}
        </div>
      )}
    </div>
  );
}
