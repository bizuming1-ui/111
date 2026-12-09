/* ================= MineKaggle v16 "Vanguard" :: pickup / drop / throughput (page JavaScript) =================
   Sits on the untouched v11 core. Every function falls back to the exact v11 behaviour when MK16.on is false.
   - hold Q          : first press = v11 (one item). Keep holding: after qDelay the rate ramps qBase -> qMax items / s.  Ctrl+Q = whole stack.
   - pickup          : grab radius 0.95 -> `grab` blocks, magnet 1.6 -> `magnet` blocks, eased pull up to `pullMax` blocks / s, fresh-drop delay 0.5 s -> `delay` s.
                       The magnet only pulls what fits in your inventory, and never pulls what you just threw (until you walk away from the spot).
   - entity budget   : identical drops lying together are merged (nothing is lost: v11 silently deleted the OLDEST drop above 250), only the nearest `drawMax` are drawn.
   Config is injected by the loader (CONFIG16["GAME"]); defaults below. */
const MK16 = (() => {
  const C = Object.assign({
    on: true,
    magnet: 7.5, grab: 1.75, delay: 0.12, pullMin: 7, pullMax: 34, ramp: 0.10,
    qDelay: 0.28, qBase: 8, qMax: 40, qRamp: 42, throwSpeed: 5, stackSpeed: 6.5,
    mergeR: 1.6, mergeEvery: 0.35, dropCap: 640, drawMax: 140, drawDist: 72, walkAway: 2.5,
    toast: true
  }, /*__MK16_CFG__*/{});
  const Q = {held: 0, acc: 0, last: null, lastT: 0};
  const S = {merged: 0, picked: 0, thrown: 0, pulled: 0, cullDraw: 0, shown: false, popT: 0, mergeAcc: 0};
  function pop() { const t = performance.now(); if (t - S.popT > 55) { S.popT = t; G.sfx && G.sfx('pop', 0.3); } }
  function collect(d) {
    const left = G.inv.add(d.id, d.n, d.d);
    if (left < d.n) { pop(); G.invChanged && G.invChanged(); S.picked += d.n - left; }
    d.n = left; if (left <= 0) d.dead = true;
  }
  /* returns true when v11's own pickup code must be skipped */
  function pickup(d, dt) {
    if (!C.on) return false;
    const p = G.player; if (p.dead) return true;
    if (d.delay > 0) return true;
    const dx = p.x - d.x, dz = p.z - d.z, dy = p.y + 0.9 - d.y, d2 = dx * dx + dz * dz + dy * dy;
    if (d.noPick) {                                    /* thrown by the player: stays put until the player has walked away from the throw spot */
      if (Math.hypot(p.x - d.px, p.z - d.pz) > C.walkAway) d.noPick = false; else return true;
    }
    if (d2 > C.magnet * C.magnet) { d.mag = 0; return true; }
    if (G.inv.room(d.id) <= 0) { d.mag = 0; return true; }
    const dist = Math.sqrt(d2) || 1e-6;
    if (dist < C.grab) { collect(d); return true; }
    const k = 1 - dist / C.magnet, sp = C.pullMin + (C.pullMax - C.pullMin) * k * k;
    d.mag = Math.min(1, (d.mag || 0) + dt / C.ramp);   /* smooth start: no snap, no gravity / friction fight */
    const m = sp * d.mag / dist; d.vx = dx * m; d.vy = dy * m; d.vz = dz * m; S.pulled++;
    return true;
  }
  function mergeTick(dt) {
    S.mergeAcc += dt; if (S.mergeAcc < C.mergeEvery) return; S.mergeAcc = 0;
    const L = G.drops; if (L.length < 3) return;
    const grid = new Map(), cs = C.mergeR;
    for (const d of L) {
      if (d.dead || d.delay > 0 || d.noPick || d.age < 0.6) continue;
      const ms = maxStack(d.id); if (ms <= 1 || d.n >= ms) continue;
      const key = d.id + ':' + d.d + ':' + Math.floor(d.x / cs) + ':' + Math.floor(d.y / cs) + ':' + Math.floor(d.z / cs), t = grid.get(key);
      if (!t) { grid.set(key, d); continue; }
      const m = Math.min(ms - t.n, d.n); t.n += m; d.n -= m; S.merged += m;
      if (d.n <= 0) d.dead = true;
      if (t.n >= ms) grid.delete(key);
    }
  }
  function throwItems(n, spd) {
    const s = G.inv.heldStack(); if (!s) return 0;
    n = Math.min(n, s.n); if (n <= 0) return 0;
    const p = G.player, dir = lookDir(p), now = performance.now(), ms = maxStack(s.id);
    let dr = Q.last;
    if (dr && !dr.dead && dr.id === s.id && dr.delay > 0.5 && now - Q.lastT < 150 && G.drops[G.drops.length - 1] === dr && dr.n + n <= ms) {
      dr.n += n;                                        /* a burst becomes ONE entity instead of dozens */
    } else {
      G.dropItem(p.x + dir[0] * 0.6, p.eye() - 0.3, p.z + dir[2] * 0.6, s.id, n, s.d);
      dr = G.drops[G.drops.length - 1]; if (!dr) return 0;
      const j = (Math.random() - 0.5) * 0.9, c = Math.cos(j), sn = Math.sin(j), sp = spd || C.throwSpeed;
      dr.vx = (dir[0] * c - dir[2] * sn) * sp; dr.vz = (dir[0] * sn + dir[2] * c) * sp; dr.vy = 2; dr.delay = 1.2;
      dr.noPick = true; dr.px = p.x; dr.pz = p.z;
      Q.last = dr; Q.lastT = now;
    }
    G.inv.useSelected(n); S.thrown += n;
    return n;
  }
  function throwStack() {
    if (!C.on) return false;
    const s = G.inv.heldStack(); if (!s) return true;
    const n = s.n, ms = maxStack(s.id); Q.last = null;
    throwItems(Math.min(n, ms), C.stackSpeed); HUD.refreshHotbar(); return true;
  }
  function tick(dt) {
    if (!C.on) return;
    const p = G.player; if (!p || p.dead) return;
    if (!S.shown && G.playing) { S.shown = true; if (C.toast) HUD.toast('v16 Vanguard: 长按 Q 连续丢弃 · Ctrl+Q 整组 · 拾取范围 ' + C.magnet + ' 格', 4200); }
    mergeTick(dt);
    const k = G.keys;
    if (k.KeyQ && !G.screenOpen && !G.paused) {
      Q.held += dt;
      if (Q.held > C.qDelay) {
        const rate = Math.min(C.qMax, C.qBase + (Q.held - C.qDelay) * C.qRamp);
        Q.acc += rate * dt; const n = Q.acc | 0;
        if (n > 0) { Q.acc -= n; if (throwItems(n) > 0) HUD.refreshHotbar(); }
      }
    } else { Q.held = 0; Q.acc = 0; }
  }
  function drawDrops(rr) {
    const p = G.player, md = C.drawDist * C.drawDist; let n = 0;
    for (const d of G.drops) {
      const dx = d.x - p.x, dz = d.z - p.z;
      if (dx * dx + dz * dz > md) continue;
      if (n++ >= C.drawMax) { S.cullDraw++; break; }
      d.draw(rr);
    }
  }
  return {C, S, Q, pickup, tick, throwStack, throwItems, drawDrops, get on() { return C.on; }, set on(v) { C.on = !!v; }};
})();

