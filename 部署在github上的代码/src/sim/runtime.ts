// runtime.ts - everything the simulator needs, bundled INTO the page (the build is a single html file):
//   * the worker source (forge15 JS twin + mk-core + prelude + worker-main) -> Blob -> module Worker
//   * the virtual repo mirror (mc, v12 ... v16 files; the Aurora HD pack as bytes)
//   * the Kaggle cells (v16 default, v15, v14, v13)
import forgeSrc from "../repo/v15/js/forge15.mjs?raw";
import coreSrc from "./mk-core.mjs?raw";
import preludeSrc from "./mk-prelude.py?raw";
import mainSrc from "./worker-main.js?raw";
import auroraB64 from "../repo/v12/packs/aurora.mkp.b64.txt?raw";
import cell16 from "../repo/v16/kaggle_cell.py?raw";
import cell15 from "../repo/v15/kaggle_cell.py?raw";
import cell14 from "../repo/v14/kaggle_cell.py?raw";
import cell13 from "../repo/v13/kaggle_cell.py?raw";

export const CELLS = { v16: cell16, v15: cell15, v14: cell14, v13: cell13 } as const;
export type CellId = keyof typeof CELLS;

const globbed = import.meta.glob(
  [
    "../repo/**/*",
    "!../repo/**/kaggle_cell.py",
    "!../repo/**/*.md",
    "!../repo/v12/packs/**",
    "!../repo/v12/tools/**",
    "!../repo/v14/tools/**",
    "!../repo/v15/tools/**",
    "!../repo/v16/tools/**",
    "!../repo/v13/tools/build_manifest.py",
  ],
  { query: "?raw", import: "default", eager: true },
) as Record<string, string>;

const MIRROR_FILES: Record<string, string> = {};
for (const [k, v] of Object.entries(globbed)) MIRROR_FILES[k.replace("../repo/", "")] = v;

let packBuf: ArrayBuffer | null = null;
function pack(): ArrayBuffer {
  if (!packBuf) {
    const bin = atob(auroraB64.trim());
    const u8 = new Uint8Array(bin.length);
    for (let i = 0; i < bin.length; i++) u8[i] = bin.charCodeAt(i);
    packBuf = u8.buffer;
  }
  return packBuf.slice(0);
}

/** the Aurora HD pack (zlib bytes, SHA-256 14f6b04c...) as a file download */
export function downloadAurora() {
  const a = document.createElement("a");
  a.href = URL.createObjectURL(new Blob([pack()], { type: "application/octet-stream" }));
  a.download = "aurora.mkp";
  a.click();
}

const strip = (s: string) => s.replace(/^export\s+/gm, "");

export function workerSource(): string {
  return [strip(forgeSrc), strip(coreSrc), "const PRELUDE = " + JSON.stringify(preludeSrc) + ";", mainSrc].join("\n;\n");
}

export const MIRROR_COUNT = Object.keys(MIRROR_FILES).length + 1;

/** a fresh worker with the virtual mirror loaded */
export async function spawnWorker(): Promise<Worker> {
  const url = URL.createObjectURL(new Blob([workerSource()], { type: "text/javascript" }));
  const w = new Worker(url, { type: "module" });   // Pyodide 314 only supports module workers
  const bin = pack();
  w.postMessage({ type: "init", files: MIRROR_FILES, bin: { "v12/packs/aurora.mkp": bin } }, [bin]);
  return w;
}
