import { useState, type ReactNode } from "react";
import deployYml from "../../.github/workflows/deploy.yml?raw";
import { DEFAULT_PUBLIC } from "../lib/config";
import { copyText } from "../lib/usePeer";

function Code({ code, label }: { code: string; label?: string }) {
  const [ok, setOk] = useState(false);
  return (
    <div className="my-3 overflow-hidden rounded-xl border border-white/5 bg-slate-950">
      <div className="flex items-center justify-between border-b border-white/5 px-3 py-1.5 text-[11px] text-slate-500">
        <span className="font-mono">{label ?? "shell"}</span>
        <button
          className="rounded bg-slate-800 px-2 py-0.5 text-slate-300 hover:bg-slate-700"
          onClick={async () => {
            setOk(await copyText(code));
            setTimeout(() => setOk(false), 1200);
          }}
        >
          {ok ? "已复制 ✓" : "复制"}
        </button>
      </div>
      <pre className="overflow-x-auto p-3 text-xs leading-relaxed text-slate-200">{code}</pre>
    </div>
  );
}

function Step({ n, title, children }: { n: number | string; title: string; children: ReactNode }) {
  return (
    <div className="flex gap-4">
      <div className="flex flex-col items-center">
        <span className="flex h-8 w-8 shrink-0 items-center justify-center rounded-full bg-emerald-500 text-sm font-bold text-slate-950">{n}</span>
        <span className="mt-1 w-px flex-1 bg-slate-800" />
      </div>
      <div className="min-w-0 flex-1 pb-6">
        <h4 className="mb-1 text-sm font-semibold text-white">{title}</h4>
        <div className="space-y-2 text-sm leading-relaxed text-slate-300">{children}</div>
      </div>
    </div>
  );
}

function Section({ id, title, tag, children }: { id: string; title: string; tag?: string; children: ReactNode }) {
  return (
    <section id={id} className="scroll-mt-24 rounded-3xl border border-white/5 bg-slate-900/70 p-5 shadow-xl shadow-black/20 sm:p-7">
      <div className="mb-4 flex flex-wrap items-center gap-3">
        <h3 className="text-lg font-bold text-white">{title}</h3>
        {tag && <span className="rounded-full bg-emerald-500/15 px-2.5 py-0.5 text-[11px] font-medium text-emerald-300">{tag}</span>}
      </div>
      {children}
    </section>
  );
}

const B = ({ children }: { children: ReactNode }) => <b className="text-white">{children}</b>;
const K = ({ children }: { children: ReactNode }) => <code className="rounded bg-slate-800 px-1.5 py-0.5 font-mono text-[12px] text-emerald-300">{children}</code>;
const Warn = ({ children }: { children: ReactNode }) => <div className="rounded-xl border border-amber-400/30 bg-amber-400/10 p-3 text-xs leading-relaxed text-amber-100">{children}</div>;
const Tip = ({ children }: { children: ReactNode }) => <div className="rounded-xl border border-sky-400/25 bg-sky-400/10 p-3 text-xs leading-relaxed text-sky-100">{children}</div>;

const TOC: [string, string][] = [
  ["why", "为什么手机打不开"],
  ["a", "方案 A · 3 分钟"],
  ["b", "方案 B · 自动部署"],
  ["scan", "手机扫码实测"],
  ["fix", "排错手册"],
  ["arch", "架构与改造"],
  ["dev", "本地开发"],
];

