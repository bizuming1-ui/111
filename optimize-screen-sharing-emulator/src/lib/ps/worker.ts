/// <reference lib="webworker" />
import { PSEngine } from "./engine";

type In = { type: "run"; id: number; src: string; stdin: string[] } | { type: "init" };

const ctx = self as unknown as DedicatedWorkerGlobalScope;
let engine: PSEngine | null = null;
let currentId = 0;

function boot() {
  engine = new PSEngine({
    write: (text, o) => ctx.postMessage({ type: "out", id: currentId, text, ...o }),
    clear: () => ctx.postMessage({ type: "clear", id: currentId }),
  });
}

ctx.onmessage = (ev: MessageEvent<In>) => {
  const m = ev.data;
  if (m.type === "init") {
    boot();
    ctx.postMessage({ type: "ready", cwd: engine!.cwd });
    return;
  }
  if (!engine) boot();
  currentId = m.id;
  try {
    const r = engine!.run(m.src, m.stdin);
    ctx.postMessage({ type: "done", id: m.id, code: r.code, cwd: r.cwd });
  } catch (e: unknown) {
    const msg = e instanceof Error ? e.message : String(e);
    ctx.postMessage({ type: "out", id: m.id, text: "InternalError: " + msg, kind: "err" });
    ctx.postMessage({ type: "done", id: m.id, code: 1, cwd: engine!.cwd });
  }
};
