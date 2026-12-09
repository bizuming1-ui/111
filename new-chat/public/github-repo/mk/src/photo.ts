// photo.ts - 16K photo-mode planner (TypeScript). tsc compiles it when present, otherwise the build strips the types.
interface PhotoPlan { w: number; h: number; tile: number; cols: number; rows: number; tiles: number; ramMB: number; }
function planPhoto(width: number, aspect: number, maxTex: number, ramGB: number): PhotoPlan {
  const areaLimit: number = ramGB >= 8 ? 268000000 : ramGB >= 4 ? 134000000 : 33000000;
  let w: number = Math.max(1280, Math.round(width));
  let h: number = Math.round(w / aspect);
  while (w * h > areaLimit && w > 1280) { w = Math.round(w * 0.92); h = Math.round(w / aspect); }
  const tile: number = Math.max(256, Math.min(1536, maxTex));
  const cols: number = Math.ceil(w / tile);
  const rows: number = Math.ceil(h / tile);
  return { w: w, h: h, tile: tile, cols: cols, rows: rows, tiles: cols * rows, ramMB: Math.round(w * h * 4 / 1048576) };
}
