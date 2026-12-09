import { NextRequest } from "next/server";

export const runtime = "nodejs";
export const dynamic = "force-dynamic";

/**
 * Same-origin GitHub proxy for the browser simulator (raw.githubusercontent.com is blocked or slow in some regions).
 * Only the configured repository can be read, only plain file paths, results are cached for 5 minutes.
 *   GET /api/gh?path=mc            -> the v11 core
 *   GET /api/gh?path=v12/manifest.json&ref=main
 */
const REPO = process.env.MK_GH_REPO || "bizuming1-ui/111";
const cache = new Map<string, { t: number; body: ArrayBuffer; src: string }>();

async function grab(url: string, ms: number): Promise<ArrayBuffer | null> {
  const ctl = new AbortController();
  const timer = setTimeout(() => ctl.abort(), ms);
  try {
    const r = await fetch(url, { signal: ctl.signal, cache: "no-store", headers: { "User-Agent": "MineKaggle-v12-simulator" } });
    return r.ok ? await r.arrayBuffer() : null;
  } catch {
    return null;
  } finally {
    clearTimeout(timer);
  }
}

export async function GET(req: NextRequest) {
  const sp = req.nextUrl.searchParams;
  const path = sp.get("path") || "";
  const ref = sp.get("ref") || "main";
  if (!/^[A-Za-z0-9_\-./]+$/.test(path) || path.includes("..") || path.startsWith("/") || !/^[A-Za-z0-9_\-./]+$/.test(ref)) {
    return new Response("bad path", { status: 400 });
  }
  const key = `${ref}:${path}`;
  const hit = cache.get(key);
  if (hit && Date.now() - hit.t < 300_000) {
    return new Response(hit.body, { headers: { "content-type": "application/octet-stream", "x-mk-source": hit.src, "x-mk-cache": "hit" } });
  }
  const sources: [string, string][] = [
    ["raw.githubusercontent.com", `https://raw.githubusercontent.com/${REPO}/${ref}/${path}`],
    ["cdn.jsdelivr.net", `https://cdn.jsdelivr.net/gh/${REPO}@${ref}/${path}`],
    ["fastly.jsdelivr.net", `https://fastly.jsdelivr.net/gh/${REPO}@${ref}/${path}`],
  ];
  for (const [name, url] of sources) {
    const body = await grab(url, 15_000);
    if (body) {
      cache.set(key, { t: Date.now(), body, src: name });
      return new Response(body, { headers: { "content-type": "application/octet-stream", "x-mk-source": name, "x-mk-cache": "miss" } });
    }
  }
  return new Response("not reachable from the server (is the file pushed to GitHub?)", { status: 404 });
}
