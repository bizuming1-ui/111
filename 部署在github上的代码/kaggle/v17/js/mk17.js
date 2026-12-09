/* ================= MineKaggle v17 "Lumen" :: post-grade variant + live A/B switch (page JavaScript) =================
   Sits on the untouched v11 core + v13..v16 layers. The only thing it adds to the renderer is ONE extra variant of the existing post program
   (same shader source, `#define V17 1` switches the Lumen block on). Fail-safe chain:
     Kaggle build : glslangValidator (downloaded by the loader) checks the V17 variant as GLSL ES 1.00 -> a rejected shader is never shipped
     page         : the driver compiles the V17 variant; on any error the exact v10 post program (v16 look) is used
     player       : F8 flips between the Lumen look and the v16 look at run time (A/B), the choice is kept in localStorage
   Strengths are injected by the loader (CONFIG17["LOOK"]); defaults below. */
const MK17 = (() => {
  const C = Object.assign({
    on: true, hotkey: true, toast: true,
    radius: 6.0,        /* clarity radius in scene pixels (scaled with the supersampling factor) */
    clarity: 0.30,      /* local contrast, 0 = off */
    vibrance: 0.16,     /* lifts dull colours */
    aces: 0.16,         /* ACES shoulder blended into presets that have no 4K / 8K grade */
    halo: 0.70,         /* warm halation of the wide bloom */
    tone: 1.00          /* split-tone dose */
  }, /*__MK17_CFG__*/{});
  const S = {state: 'idle', p17: null, p0: null, shown: false, err: ''};
  const f = v => Number(v).toFixed(4);
  function defs() {
    return '#define V17 1\n#define V17_RADIUS ' + f(C.radius) + '\n#define V17_CLARITY ' + f(C.clarity) + '\n#define V17_VIBRANCE ' + f(C.vibrance) +
      '\n#define V17_ACES ' + f(C.aces) + '\n#define V17_HALO ' + f(C.halo) + '\n#define V17_TONE ' + f(C.tone) + '\n';
  }
  let pref = null; try { pref = localStorage.getItem('mk17.look'); } catch (e) { /* private mode */ }
  if (pref === 'off') C.on = false;
  /* called by the v10 post builder: returns the V17 program or null (-> caller builds the plain v10 program) */
  function post(r, V6D) {
    S.p17 = S.p0 = null;
    try {
      const p = r.prog(VS_POST, FS_POST, ['aP'], V6D + '#define V10 1\n' + defs());
      S.p17 = p; S.state = C.on ? 'on' : 'ready';
      if (!C.on) return null;                       /* player switched it off last time: start on the v16 look, F8 brings it back */
      r.v17 = true; return p;
    } catch (e) { S.state = 'rejected'; S.err = String((e && e.message) || e).slice(0, 160); console.warn('[v17] Lumen post variant rejected -> v10 post', e); return null; }
  }
  function toggle() {
    const r = G.renderer; if (!r || !r.pPost || !S.p17) return;
    const V6D = '#define V6 1\n';
    if (r.pPost === S.p17) {
      if (!S.p0) { try { S.p0 = r.prog(VS_POST, FS_POST, ['aP'], V6D + '#define V10 1\n'); } catch (e) { console.warn('[v17] v10 post unavailable', e); return; } }
      r.pPost = S.p0; r.v17 = false; S.state = 'ready'; C.on = false;
    } else { r.pPost = S.p17; r.v17 = true; S.state = 'on'; C.on = true; }
    try { localStorage.setItem('mk17.look', C.on ? 'on' : 'off'); } catch (e) { /* ignore */ }
    if (C.toast && typeof HUD !== 'undefined') HUD.toast('v17 Lumen ' + (C.on ? 'ON · 局部对比 / 自然饱和 / 电影肩部' : 'OFF · v16 画面') + '  (F8)', 2200);
  }
  addEventListener('keydown', e => {
    if (e.code === 'F8' && C.hotkey && typeof G !== 'undefined' && G.renderer) { e.preventDefault(); e.stopPropagation(); toggle(); }
  }, true);
  /* one hint when the first frame is up */
  const iv = setInterval(() => {
    if (typeof G === 'undefined' || !G.playing) return;
    clearInterval(iv);
    if (!S.shown && S.state !== 'idle') { S.shown = true; if (C.toast && typeof HUD !== 'undefined') HUD.toast(S.state === 'rejected' ? 'v17 Lumen: 此显卡拒绝了新着色器，已自动使用 v16 画面' : 'v17 Lumen: 按 F8 对比新旧画面', 4200); }
  }, 700);
  return {C, S, post, toggle, defs, get on() { return C.on && S.state === 'on'; }};
})();
