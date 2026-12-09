import fs from "node:fs";
import path from "node:path";

export const metadata = { title: "发布到 GitHub · MineKaggle Lab" };
export const dynamic = "force-static";

type FileEntry = { path: string; bytes: number; sha256: string };

function load() {
  const root = path.join(process.cwd(), "public", "github-repo");
  const manifest = JSON.parse(fs.readFileSync(path.join(root, "manifest.json"), "utf8")) as { files: FileEntry[]; version: string };
  const lite = fs.readFileSync(path.join(root, "kaggle_lite.py"), "utf8");
  return { manifest, lite };
}

const fmt = (n: number) => (n > 1048576 ? (n / 1048576).toFixed(2) + " MB" : n > 1024 ? (n / 1024).toFixed(1) + " KB" : n + " B");

const roles: Record<string, string> = {
  mc: "v12 完整单元格 (离线可用,也是精简单元格下载的目标)",
  "kaggle_lite.py": "30 行精简单元格",
  "manifest.json": "所有文件的 SHA-256 清单",
  "legacy/mc_v11": "原版 v11,一字未改 (回滚用)",
  "tools/make_v12.py": "从 v11 + 补丁 构建 v12,并拆出各语言源码",
  "tools/bake_pack.js": "资源包烘焙器 (JS / node)",
  "tools/verify_pack.py": "资源包的独立 Python 校验器",
  "tools/test_pack.js": "资源包端到端测试 (12 项)",
  "mk/web/pack_loader.js": "页面内的资源包加载器",
  "mk/web/game.template.html": "游戏页面 (JS),由 mc 拆出",
};

export default function PublishPage() {
  const { manifest, lite } = load();
  const total = manifest.files.reduce((a, f) => a + f.bytes, 0);
  return (
    <main className="mx-auto max-w-6xl space-y-10 px-5 py-10">
      <section>
        <h1 className="text-3xl font-bold text-white">发布到 GitHub</h1>
        <p className="mt-2 max-w-3xl text-slate-400">
          下面这份仓库内容 (共 {manifest.files.length} 个文件,{fmt(total)}) 与你现有的仓库兼容:原来的 <code>mc</code> 被保留为 <code>legacy/mc_v11</code>,新的 <code>mc</code> 是 v12。
        </p>
        <a href="/minekaggle-github-repo.zip" className="mt-4 inline-block rounded-md bg-emerald-500 px-5 py-2.5 font-semibold text-black hover:bg-emerald-400">
          下载仓库内容 (zip)
        </a>
      </section>

      <section>
        <h2 className="text-xl font-semibold text-white">三步发布</h2>
        <pre className="mt-3 overflow-auto rounded-lg border border-white/10 bg-[#070b10] p-4 text-[13px] leading-6 text-slate-200">{`git clone https://github.com/bizuming1-ui/111.git && cd 111
unzip -o ../minekaggle-github-repo.zip          # 解压并覆盖到仓库根目录
git add -A && git commit -m "v12 Prism: GitHub resource pack + lite cell" && git push`}</pre>
        <p className="mt-3 text-sm text-slate-400">
          jsDelivr 对分支名有最长约 12 小时的缓存。内核有网络时会自动钉到提交 SHA;想立即生效可访问{" "}
          <code>https://purge.jsdelivr.net/gh/bizuming1-ui/111@main/mc</code>,或在 CONFIG 里把 <code>GITHUB_REF</code> 设为提交 SHA / 标签。
        </p>
      </section>

      <section>
        <h2 className="text-xl font-semibold text-white">在 Kaggle 里怎么用</h2>
        <ol className="mt-3 list-decimal space-y-2 pl-5 text-slate-300">
          <li>
            <b className="text-white">完全离线</b>:把仓库里的 <code>mc</code> 整个粘贴进一个代码单元格,运行。资源包会由你的浏览器去 GitHub 下载,下不到就用 v11 材质。
          </li>
          <li>
            <b className="text-white">Internet 开启</b>:粘贴下面的精简单元格。它会下载 <code>mc</code>,用 manifest.json 校验 SHA-256,缓存后运行;离线时自动使用缓存。
          </li>
          <li>
            改设置:在精简单元格前加一行 <code>{'MK_CONFIG_OVERRIDES = {"SEED": 7, "RESOURCE_PACK": "off"}'}</code>。
          </li>
        </ol>
        <pre className="mt-4 max-h-96 overflow-auto rounded-lg border border-white/10 bg-[#070b10] p-4 text-[12px] leading-5 text-slate-300">{lite}</pre>
      </section>

      <section>
        <h2 className="text-xl font-semibold text-white">资源包预览</h2>
        {/* eslint-disable-next-line @next/next/no-img-element */}
        <img src="/github-repo/mk/packs/prism-ssaa/preview_albedo_96.png" alt="baked albedo sheet" className="mt-3 max-w-full rounded-lg border border-white/10" />
      </section>

      <section>
        <h2 className="text-xl font-semibold text-white">文件清单 (manifest.json)</h2>
        <div className="mt-3 overflow-x-auto rounded-lg border border-white/10">
          <table className="w-full text-left text-sm">
            <thead className="bg-white/5 text-xs uppercase text-slate-400">
              <tr>
                <th className="px-3 py-2">文件</th>
                <th className="px-3 py-2">大小</th>
                <th className="px-3 py-2">SHA-256</th>
                <th className="px-3 py-2">说明</th>
              </tr>
            </thead>
            <tbody>
              {manifest.files.map((f) => (
                <tr key={f.path} className="border-t border-white/5">
                  <td className="px-3 py-1.5 font-mono text-[12px] text-emerald-200">
                    <a href={"/github-repo/" + f.path} className="hover:underline">
                      {f.path}
                    </a>
                  </td>
                  <td className="whitespace-nowrap px-3 py-1.5 text-slate-300">{fmt(f.bytes)}</td>
                  <td className="px-3 py-1.5 font-mono text-[11px] text-slate-500">{f.sha256.slice(0, 16)}…</td>
                  <td className="px-3 py-1.5 text-slate-400">{roles[f.path] ?? ""}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      </section>
    </main>
  );
}
