/*MK12-PACK-BEGIN*/
/* ======================================================================================================
   v12 "Prism": GitHub resource pack.  The v9 photoreal materials are synthesised per texel on YOUR main thread at every start
   (about 80 tiles x up to 192^2 texels).  Prism moves that work offline: tools/bake_pack.js runs the game's OWN synthesiser
   at 2x supersampling (anti-aliased detail, smoother normals), box-filters it down and stores the result in a few small
   bundles on GitHub.  The page downloads the bundle ITSELF (from the player's browser, so a Kaggle kernel without Internet is fine),
   verifies it and drops the pixels into the atlas.  Nothing about tile names, UV layout, atlas geometry, meshing, saves or
   multiplayer changes.  Every step is optional and self-checked:
     - the pack must have been baked from exactly the same 16 px art (FNV-1a of the art atlas)      -> else ignored
     - bundle byte length + SHA-256 (when crypto.subtle exists) + FNV-1a of every tile              -> else tile / bundle ignored
     - the colour identity test of v9 (mean colour within 30 / 255 of the art)                      -> else that tile is synthesised
     - download never blocks the game for longer than PACK_WAIT_MS; a late bundle swaps the atlas in without a restart
   Offline, blocked or tampered => the exact v11 procedural materials, as before.
   ====================================================================================================== */
const PACK = (() => {
  const W = typeof window !== 'undefined' ? window : globalThis, cfg = (W.__MK && W.__MK.pack) || {};
  const S = {rev: 0, levels: {}, pend: {}, man: null, manP: null, base: '', log: [], ls: [], name: cfg.name || 'prism-ssaa', tiles: 0, ms: 0};
  S.enabled = !!cfg.enabled && typeof DecompressionStream !== 'undefined' && typeof fetch === 'function' && typeof Blob !== 'undefined';
  const note = m => { S.log.push(m); if (S.log.length > 60) S.log.shift(); try { console.info('[pack] ' + m); } catch (e) {} };
  const fnv = (u8, h) => { h = h === undefined ? 0x811c9dc5 : h; for (let i = 0; i < u8.length; i++) h = Math.imul(h ^ u8[i], 16777619); return h >>> 0; };
  const artFnv = () => fnv(ATLAS.getContext('2d').getImageData(0, 0, 256, 256).data);
  const bases = () => (cfg.bases || []).map(b => String(b).replace(/\/+$/, ''));
  async function get(url, ms, kind) {
    const ac = typeof AbortController !== 'undefined' ? new AbortController() : null, t = setTimeout(() => { if (ac) ac.abort(); }, ms);
    try {
      const r = await fetch(url, {signal: ac ? ac.signal : undefined, credentials: 'omit', mode: 'cors'});
      if (!r.ok) throw new Error('HTTP ' + r.status);
      return kind === 'json' ? await r.json() : new Uint8Array(await r.arrayBuffer());
    } finally { clearTimeout(t); }
  }
  async function sha256hex(u8) {
    try { const d = await crypto.subtle.digest('SHA-256', u8); return Array.from(new Uint8Array(d), x => x.toString(16).padStart(2, '0')).join(''); } catch (e) { return ''; }
  }
  function manifest() {
    if (S.manP) return S.manP;
    return S.manP = (async () => {
      const art = artFnv();
      for (const b of bases()) {
        try {
          const m = await get(b + '/' + S.name + '/pack.json', cfg.manifestMs || 6000, 'json');
          if (!m || m.v !== 1 || !m.levels) throw new Error('not a v1 manifest');
          if ((m.art >>> 0) !== art) { note('ignored ' + b + ': baked for other 16 px art (' + (m.art >>> 0).toString(16) + ' != ' + art.toString(16) + ')'); continue; }
          S.man = m; S.base = b; note('manifest ' + m.name + ' ' + m.version + ' <- ' + b); return m;
        } catch (e) { note('manifest ' + b + ' : ' + (e && e.message || e)); }
      }
      return null;
    })();
  }
  async function loadLevel(C) {
    const m = await manifest(); if (!m) return null;
    const lv = m.levels[String(C)]; if (!lv) { note('pack has no ' + C + ' px level'); return null; }
    for (const b of [S.base].concat(bases().filter(x => x !== S.base))) {
      try {
        const t0 = Date.now(), z = await get(b + '/' + S.name + '/' + lv.file, cfg.bundleMs || 120000, 'bin');
        if (lv.bytes && z.length !== lv.bytes) throw new Error('size ' + z.length + ' != ' + lv.bytes);
        if (lv.sha256) { const h = await sha256hex(z); if (h && h !== lv.sha256) throw new Error('SHA-256 mismatch'); }
        const raw = new Uint8Array(await new Response(new Blob([z]).stream().pipeThrough(new DecompressionStream('deflate'))).arrayBuffer());
        const hl = new DataView(raw.buffer, raw.byteOffset, raw.byteLength).getUint32(0, true), hdr = JSON.parse(new TextDecoder().decode(raw.subarray(4, 4 + hl)));
        if (hdr.C !== C || hdr.art >>> 0 !== artFnv()) throw new Error('bundle header mismatch');
        const n2 = C * C, per = n2 * 9, tiles = new Map(); let off = 4 + hl, bad = 0;
        for (const [ti, sum] of hdr.tiles) {
          const seg = raw.subarray(off, off + per); off += per;
          if (seg.length !== per || fnv(seg) !== (sum >>> 0)) { bad++; continue; }
          tiles.set(ti, {alb: seg.subarray(0, n2 * 4), nrm: seg.subarray(n2 * 4, n2 * 8), hgt: seg.subarray(n2 * 8, n2 * 9)});
        }
        S.tiles = tiles.size; S.ms = Date.now() - t0;
        note('level ' + C + ' px: ' + tiles.size + ' tiles verified' + (bad ? ', ' + bad + ' rejected' : '') + ' | ' + (z.length / 1048576).toFixed(2) + ' MB in ' + S.ms + ' ms <- ' + b);
        return tiles.size ? {C, tiles} : null;
      } catch (e) { note('level ' + C + ' <- ' + b + ' : ' + (e && e.message || e)); }
    }
    return null;
  }
  function want(C) {
    if (!S.enabled) return Promise.resolve(null);
    if (S.levels[C]) return Promise.resolve(S.levels[C]);
    if (!S.pend[C]) S.pend[C] = loadLevel(C).then(L => {
      S.levels[C] = L || false;
      if (L) { S.rev++; for (const f of S.ls) { try { f(C); } catch (e) { console.warn(e); } } }
      return L;
    }).catch(e => { S.levels[C] = false; note('failed: ' + e); return null; });
    return S.pend[C];
  }
  return {S, fnv, artFnv, want, warm: () => (S.enabled ? manifest() : Promise.resolve(null)), get: C => S.levels[C] || null,
          get enabled() { return S.enabled; }, get rev() { return S.rev; }, listen: f => { S.ls.push(f); }, log: () => S.log.slice()};
})();
/* copies one verified pack tile into the atlas (content + replicated gutter, exactly like the synthesiser's own write loop).
   returns false (tile is synthesised instead) when the pack tile fails the v9 colour-identity test against the 16 px art */
