import type { ReactNode } from "react";
import { useNow } from "../lib/usePeer";

/** A stylised iPhone bezel used by the simulator. */
export function Phone({ title, badge, children }: { title: string; badge?: ReactNode; children: ReactNode }) {
  const now = new Date(useNow(15000));
  const hh = String(now.getHours()).padStart(2, "0");
  const mm = String(now.getMinutes()).padStart(2, "0");
  return (
    <div className="flex flex-col items-center gap-2.5">
      <div className="flex items-center gap-2 text-xs font-medium text-slate-300">
        {title}
        {badge}
      </div>
      <div className="relative h-[620px] w-[300px] shrink-0 rounded-[46px] bg-gradient-to-b from-slate-700 to-slate-900 p-[9px] shadow-2xl shadow-black/60 ring-1 ring-white/10">
        <div className="relative flex h-full w-full flex-col overflow-hidden rounded-[38px] bg-slate-950">
          <div className="absolute left-1/2 top-2 z-20 h-[22px] w-24 -translate-x-1/2 rounded-full bg-black" />
          <div className="z-10 flex items-center justify-between px-7 pb-1 pt-3 text-[11px] font-semibold text-slate-200">
            <span>
              {hh}:{mm}
            </span>
            <span className="flex items-center gap-1 text-[10px]">
              <span>5G</span>
              <span className="inline-block h-2 w-4 rounded-[3px] border border-slate-300 p-px">
                <span className="block h-full w-3/4 rounded-[1px] bg-emerald-400" />
              </span>
            </span>
          </div>
          <div className="min-h-0 flex-1 overflow-y-auto">{children}</div>
          <div className="mx-auto my-2 h-1 w-28 shrink-0 rounded-full bg-slate-500/70" />
        </div>
      </div>
    </div>
  );
}
