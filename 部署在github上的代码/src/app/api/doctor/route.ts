import { NextRequest } from "next/server";
import { DEFAULT_REF, KNOWN_ROOTS, LEGACY_BROKEN_ROOT, REF_RE, REPO, REPO_RE, encodePath, findRoot, grab, listTree } from "@/lib/repo";

export const runtime = "nodejs";
export const dynamic = "force-dynamic";

type Manifest = { files?: Record<string, { sha256: string; size: number }>; packs?: Record<string, { path: string; size: number }> };

/**
 * Repository doctor: reads the file list of the GitHub repo and answers
 *   1. which folder holds `mc`, and does the OLD loader's folder name / the FIXED loader's folder list reach it?
 *   2. is every file the v13 manifest promises really there, with the right size?
 */
export async function GET(req: NextRequest) {
  const sp = req.nextUrl.searchParams;
  const repo = sp.get("repo") || REPO;
  const ref = sp.get("ref") || DEFAULT_REF;
  if (!REPO_RE.test(repo) || !REF_RE.test(ref)) return Response.json({ ok: false, error: "bad repo / ref" }, { status: 400 });

  const tree = await listTree(repo, ref);
  if (!tree) {
    return Response.json({ ok: false, error: `cannot read the file list of ${repo}@${ref} (repository private, wrong name, or GitHub / jsDelivr unreachable from the server)` });
  }
  const have = new Map(tree.files.map(f => [f.path, f.size]));
  const root = findRoot(tree.files);
  const reach = (r: string) => have.has(r + "mc");
  const loaders = {
    old: { roots: ["", "public/repo/", LEGACY_BROKEN_ROOT], found: ["", "public/repo/", LEGACY_BROKEN_ROOT].some(reach) },
    fixed: { roots: KNOWN_ROOTS, found: KNOWN_ROOTS.some(reach), autoDiscovery: root !== null },
  };
  if (root === null) {
    return Response.json({ ok: false, repo, ref, via: tree.via, fileCount: tree.files.length, root: null, loaders, error: "the file `mc` (v11 core) is not in the repository at all", files: [] });
  }

  // manifest -> expected files
  let manifest: Manifest | null = null;
  const mr = await grab(`https://raw.githubusercontent.com/${repo}/${ref}/${encodePath(root + "v13/manifest.json")}`);
  if (mr) { try { manifest = (await mr.json()) as Manifest; } catch { manifest = null; } }
  const expected: { path: string; size: number; kind: string }[] = [];
  if (manifest?.files) for (const [p, m] of Object.entries(manifest.files)) expected.push({ path: p, size: m.size, kind: "manifest" });
  if (manifest?.packs) for (const [n, m] of Object.entries(manifest.packs)) expected.push({ path: m.path, size: m.size, kind: "pack " + n });
  const files = expected.map(e => {
    const sz = have.get(root + e.path);
    const status = sz === undefined ? "missing" : sz >= 0 && sz !== e.size ? "size-mismatch" : "ok";
    return { path: e.path, expected: e.size, actual: sz ?? null, status, kind: e.kind };
  });
  const missing = files.filter(f => f.status !== "ok");
  const notes: string[] = [];
  if (!loaders.old.found) notes.push("旧版加载器不会找到 mc: 它只查 根目录 / public/repo/ / 「部署在github的代码」(少了“上”字), 全部 404 -> OSError: cannot obtain mc。");
  if (loaders.fixed.found) notes.push("修复版加载器可以直接找到 mc。");
  else if (loaders.fixed.autoDiscovery) notes.push("mc 在一个非常规目录里, 修复版会通过 GitHub / jsDelivr 的文件列表自动发现它。");
  for (const m of missing) {
    if (m.path.endsWith(".mkp")) notes.push(`缺少 ${m.path} (Aurora HD 材质包): 游戏仍然能运行, 只是使用 v9 材质。把本站「上传包」里的这个文件传到仓库同一位置即可恢复; 或在有 rustc + node 的机器上由加载器自动重新烘焙 (SHA-256 校验)。`);
    else notes.push(`缺少 / 大小不符: ${m.path}`);
  }
  return Response.json({ ok: true, repo, ref, via: tree.via, fileCount: tree.files.length, root, loaders, manifest: !!manifest, files, missing: missing.length, notes });
}