function packApply(pt, C, G, cell, N, tx, ty, alb, nrm, hgt, ar, ag, ab) {
  const a = pt.alb, n2 = C * C; let sr = 0, sg = 0, sb = 0, n = 0;
  for (let k = 0; k < n2; k++) if (a[k * 4 + 3] > 127) { sr += a[k * 4]; sg += a[k * 4 + 1]; sb += a[k * 4 + 2]; n++; }
  if (!n || Math.abs(sr / n - ar) > 30 || Math.abs(sg / n - ag) > 30 || Math.abs(sb / n - ab) > 30) return false;
  for (let Y = 0; Y < cell; Y++) {
    const cy = Math.min(C - 1, Math.max(0, Y - G));
    for (let X = 0; X < cell; X++) {
      const cx = Math.min(C - 1, Math.max(0, X - G)), s = cy * C + cx, d = (ty * cell + Y) * N + tx * cell + X, s4 = s * 4, d4 = d * 4;
      alb[d4] = a[s4]; alb[d4 + 1] = a[s4 + 1]; alb[d4 + 2] = a[s4 + 2]; alb[d4 + 3] = a[s4 + 3];
      nrm[d4] = pt.nrm[s4]; nrm[d4 + 1] = pt.nrm[s4 + 1]; nrm[d4 + 2] = pt.nrm[s4 + 2]; nrm[d4 + 3] = pt.nrm[s4 + 3];
      hgt[d] = pt.hgt[s];
    }
  }
  return true;
}
/*MK12-PACK-END*/
