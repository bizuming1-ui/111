// Shared server-side helpers: where the MineKaggle files live inside the GitHub repository, and how to find out.
export const REPO = process.env.MK_GH_REPO || "bizuming1-ui/111";
export const DEFAULT_REF = "main";

/** the folders the fixed loader (v13.1) looks into, in this order (the old loader had `部署在github的代码` - one character short) */
export const KNOWN_ROOTS = ["", "public/repo/", "部署在github上的代码/public/repo/"];
/** the broken folder name of the old loader: kept only to demonstrate the root cause */
export const LEGACY_BROKEN_ROOT = "部署在github的代码/public/repo/";

export const REPO_RE = /^[A-Za-z0-9_.-]+\/[A-Za-z0-9_.-]+$/;
export const REF_RE = /^[A-Za-z0-9_.\/-]{1,100}$/;

export type TreeFile = { path: string; size: number };

export async function grab(url: string, ms = 15000): Promise<Response | null> {
  const ctl = new AbortController();
  const timer = setTimeout(() => ctl.abort(), ms);
  try {
    const r = await fetch(url, {
      signal: ctl.signal,
      cache: "no-store",
      headers: { "User-Agent": "MineKaggle-simulator", Accept: "application/json, */*" },
    });
    return r.ok ? r : null;
  } catch {
    return null;
  } finally {
    clearTimeout(timer);
  }
}

const treeCache = new Map<string, { t: number; files: TreeFile[]; via: string }>();

/** every file of the repository with its size: GitHub tree API first, jsDelivr's data API as the fallback (works where api.github.com is blocked) */
export async function listTree(repo: string, ref: string): Promise<{ files: TreeFile[]; via: string } | null> {
  const key = `${repo}@${ref}`;
  const hit = treeCache.get(key);
  if (hit && Date.now() - hit.t < 60_000) return hit;
  const gh = await grab(`https://api.github.com/repos/${repo}/git/trees/${encodeURIComponent(ref)}?recursive=1`);
  if (gh) {
    try {
      const d = (await gh.json()) as { tree?: { path: string; type: string; size?: number }[] };
      const files = (d.tree || []).filter(t => t.type === "blob").map(t => ({ path: t.path, size: t.size ?? -1 }));
      if (files.length) {
        const v = { t: Date.now(), files, via: "api.github.com" };
        treeCache.set(key, v);
        return v;
      }
    } catch { /* fall through */ }
  }
  const jd = await grab(`https://data.jsdelivr.com/v1/packages/gh/${repo}@${encodeURIComponent(ref)}?structure=flat`);
  if (jd) {
    try {
      const d = (await jd.json()) as { files?: { name: string; size?: number }[] };
      const files = (d.files || []).map(f => ({ path: f.name.replace(/^\//, ""), size: f.size ?? -1 }));
      if (files.length) {
        const v = { t: Date.now(), files, via: "data.jsdelivr.com" };
        treeCache.set(key, v);
        return v;
      }
    } catch { /* fall through */ }
  }
  return null;
}

/** the folder that holds `mc` next to v13/manifest.json (or v12/manifest.json); null = no core in the repo at all */
export function findRoot(files: TreeFile[], core = "mc"): string | null {
  const have = new Set(files.map(f => f.path));
  let best: { score: number; len: number; root: string } | null = null;
  for (const f of files) {
    if (f.path !== core && !f.path.endsWith("/" + core)) continue;
    const root = f.path.slice(0, f.path.length - core.length);
    const score = ["v13/manifest.json", "v12/manifest.json"].filter(s => have.has(root + s)).length;
    if (!best || score > best.score || (score === best.score && root.length < best.len)) best = { score, len: root.length, root };
  }
  return best ? best.root : null;
}

export function encodePath(p: string): string {
  return p.split("/").map(encodeURIComponent).join("/");
}