export function Tutorial() {
  const url = DEFAULT_PUBLIC;
  return (
    <div className="mx-auto max-w-4xl space-y-6">
      <div>
        <h2 className="text-2xl font-bold text-white">🚀 部署教程：让手机扫码后真的能连上</h2>
        <p className="mt-2 text-sm leading-relaxed text-slate-400">
          目标地址：<a className="font-mono text-emerald-300 underline" href={url} target="_blank" rel="noreferrer">{url}</a>
          （你的 GitHub 用户名 <K>bizuming1-ui</K>，仓库名 <K>111</K>）
        </p>
        <div className="mt-4 flex flex-wrap gap-2">
          {TOC.map(([id, t]) => (
            <a key={id} href={`#${id}`} onClick={(e) => (e.preventDefault(), document.getElementById(id)?.scrollIntoView({ behavior: "smooth" }))} className="rounded-full bg-slate-800 px-3 py-1 text-xs text-slate-300 hover:bg-slate-700">
              {t}
            </a>
          ))}
        </div>
      </div>

      <Section id="why" title="先搞清楚：为什么你的手机显示 “Preview Unavailable”？">
        <div className="space-y-3 text-sm leading-relaxed text-slate-300">
          <p>
            你截图里的地址是 <K>…-540c2860964b.arena.site</K>，页面写着 <i>“This preview is only available on arena.ai”</i>。这是<B>开发预览域名</B>，只允许在 arena.ai 内部查看，<B>任何手机直接打开都会失败</B>，和代码无关。二维码里如果放了这个地址，对方扫了也一定打不开。
          </p>
          <p>
            要让手机扫码成功，必须把网站放到一个<B>公开的 HTTPS 地址</B>——最简单就是 GitHub Pages。但你原来的仓库（<K>iphone-qr-connectivity-development</K>）是 <B>Next.js + PostgreSQL</B>：它需要一台常驻的服务器和数据库，而 <B>GitHub Pages 只能托管静态文件</B>，所以原样推上去不会工作。
          </p>
          <p>本版本的关键改造：把“服务器 + 数据库”换成<B>一个公共的、只存密文的信令邮箱</B>（ntfy.sh），整个站点变成<B>一个单文件 index.html</B>，因此可以直接放在 GitHub Pages，且保持原有的端到端加密安全性。详见「架构与改造」。</p>
        </div>
        <Warn>
          流程总览：<B>① 把代码放进 GitHub 仓库 → ② 打开 Pages → ③ 得到公开网址 → ④ 手机/电脑打开该网址 → ⑤ A 出码、B 扫码</B>。下面两种方案任选其一，第一次推荐方案 A。
        </Warn>
      </Section>

      <Section id="a" title="方案 A：不用任何命令，网页上传即可" tag="最快 · 约 3 分钟">
        <p className="mb-4 text-sm text-slate-400">原理：构建产物 <K>dist/index.html</K> 是自包含的单文件，直接让 Pages 托管它就行。</p>
        <Step n={1} title="拿到构建好的 index.html">
          <p>
            在 Arena 里点击构建后，下载/复制产物 <K>dist/index.html</K>。如果你在自己电脑上有本项目：
          </p>
          <Code code={"npm install\nnpm run build\n# 产物在 dist/index.html"} />
          <Warn>
            <B>最常见的错误：</B>上传了项目根目录的 <K>index.html</K>（源码入口，引用 <K>/src/main.tsx</K>）→ 部署后是空白页。必须上传 <K>dist/</K> 里<B>构建后</B>的那个，文件体积约 300 KB 以上。
          </Warn>
        </Step>
        <Step n={2} title="上传到仓库的 docs 文件夹">
          <p>
            打开 <a className="text-emerald-300 underline" href="https://github.com/bizuming1-ui/111" target="_blank" rel="noreferrer">github.com/bizuming1-ui/111</a> → 绿色按钮旁 <B>Add file → Upload files</B>。
          </p>
          <p>
            先在电脑上新建文件夹 <K>docs</K>，把 <K>index.html</K> 放进去，然后<B>把整个 docs 文件夹拖进网页</B>（这样仓库里就有 <K>docs/index.html</K>，而且必须在仓库<B>最外层</B>，不是在 iphone-qr-connectivity-development 里面）。点 <B>Commit changes</B>。
          </p>
        </Step>
        <Step n={3} title="打开 Pages">
          <p>
            仓库 → <B>Settings</B> → 左侧 <B>Pages</B> → <B>Build and deployment</B> → Source 选 <B>Deploy from a branch</B> → Branch 选 <K>main</K>，文件夹选 <K>/docs</K> → <B>Save</B>。
          </p>
          <p>仓库必须是 <B>Public</B>（你现在就是 Public ✓）。</p>
        </Step>
        <Step n={4} title="等 1–2 分钟，访问你的网址">
          <p>
            刷新 Pages 设置页，顶部会出现 “Your site is live at …”。你的地址应该是：
          </p>
          <Code code={url} label="url" />
          <p>电脑和手机都先打开它确认能看到本页面。然后看下面的「手机扫码实测」。</p>
        </Step>
      </Section>

      <Section id="b" title="方案 B：GitHub Actions 自动构建部署" tag="推荐 · 以后每次 push 自动更新">
        <p className="mb-4 text-sm text-slate-400">仓库里已经带好了 <K>.github/workflows/deploy.yml</K>：每次推送到 main，自动安装依赖 → 跑协议端到端模拟（不通过就不发布）→ 构建 → 发布到 Pages。</p>
        <Step n={1} title="把整个项目放到仓库「根目录」">
          <p>
            <B>所有文件</B>（包含隐藏文件夹 <K>.github</K>、<K>native</K>、<K>tools</K>、<K>src</K>、<K>package.json</K>、<K>package-lock.json</K> 等）都要在仓库最外层。有命令行的话：
          </p>
          <Code
            code={`git clone https://github.com/bizuming1-ui/111.git
cd 111
# ① 删除旧的 Next.js 工程（含误提交的 native/rust/target 构建缓存）
git rm -r --quiet iphone-qr-connectivity-development
# ② 把本项目全部文件复制进当前目录（务必包含 .github 隐藏文件夹）
# ③ 提交并推送
git add -A
git commit -m "PairLink: GitHub Pages 静态版"
git push origin main`}
          />
          <Tip>
            只有网页、没有命令行？隐藏文件夹 <K>.github</K> 在 Windows/macOS 上拖拽容易被漏掉。办法：仓库页 → <B>Add file → Create new file</B>，文件名输入 <K>.github/workflows/deploy.yml</K>（输入斜杠会自动建文件夹），粘贴下面的内容，再 Commit。其余文件用 Upload files 拖拽。
          </Tip>
          <Code code={deployYml} label=".github/workflows/deploy.yml" />
        </Step>
        <Step n={2} title="把 Pages 的来源切到 GitHub Actions">
          <p>
            Settings → Pages → Build and deployment → Source 选 <B>GitHub Actions</B>。（<B>必须先做这一步</B>，否则部署任务会报 “Get Pages site failed / Not Found”。）
          </p>
        </Step>
        <Step n={3} title="看 Actions 是否变绿">
          <p>
            仓库顶部 <B>Actions</B> 标签 → 点最新的 “Deploy to GitHub Pages”。<span className="text-emerald-300">build</span> 和 <span className="text-emerald-300">deploy</span> 两个任务都打勾即成功，deploy 任务里会显示网址。红叉就点进去看日志，对照「排错手册」。
          </p>
          <p>第一次若 deploy 提示需要审批：Settings → Environments → github-pages，确认没有额外的保护规则。</p>
        </Step>
        <Step n={4} title="（可选）开启四语言验证流水线">
          <p>
            <K>.github/workflows/verify.yml</K> 会安装 Rust，执行 <K>make verify</K>：Rust 单测 → 重编 wasm → Rust/WASM、TypeScript、C、Python 四个实现对数千条用例逐行比对。可在 Actions 页手动运行。
          </p>
        </Step>
      </Section>

      <Section id="scan" title="手机扫码实测（按这个顺序，一次成功）" tag="真机">
        <Step n={1} title="先跑一次「诊断」页">
          <p>在<B>准备用来扫码的那台 iPhone</B> 上打开 <K>{url}</K> → 顶部「诊断」。看到全部绿色/黄色（无红色）再继续。红色项会直接告诉你怎么修。</p>
        </Step>
        <Step n={2} title="手机 A：生成二维码">
          <p>
            A 打开 <K>{url}</K> → 「真机连接」→ <B>生成二维码</B>。保持屏幕常亮，不要切走页面。二维码 5 分钟有效，且只能被 1 台设备使用。
          </p>
        </Step>
        <Step n={3} title="手机 B：用系统相机扫码">
          <p>
            B <B>直接打开 iPhone 自带「相机」</B> 对准 A 的屏幕 → 点击顶部弹出的链接 → Safari 打开并<B>自动连接</B>，不用先打开网站。
          </p>
          <Warn>
            <B>不要用微信/支付宝/QQ 的“扫一扫”</B>：它们会在内置浏览器里打开，常常禁用 WebRTC。若已经用了，点右上角 “…” → <B>在 Safari 中打开</B>。
          </Warn>
        </Step>
        <Step n={4} title="核对安全码">
          <p>
            连上后两台手机都会显示同一组<B>6 位数字 + 4 个图标</B>。念一遍对照：完全一致 = 没有中间人；不一致 → 立刻点「结束连接」。
          </p>
        </Step>
        <Step n={5} title="网络建议">
          <p>
            <B>两台手机连同一个 Wi-Fi 最稳</B>（走局域网直连）。跨网络（Wi-Fi ↔ 4G/5G）依赖 STUN 穿透，大多数家庭宽带可以；严格的运营商 NAT / 企业网络需要 TURN（高级设置里填写）。注意路由器的 <B>“AP 隔离 / 访客网络”</B> 会阻止同网设备互相访问。
          </p>
        </Step>
        <Tip>想先在电脑上预演？切到「模拟器」页点「一键演示」：两台虚拟 iPhone 会用和真机完全相同的代码路径走完整个流程，并在右侧显示每一条信令和每一个数据帧。</Tip>
      </Section>

      <Section id="fix" title="排错手册">
        <div className="overflow-hidden rounded-xl border border-white/5">
          <table className="w-full text-left text-xs">
            <thead className="bg-slate-800/70 text-slate-300">
              <tr>
                <th className="w-2/5 p-3">现象</th>
                <th className="p-3">原因与解决</th>
              </tr>
            </thead>
            <tbody className="divide-y divide-white/5 align-top text-slate-400">
              {(
                [
                  ["手机显示 Preview Unavailable / arena.site", "这是预览域名，只能在 arena.ai 内看。必须部署到 GitHub Pages，用 github.io 网址。"],
                  ["打开 github.io 网址是 404", "① Pages 还没开（Settings → Pages）；② 刚设置，等 1–2 分钟；③ 网址大小写要与仓库名一致：/111/；④ 方案 A 要确认 docs/index.html 在仓库最外层。"],
                  ["打开是空白页", "上传了源码的 index.html，而不是 dist/index.html（构建产物）。重新构建并上传，或改用方案 B。"],
                  ["Actions 报 Get Pages site failed / Not Found", "还没把 Pages 的 Source 设为 GitHub Actions。先设置，再点 Re-run jobs。"],
                  ["Actions 在 npm ci 步骤失败", "package-lock.json 没有一起提交。把它放进仓库，或把工作流里的 npm ci 改成 npm install。"],
                  ["扫码后卡住，提示“没有收到对方响应”", "信令中继不可达（网络拦截 ntfy.sh）或 A 已关闭页面/二维码已过期。运行「诊断」→ 看中继项；换成自建/其他 ntfy 兼容中继（高级设置），A、B 会自动使用同一个。"],
                  ["提示“点对点连接超时”", "两台手机无法直连：同一 Wi-Fi 且关闭 AP 隔离；或配置 TURN。蜂窝网络 ↔ 蜂窝网络最容易遇到。"],
                  ["提示“二维码已被另一台设备扫描过”", "设计如此：一次性。让 A 点「重新生成二维码」。"],
                  ["B 点开链接后页面是首页，没有自动连接", "多半是用了微信等内置浏览器，或地址被改写丢掉了 # 后面的密钥。请直接用系统相机扫，或到「真机连接」页粘贴完整邀请链接。"],
                  ["安全码两边不一致", "有中间人或配错了对象。立刻结束连接，重新生成二维码。"],
                  ["iPhone 上相机不识别二维码", "调亮 A 的屏幕、拉近到 15–25 cm；二维码是黑底白块反色时请别开深色反转。"],
                ] as const
              ).map(([a, b]) => (
                <tr key={a}>
                  <td className="p-3 text-slate-200">{a}</td>
                  <td className="p-3 leading-relaxed">{b}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
        <h4 className="mb-1 mt-6 text-sm font-semibold text-white">备用：自建信令中继（网络拦截 ntfy.sh 时）</h4>
        <p className="text-sm leading-relaxed text-slate-400">协议只需要一个“只存密文的公共邮箱”。任何 ntfy 兼容服务都行，一条命令就能自建（需要一台有 HTTPS 域名的机器）：</p>
        <Code code={"docker run -d --name ntfy -p 8080:80 binwiederhier/ntfy serve --base-url https://ntfy.你的域名.com\n# 用 Caddy / Nginx 反向代理并签发 HTTPS 证书，然后在本站「高级设置 → 信令中继」填入该地址"} />
      </Section>

      <Section id="arch" title="架构与改造：为什么这样设计">
        <pre className="overflow-x-auto rounded-xl bg-slate-950 p-4 text-[11px] leading-relaxed text-slate-300">{`  手机 A                                                    手机 B
 ┌────────┐   ① 二维码 = https://…/111/#j=<id>.<k>        ┌────────┐
 │ 生成 k │ ─────────────────(相机扫码)──────────────────▶ │ 读取 k │
 └───┬────┘   k 在 # 片段里：浏览器永不上传（GitHub 也看不到）  └───┬────┘
     │ ② claim / offer / answer / ice  —— 全部 AES-GCM(HKDF(k))   │
     └───────────────▶  ntfy.sh 公共邮箱（只见密文） ◀─────────────┘
     │ ③ WebRTC 数据通道（点对点）：HELLO = ECDH 公钥 + HMAC(k, 角色‖公钥)
     └────────────────── AES-256-GCM + 序号 + CRC-32 帧 ─────────────┘
       ④ 双方显示 Rust 内核算的安全码（6 位 + 4 图标）`}</pre>
        <div className="mt-5 overflow-hidden rounded-xl border border-white/5">
          <table className="w-full text-left text-xs">
            <thead className="bg-slate-800/70 text-slate-300">
              <tr>
                <th className="p-3">原仓库</th>
                <th className="p-3">本版本（质的变化）</th>
              </tr>
            </thead>
            <tbody className="divide-y divide-white/5 align-top text-slate-400">
              {(
                [
                  ["Next.js API + PostgreSQL 保存会话 → 必须有服务器", "纯静态站点 + 公共密文邮箱 → GitHub Pages 直接托管，零运维"],
                  ["数据库原子 UPDATE 保证一次性二维码", "房主仲裁：第一个通过 AES-GCM 认证的 claim 获胜，其余收到加密的 reject（已在模拟器与 Node 测试中验证）"],
                  ["信令解密失败就中止连接（公共邮箱下会被捣乱者 DoS）", "无法认证的信令一律丢弃并计数，真正的扫码者不受影响"],
                  ["运行时 fetch('/pairlink_core.wasm')（子路径部署易 404）", "WASM 以 base64 内嵌，整站 = 1 个 index.html，任意路径都能跑，且带已知答案自检"],
                  ["只能在真机上试，出错难定位", "双 iPhone 模拟器 + 协议时间线 + 攻击实验室；Node 端到端模拟 15 项检查"],
                  ["只配了 Google STUN", "多 STUN（Cloudflare/Google/Tencent）+ 可配置 TURN；每条 ICE 批量发送，避免公共中继限流"],
                  ["没有诊断", "一键诊断：HTTPS / WebCrypto / WASM / WebRTC / 中继往返 / STUN 候选"],
                ] as const
              ).map(([a, b]) => (
                <tr key={a}>
                  <td className="p-3">{a}</td>
                  <td className="p-3 text-slate-200">{b}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
        <p className="mt-4 text-xs leading-relaxed text-slate-500">
          隐私说明：中继会保存已加密的信令约 12 小时（ntfy 默认缓存），其中含你的网络地址，但没有二维码里的密钥 k 就无法解读；k 只存在于二维码和两台手机的内存里。连接建立后，所有聊天和文件只走手机之间的点对点通道，不经任何服务器。
        </p>
      </Section>

      <Section id="dev" title="本地开发与验证命令">
        <Code
          code={`npm install
npm run dev                  # 本地开发：http://localhost:5173
npm run build                # 产物：dist/index.html（单文件）

node tools/e2e-sim.mjs       # Node 端到端协议模拟：15 项检查（配对/聊天/文件/抢码/错误密钥/3 种攻击）
make test-rust               # Rust 单元测试（NIST / CRC 标准向量）
make wasm                    # 重编 Rust → WASM 并重新内嵌（需要 rustup + wasm32-unknown-unknown）
make crosscheck              # Rust/WASM = TypeScript = C = Python，逐行比对数千条用例
make verify                  # 以上全部`}
        />
      </Section>
    </div>
  );
}
