import fs from "fs";
import path from "path";
import JSZip from "jszip";
import { NextRequest } from "next/server";

export const runtime = "nodejs";
export const dynamic = "force-dynamic";

/**
 * The files of the repository's `public/repo` folder as a zip, ready to upload to GitHub.
 *   /api/repo-zip                -> inside `部署在github上的代码/public/repo/` (drag the folder into the repo root: it lands in the right place)
 *   /api/repo-zip?layout=flat    -> mc, v12/, v13/ at the top level (for a repo that keeps them in its root)
 */
function walk(dir: string, base = ""): string[] {
  const out: string[] = [];
  for (const e of fs.readdirSync(dir, { withFileTypes: true })) {
    if (e.name.startsWith(".") || e.name === "__pycache__") continue;
    const rel = base ? `${base}/${e.name}` : e.name;
    if (e.isDirectory()) out.push(...walk(path.join(dir, e.name), rel));
    else out.push(rel);
  }
  return out;
}

export async function GET(req: NextRequest) {
  const flat = req.nextUrl.searchParams.get("layout") === "flat";
  const root = path.join(process.cwd(), "public", "repo");
  const prefix = flat ? "" : "部署在github上的代码/public/repo/";
  const zip = new JSZip();
  for (const rel of walk(root)) zip.file(prefix + rel, fs.readFileSync(path.join(root, rel)));
  const buf = await zip.generateAsync({ type: "uint8array", compression: "DEFLATE", compressionOptions: { level: 9 } });
  return new Response(Buffer.from(buf), {
    headers: { "content-type": "application/zip", "content-disposition": `attachment; filename="minekaggle-v13.1-repo${flat ? "-flat" : ""}.zip"` },
  });
}
