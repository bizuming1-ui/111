import fs from "fs";
import path from "path";
import CopyButton from "@/components/CopyButton";

export const dynamic = "force-dynamic";

type Manifest = {
  files: Record<string, { sha256: string; size: number }>;
  patched: { sha256: string; patches: string[] };
  packs: Record<string, { path: string; sha256: string; size: number; tiles: number; core: number; about: string }>;
};

const root = path.join(process.cwd(), "public", "repo");

function listFiles(dir: string, base = ""): { rel: string; size: number }[] {
  const out: { rel: string; size: number }[] = [];
  for (const e of fs.readdirSync(dir, { withFileTypes: true })) {
    if (e.name.startsWith(".") || e.name === "__pycache__") continue;
    const rel = base ? `${base}/${e.name}` : e.name;
    if (e.isDirectory()) out.push(...listFiles(path.join(dir, e.name), rel));
    else out.push({ rel, size: fs.statSync(path.join(dir, e.name)).size });
  }
  return out;
}

export default function DeployPage() {
  const manifest = JSON.parse(fs.readFileSync(path.join(root, "v13/manifest.json"), "utf8")) as Manifest;
  const cell = fs.readFileSync(path.join(root, "v13/kaggle_cell.py"), "utf8");
  const files = listFiles(root);
  const kb = (n: number) => (n >= 1048576 ? (n / 1048576).toFixed(2) + " MB" : (n / 1024).toFixed(1) + " KB");
  const pack = manifest.packs.aurora;
  return (
    <main className="mx-auto max-w-5xl px-5 py-8 text-slate-200">
      <a href="/" className="text-sm text-sky-300 underline">← 回到浏览器模拟器</a>
      <h1 className="mt-3 text-3xl font-semibold text-emerald-300">MineKaggle v13 “Zenith” · GitHub 部署</h1>
      <p className="mt-2 text-slate-400">
        v11 核心 <code className="text-emerald-200">mc</code> 保持逐字节不变; 所有新增内容 (补丁、Aurora 材质包、C / Rust 工具) 放在仓库的 <code className="text-emerald-200">v12/</code> 目录。
        Kaggle 里只需要粘贴下面这一个很小的单元。
      </p>

      <h2 className="mt-8 text-xl font-semibold text-white">三步上线</h2>
      <ol className="mt-2 list-decimal space-y-2 pl-6 text-slate-300">
        <li>
          <a className="text-sky-300 underline" href="/api/repo-zip">下载 minekaggle-v13-repo.zip</a>，解压后把 <code>v12/</code>、<code>v13/</code> 两个文件夹和 <code>mc</code> 放进仓库 <code>bizuming1-ui/111</code> 的根目录并提交到 <code>main</code>。
          <pre className="mt-2 overflow-auto rounded bg-black/60 p-3 text-xs text-slate-300">{`git clone https://github.com/bizuming1-ui/111 && cd 111
unzip ../minekaggle-v13-repo.zip -o       # 覆盖 mc 不会改变内容, 新增 v13/
git add -A && git commit -m "v13 Zenith: loader, proven kernels, Aurora pack" && git push`}</pre>
        </li>
        <li>Kaggle 笔记本右侧 Settings → <b>Internet: On</b>。</li>
        <li>粘贴下面的单元并运行。没开网络 / 没推送 v13 时它会自动退回到缓存或原版 v11，游戏照样能玩。</li>
      </ol>

      <div className="mt-6 flex items-center justify-between">
        <h2 className="text-xl font-semibold text-white">Kaggle 单元 (v13/kaggle_cell.py, {cell.split("\n").length} 行)</h2>
        <CopyButton text={cell} label="复制整个单元" />
      </div>
      <pre className="mt-2 max-h-[420px] overflow-auto rounded bg-black/60 p-3 text-[11px] leading-snug text-slate-300">{cell}</pre>

      <h2 className="mt-8 text-xl font-semibold text-white">仓库内容 ({files.length} 个文件)</h2>
      <table className="mt-2 w-full text-left text-sm">
        <thead className="text-slate-400"><tr><th className="py-1">路径</th><th>大小</th><th>SHA-256 (manifest)</th></tr></thead>
        <tbody>
          {files.map(f => (
            <tr key={f.rel} className="border-t border-slate-800">
              <td className="py-1 font-mono text-emerald-200">{f.rel}</td>
              <td>{kb(f.size)}</td>
              <td className="font-mono text-xs text-slate-500">{manifest.files[f.rel]?.sha256.slice(0, 16) ?? (f.rel === pack.path ? pack.sha256.slice(0, 16) : "—")}</td>
            </tr>
          ))}
        </tbody>
      </table>

      <h2 className="mt-8 text-xl font-semibold text-white">它如何保证“原功能不被破坏”</h2>
      <ul className="mt-2 list-disc space-y-2 pl-6 text-slate-300">
        <li><b>核心不动</b>: v13 对 mc 只做 {manifest.patched.patches.length} 处“恰好匹配一次”的锚点补丁 ({manifest.patched.patches.join(", ")})。锚点缺失或不唯一就跳过该补丁，绝不强改。</li>
        <li><b>哈希闭环</b>: 对已知的 mc，打完补丁的文本 SHA-256 必须等于作者验证过的值 ({manifest.patched.sha256.slice(0, 16)}…)；你自己改过 mc 时，改用 Python 编译 + <code>node --check</code> 检查，任何失败都退回纯 v11。</li>
        <li><b>每个文件校验</b>: manifest.json 记录全部文件的 SHA-256 与大小；CDN 返回旧版本 (哈希不符) 会被丢弃并换下一个镜像；成功文件缓存到 <code>/kaggle/working/.mk12_cache</code>，断网也能再次运行。</li>
        <li><b>材质包只在“同一张原图”上生效</b>: 每块 Aurora 贴图记录了它所烘焙的 16×16 原图的 FNV-1a；页面里的原图不同则该贴图自动保留 v9 材质。包体另有 FNV-1a 校验、平均色校验 (±3/255) 和 C 语言独立审计 (packcheck.c)。</li>
        <li><b>运行时不联网</b>: 资源在构建阶段 (Python) 拉取并内嵌到页面，所以 Kaggle 输出框的沙盒/CSP 不会影响游戏；世界生成、存档、联机、配方、着色器全部沿用 v11。</li>
      </ul>

      <h2 className="mt-8 text-xl font-semibold text-white">Aurora 材质包</h2>
      <p className="mt-2 text-slate-300">
        {pack.tiles} 块不透明材质 (石头、矿石、泥土、草、沙、砂砾、雪、冰、原木、木板、砖、砂岩、金/铁/钻石块…)，每块 {pack.core}×{pack.core} 的反照率 + 高度 + 高光，
        压缩后 {kb(pack.size)}。由 Rust (<code>native/aurora.rs</code>，不使用 libm，任何机器逐字节相同) 离线烘焙：带域扭曲的原图采样 (凿刻感边缘)、8 方向地平线扫描环境光遮蔽、
        多尺度 fBm / Voronoi / 各向异性纹理、矿石晶面与高光。页面里 v9 的同类合成只需跳过这些贴图，因此启动更快 (实测应用耗时 &lt; 1 s，而 v9 合成同样的贴图在同机需 5–20 s)。
      </p>
    </main>
  );
}
