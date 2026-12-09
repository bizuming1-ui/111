import fs from "fs";
import path from "path";
import JSZip from "jszip";

export const runtime = "nodejs";
export const dynamic = "force-dynamic";

/** Zip of everything that has to be uploaded to the GitHub repository (mc + v12/...). */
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

export async function GET() {
  const root = path.join(process.cwd(), "public", "repo");
  const zip = new JSZip();
  for (const rel of walk(root)) zip.file(rel, fs.readFileSync(path.join(root, rel)));
  const buf = await zip.generateAsync({ type: "uint8array", compression: "DEFLATE", compressionOptions: { level: 9 } });
  return new Response(Buffer.from(buf), {
    headers: { "content-type": "application/zip", "content-disposition": 'attachment; filename="minekaggle-v12-repo.zip"' },
  });
}
