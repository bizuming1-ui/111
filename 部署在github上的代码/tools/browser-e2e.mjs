// browser-e2e.mjs - drives the REAL simulator page in headless Chromium: open /, press Run, wait for the cell, check the game iframe.
//   node tools/browser-e2e.mjs [http://127.0.0.1:3000] [--old] [--no-mirror]
// needs `playwright` (not a project dependency):  cd /tmp && npm i playwright && npx playwright install chromium
import { createRequire } from 'node:module';
const require = createRequire(process.env.PW_DIR ? process.env.PW_DIR + '/package.json' : import.meta.url);
const { chromium } = require('playwright');

const base = process.argv.slice(2).find(a => a.startsWith('http')) || 'http://127.0.0.1:3000';
const old = process.argv.includes('--old');
const noMirror = process.argv.includes('--no-mirror');
const browser = await chromium.launch({ args: ['--use-gl=angle', '--use-angle=swiftshader', '--enable-unsafe-swiftshader', '--ignore-gpu-blocklist'] });
const page = await browser.newPage({ viewport: { width: 1400, height: 900 } });
const errors = [];
page.on('pageerror', e => errors.push('pageerror: ' + e.message));
page.on('console', m => { if (m.type() === 'error') errors.push('console: ' + m.text().slice(0, 160)); });

await page.goto(base + '/', { waitUntil: 'networkidle' });
await page.waitForFunction(() => document.querySelector('textarea') && document.querySelector('textarea').value.length > 5000, null, { timeout: 20000 });
if (old) {
  await page.getByRole('button', { name: '载入原始报错版' }).click();
  await page.waitForFunction(() => document.querySelector('textarea').value.includes('v13 Zenith loader'), null, { timeout: 10000 });
}
if (noMirror) await page.getByLabel('本站镜像优先').uncheck();
const codeLen = await page.evaluate(() => document.querySelector('textarea').value.length);
console.log('code in editor:', codeLen, 'chars | mirror:', !noMirror, '| cell:', old ? 'ORIGINAL (broken)' : 'fixed');
await page.getByRole('button', { name: '▶ 运行' }).click();
const t0 = Date.now();
await page.waitForFunction(() => /完成|出错|失败/.test(document.body.innerText.match(/(空闲|完成|出错|失败|已停止|运行中…|正在启动[^\n]*)/)?.[0] || ''), null, { timeout: 240000 }).catch(() => {});
console.log('finished in', ((Date.now() - t0) / 1000).toFixed(1), 's');
const text = await page.evaluate(() => document.body.innerText);
const status = text.match(/(完成|出错|失败)/)?.[0];
console.log('status:', status);
// the game tab is selected automatically on success
const frame = page.locator('iframe[title="game"]');
const hasGame = (await frame.count()) > 0;
console.log('game iframe present:', hasGame);
let gameInfo = null;
if (hasGame) {
  const handle = await frame.elementHandle();
  const f = await handle.contentFrame();
  await page.waitForTimeout(8000);
  gameInfo = await f.evaluate(() => ({
    canvases: document.querySelectorAll('canvas').length,
    title: document.title,
    text: document.body.innerText.slice(0, 160).replace(/\s+/g, ' '),
    gl: (() => { try { const c = document.createElement('canvas'); return !!(c.getContext('webgl2') || c.getContext('webgl')); } catch (e) { return false; } })(),
  })).catch(e => ({ error: String(e) }));
  console.log('game frame:', JSON.stringify(gameInfo));
}
await page.evaluate(() => [...document.querySelectorAll('button')].find(b => b.textContent === '控制台').click());   // leaves the (software-WebGL) game tab; a JS click, because the busy game frame starves Playwright's stability check
await page.waitForTimeout(500);
await page.screenshot({ path: '/tmp/sim-shot.png', timeout: 15000 }).catch(() => console.log('(screenshot skipped)'));
const con = await page.evaluate(() => document.body.innerText);
console.log(con.split('\n').filter(l => /^\[v13|running:|done in|OSError|Traceback|Error/.test(l)).slice(0, 14).join('\n'));
console.log('page errors:', errors.length ? errors.slice(0, 5) : 'none');
await browser.close();
process.exit(status === '完成' && hasGame ? 0 : 1);
