import { NextRequest } from "next/server";
import { DEFAULT_REF, KNOWN_ROOTS, REF_RE, REPO, REPO_RE, encodePath, findRoot, grab, listTree } from "@/lib/repo";

export const runtime = "nodejs";
export const dynamic = "force-dynamic";

/**
 * Same-origin GitHub proxy (raw.githubusercontent.com is blocked or slow in some regions).
 *   GET /api/gh?path=mc                     -> the v11 core
 *   GET /api/gh?path=v13/manifest.json&ref=main
 * The repository folder is found automatically (repo root, public/repo/, 部署在github上的代码/public/repo/, or whatever the file list says).
 */
const cache = new Map<string, { t: number; body: ArrayBuffer; src: string }>();
const rootMemo = new Map<string, string>();

export async function GET(req: NextRequest) {
  const sp = req.nextUrl.searchParams;
  const path = sp.get("path") || "";
  const ref = sp.get("ref") || DEFAULT_REF;
  const repo = sp.get("repo") || REPO;
  if (!/^[A-Za-z0-9_\-./]+$/.test(path) || path.includes("..") || path.startsWith("/") || !REF_RE.test(ref) || !REPO_RE.test(repo)) {
    return new Response("bad request", { status: 400 });
  }
  const key = `${repo}@${ref}:${path}`;
  const hit = cache.get(key);
  if (hit && Date.now() - hit.t < 300_000) {
    return new Response(hit.body, { headers: { "content-type": "application/octet-stream", "x-mk-source": hit.src, "x-mk-cache": "hit" } });
  }

  const memo = rootMemo.get(`${repo}@${ref}`);
  const roots = memo !== undefined ? [memo, ...KNOWN_ROOTS.filter(r => r !== memo)] : [...KNOWN_ROOTS];
  const tryRoots = async (list: string[]) => {
    for (const root of list) {
      const p = encodePath(root + path);
      for (const [name, url] of [
        ["raw.githubusercontent.com", `https://raw.githubusercontent.com/${repo}/${ref}/${p}`],
        ["cdn.jsdelivr.net", `https://cdn.jsdelivr.net/gh/${repo}@${ref}/${p}`],
        ["fastly.jsdelivr.net", `https://fastly.jsdelivr.net/gh/${repo}@${ref}/${p}`],
      ] as const) {
        const r = await grab(url, 15_000);
        if (r) {
          const body = await r.arrayBuffer();
          rootMemo.set(`${repo}@${ref}`, root);
          const label = `${name} [${encodeURIComponent(root || "/")}]`;   // header values must be Latin-1: the folder name is Chinese
          cache.set(key, { t: Date.now(), body, src: label });
          return new Response(body, { headers: { "content-type": "application/octet-stream", "x-mk-source": label, "x-mk-cache": "miss" } });
        }
      }
    }
    return null;
  };

  const first = await tryRoots(roots);
  if (first) return first;
  // none of the known folders matched: ask the repository itself
  const tree = await listTree(repo, ref);
  const found = tree ? findRoot(tree.files) : null;
  if (found !== null && !roots.includes(found)) {
    const second = await tryRoots([found]);
    if (second) return second;
  }
  return new Response(`not reachable from the server: ${path} (tried folders: ${roots.map(r => JSON.stringify(r)).join(", ")}${found !== null ? `, discovered ${JSON.stringify(found)}` : ""})`, { status: 404 });
}
