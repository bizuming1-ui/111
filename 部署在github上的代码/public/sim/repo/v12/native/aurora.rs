// ============================================================================================
//  aurora.rs  -  MineKaggle v12 "Aurora" material-pack generator (Rust, no crates, no libm)
// --------------------------------------------------------------------------------------------
//  Offline heavy-weight twin of the in-page v9 material synthesiser.  It reads the EXACT 16x16 art of every
//  tile (art16.bin, produced by tools/extract_art.js) and bakes, per opaque material tile:
//      albedo  RGB   128x128   (art colour identity kept: mean colour is corrected to the art's mean)
//      height  u8    128x128   (feeds parallax occlusion mapping + normal map in the page)
//      specular u8   128x128   (per-texel gloss: ore glints, ice, wet pebbles, metal facets ...)
//  Why offline?  The page may only spend a few hundred ms per tile; here we can afford
//    * domain-warped art sampling  -> chiselled, organic edges instead of blocky bilinear edges
//    * 8-direction horizon-scan ambient occlusion instead of a box-blur cavity term
//    * multi-scale fBm + Voronoi + anisotropic grain per material family
//  Determinism: ONLY + - * / sqrt floor are used (all IEEE-754 exact), no sin / cos / pow / exp, so every machine
//  produces the byte-identical pack.  The Python loader can therefore re-generate the pack on Kaggle and compare
//  its SHA-256 with the one published on GitHub  (CONFIG12["REGEN_CHECK"]).
//  usage:  rustc -O --edition 2021 aurora.rs -o aurora && ./aurora art16.bin out.raw
// ============================================================================================
use std::{env, fs};

const CORE: usize = 128;
type F = f32;

// ---------------------------------------------------------------- hashing / noise (tile-able)
#[inline]
fn h32(x: i32, y: i32, s: u32) -> u32 {
    let mut h = (x as u32).wrapping_mul(73856093) ^ (y as u32).wrapping_mul(19349663) ^ s.wrapping_mul(83492791);
    h = h.wrapping_mul(0x9E3779B1);
    h ^= h >> 15;
    h = h.wrapping_mul(0x85EBCA6B);
    h ^= h >> 13;
    h
}
#[inline]
fn hf(x: i32, y: i32, s: u32) -> F { (h32(x, y, s) >> 8) as F / 16777216.0 }
#[inline]
fn quint(t: F) -> F { t * t * t * (t * (t * 6.0 - 15.0) + 10.0) }
#[inline]
fn smooth(a: F, b: F, x: F) -> F { let t = ((x - a) / (b - a)).max(0.0).min(1.0); t * t * (3.0 - 2.0 * t) }
#[inline]
fn lerp(a: F, b: F, t: F) -> F { a + (b - a) * t }
#[inline]
fn tri(x: F) -> F { let f = x - x.floor(); 1.0 - (f * 2.0 - 1.0).abs() } // triangle wave 0..1, period 1

fn vn(u: F, v: F, px: i32, py: i32, s: u32) -> F {
    let x = u * px as F;
    let y = v * py as F;
    let xf = x.floor();
    let yf = y.floor();
    let (fx, fy) = (quint(x - xf), quint(y - yf));
    let (xi, yi) = (xf as i32, yf as i32);
    let x0 = xi.rem_euclid(px);
    let y0 = yi.rem_euclid(py);
    let (x1, y1) = ((x0 + 1) % px, (y0 + 1) % py);
    let (a, b, c, d) = (hf(x0, y0, s), hf(x1, y0, s), hf(x0, y1, s), hf(x1, y1, s));
    a + (b - a) * fx + (c - a) * fy + (a - b - c + d) * fx * fy
}
fn fbm(u: F, v: F, f: i32, oct: u32, s: u32) -> F { fbma(u, v, f, f, oct, s) }
fn fbma(u: F, v: F, fx: i32, fy: i32, oct: u32, s: u32) -> F {
    let (mut sum, mut amp, mut tot, mut ax, mut ay) = (0.0, 1.0, 0.0, fx, fy);
    for o in 0..oct {
        sum += amp * vn(u, v, ax, ay, s.wrapping_add(o * 31));
        tot += amp;
        amp *= 0.5;
        ax *= 2;
        ay *= 2;
    }
    sum / tot
}
/// tile-able Voronoi: (F1, F2, cell id 0..1)
fn vor(u: F, v: F, n: i32, s: u32) -> (F, F, F) {
    let (x, y) = (u * n as F, v * n as F);
    let (xi, yi) = (x.floor() as i32, y.floor() as i32);
    let (mut f1, mut f2, mut id) = (9.0 as F, 9.0 as F, 0.0 as F);
    for j in -1..=1 {
        for i in -1..=1 {
            let (cx, cy) = (xi + i, yi + j);
            let (wx, wy) = (cx.rem_euclid(n), cy.rem_euclid(n));
            let px = cx as F + 0.12 + 0.76 * hf(wx, wy, s);
            let py = cy as F + 0.12 + 0.76 * hf(wx, wy, s.wrapping_add(101));
            let (dx, dy) = (px - x, py - y);
            let d = (dx * dx + dy * dy).sqrt();
            if d < f1 { f2 = f1; f1 = d; id = hf(wx, wy, s.wrapping_add(202)); } else if d < f2 { f2 = d; }
        }
    }
    (f1, f2, id)
}

// ---------------------------------------------------------------- 16 px art sampler (Catmull-Rom, wrap / clamp per axis)
struct Art { px: [[F; 3]; 256], wx: bool, wy: bool }
impl Art {
    fn at(&self, x: i32, y: i32) -> [F; 3] {
        let xx = if self.wx { x.rem_euclid(16) } else { x.max(0).min(15) };
        let yy = if self.wy { y.rem_euclid(16) } else { y.max(0).min(15) };
        self.px[(yy * 16 + xx) as usize]
    }
    fn sample(&self, u: F, v: F) -> [F; 3] {
        let (x, y) = (u * 16.0 - 0.5, v * 16.0 - 0.5);
        let (xf, yf) = (x.floor(), y.floor());
        let (tx, ty) = (x - xf, y - yf);
        let (xi, yi) = (xf as i32, yf as i32);
        let cr = |t: F| -> [F; 4] {
            let (t2, t3) = (t * t, t * t * t);
            [0.5 * (-t3 + 2.0 * t2 - t), 0.5 * (3.0 * t3 - 5.0 * t2 + 2.0), 0.5 * (-3.0 * t3 + 4.0 * t2 + t), 0.5 * (t3 - t2)]
        };
        let (wx, wy) = (cr(tx), cr(ty));
        let mut o = [0.0 as F; 3];
        for j in 0..4 {
            for i in 0..4 {
                let p = self.at(xi + i as i32 - 1, yi + j as i32 - 1);
                let w = wx[i] * wy[j];
                o[0] += p[0] * w; o[1] += p[1] * w; o[2] += p[2] * w;
            }
        }
        [o[0].max(0.0).min(255.0), o[1].max(0.0).min(255.0), o[2].max(0.0).min(255.0)]
    }
}
fn lum(c: [F; 3]) -> F { 0.299 * c[0] + 0.587 * c[1] + 0.114 * c[2] }
fn sq(x: F) -> F { x * x }

// ---------------------------------------------------------------- material table
#[derive(Clone, Copy, PartialEq)]
enum K { Rock, Ore, Brick, Earth, Grass, GSide, Sand, Gravel, Snow, Ice, Bark, Rings, Planks, Strata, Metal }
struct M { name: &'static str, k: K, keep: F, wx: bool, wy: bool, d: F, a: F, warp: F, ao: F, rl: F, sp: F, ore: [F; 2] }
const fn m(name: &'static str, k: K, keep: F, wx: bool, wy: bool, d: F, a: F, warp: F, ao: F, rl: F, sp: F) -> M { M { name, k, keep, wx, wy, d, a, warp, ao, rl, sp, ore: [0.0, 0.0] } }
const fn ore(name: &'static str, o0: F, o1: F) -> M { M { name, k: K::Ore, keep: 1.0, wx: false, wy: false, d: 0.070, a: 0.22, warp: 0.030, ao: 0.65, rl: 1.0, sp: 26.0, ore: [o0, o1] } }

const MATS: &[M] = &[
    m("stone", K::Rock, 0.55, true, true, 0.060, 0.30, 0.020, 0.55, 1.0, 26.0),
    m("smooth_stone", K::Rock, 0.50, true, true, 0.020, 0.12, 0.010, 0.30, 0.4, 60.0),
    m("bedrock", K::Rock, 0.80, true, true, 0.090, 0.36, 0.030, 0.70, 1.2, 30.0),
    m("obsidian", K::Rock, 0.70, true, true, 0.030, 0.16, 0.020, 0.30, 0.6, 205.0),
    m("cobble", K::Brick, 1.0, false, false, 0.080, 0.24, 0.035, 0.80, 1.1, 28.0),
    m("mossy", K::Brick, 1.0, false, false, 0.080, 0.26, 0.035, 0.80, 1.1, 24.0),
    m("coal_block", K::Rock, 1.0, false, false, 0.040, 0.20, 0.020, 0.50, 0.7, 90.0),
    ore("coal_ore", 0.55, 120.0),
    ore("iron_ore", 0.95, 215.0),
    ore("gold_ore", 1.35, 240.0),
    ore("diamond_ore", 1.60, 250.0),
    m("bricks", K::Brick, 1.0, false, false, 0.050, 0.20, 0.020, 0.80, 0.9, 30.0),
    m("bricks_mossy", K::Brick, 1.0, false, false, 0.050, 0.22, 0.020, 0.80, 0.9, 26.0),
    m("bricks_cracked", K::Brick, 1.0, false, false, 0.050, 0.22, 0.025, 0.80, 0.9, 30.0),
    m("bricks_chiseled", K::Brick, 1.0, false, false, 0.050, 0.18, 0.015, 0.80, 0.9, 34.0),
    m("sandstone_cut", K::Strata, 0.90, false, false, 0.030, 0.14, 0.015, 0.40, 0.6, 30.0),
    m("sandstone_chiseled", K::Strata, 0.90, false, false, 0.030, 0.14, 0.015, 0.40, 0.6, 30.0),
    m("sandstone_side", K::Strata, 0.80, true, false, 0.040, 0.16, 0.020, 0.40, 0.7, 30.0),
    m("dirt", K::Earth, 0.50, true, true, 0.070, 0.26, 0.030, 0.60, 1.0, 16.0),
    m("grass_top", K::Grass, 0.55, true, true, 0.060, 0.30, 0.030, 0.60, 1.0, 18.0),
    m("grass_side", K::GSide, 1.0, true, false, 0.060, 0.26, 0.050, 0.60, 1.0, 18.0),
    m("sand", K::Sand, 0.45, true, true, 0.030, 0.12, 0.030, 0.30, 0.5, 34.0),
    m("sandstone_top", K::Sand, 0.60, true, true, 0.030, 0.12, 0.030, 0.30, 0.5, 34.0),
    m("gravel", K::Gravel, 0.40, true, true, 0.090, 0.30, 0.020, 0.80, 1.2, 46.0),
    m("snow", K::Snow, 0.40, true, true, 0.030, 0.08, 0.030, 0.30, 0.4, 70.0),
    m("ice", K::Ice, 0.85, true, true, 0.020, 0.10, 0.030, 0.25, 0.4, 235.0),
    m("log_side", K::Bark, 0.70, true, false, 0.070, 0.30, 0.025, 0.65, 1.0, 30.0),
    m("log_top", K::Rings, 0.85, false, false, 0.020, 0.16, 0.020, 0.40, 0.5, 36.0),
    m("planks", K::Planks, 1.0, false, false, 0.035, 0.14, 0.015, 0.55, 0.6, 42.0),
    m("gold_block", K::Metal, 1.0, false, false, 0.020, 0.10, 0.015, 0.35, 0.4, 250.0),
    m("iron_block", K::Metal, 1.0, false, false, 0.020, 0.10, 0.015, 0.35, 0.4, 235.0),
    m("diamond_block", K::Metal, 1.0, false, false, 0.030, 0.16, 0.020, 0.40, 0.6, 252.0),
];

struct Px { m: F, t: [F; 3], h: F, sp: F }

fn detail(mat: &M, u: F, v: F, cf: [F; 3], seed: u32) -> Px {
    let a = mat.a;
    let g = (CORE / 2) as i32;
    let cz = CORE as F;
    let mut p = Px { m: 1.0, t: [1.0, 1.0, 1.0], h: 0.5, sp: mat.sp };
    match mat.k {
        K::Rock | K::Ore | K::Brick => {
            let f1 = fbm(u, v, 4, 5, seed);
            let f2 = fbm(u, v, 11, 3, seed + 5);
            let gr = vn(u, v, g, g, seed + 3);
            let (a1, a2, id) = vor(u, v, 5, seed + 9);
            let e = a2 - a1;
            let vein = if id > 0.42 { 1.0 - smooth(0.0, 0.08, e) } else { 0.0 };
            let crk = vein * if mat.k == K::Brick { 0.25 } else { 0.55 };
            let st = tri((v + 0.07 * f1) * 3.0 + u * 0.35); // warped, tilted strata
            p.h = f1 * 0.45 + f2 * 0.25 + gr * 0.15 + st * 0.08 - crk * 0.35;
            p.m = 1.0 + (f1 - 0.5) * a * 1.5 + (f2 - 0.5) * a * 0.8 + (gr - 0.5) * a * 0.9 + (st - 0.5) * a * 0.18 - crk * 0.28;
            let fl = hf((u * cz) as i32, (v * cz) as i32, seed + 77); // mineral flecks
            if fl > 0.992 { p.m *= 1.25; p.sp = p.sp.max(150.0); }
            if mat.k == K::Ore {
                let d = (sq(cf[0] - 125.0) + sq(cf[1] - 125.0) + sq(cf[2] - 125.0)).sqrt();
                let ore = smooth(55.0, 95.0, d);
                let (b1, _b2, bid) = vor(u, v, 11, seed + 41);
                let q = mat.ore[0].min(1.0);
                let facet = 0.88 + bid * 0.24 * q + (0.5 - b1) * 0.22 * q;
                p.m *= lerp(1.0, facet, ore);
                p.h += ore * (0.22 + bid * 0.12);
                p.sp = lerp(p.sp, mat.ore[1] * (0.7 + 0.3 * bid), ore);
            }
            if mat.k == K::Brick && cf[1] > cf[0] + 6.0 {
                let mo = vn(u, v, g, g, seed + 55); // moss: fuzzy micro-relief, no gloss
                p.m *= 0.9 + mo * 0.2;
                p.h += 0.1 * mo;
                p.sp = 12.0;
            }
        }
        K::Earth => {
            let f1 = fbm(u, v, 5, 5, seed);
            let f2 = fbm(u, v, 14, 3, seed + 5);
            let gr = vn(u, v, g, g, seed + 3);
            let (a1, _a2, id) = vor(u, v, 7, seed + 11);
            let pb = if id < 0.34 { 1.0 - smooth(0.14, 0.36, a1) } else { 0.0 };
            let moist = smooth(0.35, 0.75, fbm(u, v, 3, 3, seed + 21));
            p.h = f1 * 0.45 + f2 * 0.2 + gr * 0.1 + pb * 0.5;
            p.m = (1.0 + (f1 - 0.5) * a * 1.5 + (f2 - 0.5) * a * 0.7 + (gr - 0.5) * a * 1.1) * (1.0 - moist * 0.14);
            p.t = [1.0 + pb * 0.04, 1.0 + pb * 0.05, 1.0 + pb * 0.09];
            p.m *= 0.9 + id * 0.25 * pb + (1.0 - pb) * 0.1;
            p.sp = 14.0 + moist * 26.0;
        }
        K::Grass | K::GSide => {
            let fx = (CORE / 4) as i32;
            let b1 = fbma(u, v, fx, 6, 3, seed);
            let b2 = fbma(u, v, 6, fx, 3, seed + 7);
            let lo = fbm(u, v, 3, 4, seed + 3);
            let sel = vn(u, v, 4, 4, seed + 9);
            let bl = b1 * sel + b2 * (1.0 - sel);
            let gr = vn(u, v, g, g, seed + 13);
            let dry = smooth(0.55, 0.85, fbm(u, v, 2, 3, seed + 31));
            let gh = bl * 0.7 + gr * 0.3;
            let gm = 0.70 + bl * 0.66 + (lo - 0.5) * a * 1.4 + (gr - 0.5) * 0.1;
            if mat.k == K::GSide {
                let gn = smooth(4.0, 18.0, cf[1] - cf[0]); // greenness decides grass vs dirt
                let f1 = fbm(u, v, 5, 5, seed + 100);
                let (a1, _a2, id) = vor(u, v, 7, seed + 111);
                let pb = if id < 0.34 { 1.0 - smooth(0.14, 0.36, a1) } else { 0.0 };
                let dh = f1 * 0.5 + pb * 0.5;
                let dm = 1.0 + (f1 - 0.5) * a * 1.6 + pb * 0.1;
                p.h = lerp(dh, gh + 0.1, gn);
                p.m = lerp(dm, gm, gn);
                p.t = [1.0 + dry * gn * 0.12, 1.0 - dry * gn * 0.04, 1.0 - dry * gn * 0.2];
                p.sp = lerp(16.0, 20.0, gn);
            } else {
                p.h = gh;
                p.m = gm;
                p.t = [1.0 + dry * 0.14, 1.0 - dry * 0.03, 1.0 - dry * 0.22];
            }
        }
        K::Sand => {
            let g1 = vn(u, v, g, g, seed);
            let g2 = vn(u, v, g / 2, g / 2, seed + 1);
            let lo = fbm(u, v, 3, 4, seed + 2);
            let w = fbm(u, v, 3, 3, seed + 5);
            let rip = tri((v + 0.25 * w) * 3.0);
            p.h = g1 * 0.25 + g2 * 0.2 + rip * 0.4 + lo * 0.15;
            p.m = 1.0 + (g1 - 0.5) * a * 1.3 + (g2 - 0.5) * a + (lo - 0.5) * a * 1.2 + (rip - 0.5) * 0.04;
            let gl = hf((u * cz) as i32, (v * cz) as i32, seed + 77);
            p.sp = if gl > 0.985 { 210.0 } else { 34.0 };
            if gl > 0.985 { p.m *= 1.12; }
        }
        K::Gravel => {
            let (a1, a2, id) = vor(u, v, 6, seed);
            let (b1, _b2, id2) = vor(u, v, 11, seed + 50);
            let dome = 1.0 - smooth(0.12, 0.6, a1);
            let dome2 = 1.0 - smooth(0.10, 0.55, b1);
            let sh = 0.60 + id * 0.75;
            let gr = vn(u, v, g, g, seed + 3);
            let gap = smooth(0.0, 0.16, a2 - a1);
            let big = if id > 0.5 { 1.0 } else { 0.0 };
            p.h = (dome * big + dome2 * (1.0 - big) * 0.9) * 0.8 + gr * 0.1 + 0.05;
            p.m = (sh * (1.0 - big) + (0.6 + id2 * 0.7) * big) * (1.0 + (gr - 0.5) * a * 0.8) * (0.5 + 0.5 * gap);
            let warm = (id - 0.5) * 0.10;
            p.t = [1.0 + warm, 1.0, 1.0 - warm];
            p.sp = 40.0 + id * 55.0;
        }
        K::Snow => {
            let f1 = fbm(u, v, 3, 5, seed);
            let gr = vn(u, v, g, g, seed + 3);
            let sk = hf((u * cz) as i32, (v * cz) as i32, seed + 91) > 0.982;
            p.h = f1 * 0.8 + gr * 0.2;
            p.m = 0.95 + (f1 - 0.5) * 0.12 + (gr - 0.5) * 0.05 + if sk { 0.06 } else { 0.0 };
            let sh = (1.0 - f1) * 0.05;
            p.t = [1.0 - sh, 1.0 - sh * 0.4, 1.0 + sh * 0.6];
            p.sp = if sk { 255.0 } else { 70.0 };
        }
        K::Ice => {
            let st = fbma(u, v, 3, 14, 4, seed);
            let f1 = fbm(u, v, 4, 4, seed + 3);
            let (a1, a2, _id) = vor(u, v, 4, seed + 9);
            let fr = 1.0 - smooth(0.0, 0.06, a2 - a1);
            p.h = st * 0.5 + f1 * 0.3 - fr * 0.25;
            p.m = 1.0 + (st - 0.5) * 0.18 + fr * 0.14 - (f1 - 0.5) * 0.06;
            p.t = [1.0 - fr * 0.04, 1.0, 1.0 + fr * 0.03];
            p.sp = 235.0;
        }
        K::Bark => {
            let rg = fbma(u, v, 9, 3, 4, seed);
            let gr = fbma(u, v, 28, 5, 2, seed + 5);
            let ridge = 1.0 - (rg * 2.0 - 1.0).abs();
            let cv = fbm(u, v, 4, 3, seed + 8);
            let knot = smooth(0.78, 0.9, fbm(u, v, 3, 3, seed + 60));
            p.h = ridge * 0.75 + gr * 0.25 - knot * 0.2;
            p.m = 0.62 + ridge * 0.64 + (gr - 0.5) * a * 0.8 + (cv - 0.5) * 0.12 - knot * 0.1;
            p.sp = 26.0;
        }
        K::Rings => {
            let (dx, dy) = (u - 0.5, v - 0.5);
            let r = (dx * dx + dy * dy).sqrt();
            let wp = fbm(u, v, 3, 3, seed) * 0.12;
            let rg = tri((r + wp) * 6.5);
            let gr = vn(u, v, g, g, seed + 3);
            let core = 1.0 - smooth(0.0, 0.12, r);
            p.h = rg * 0.55 + gr * 0.15 + 0.2;
            p.m = (1.0 + (rg - 0.5) * a * 1.4 + (gr - 0.5) * 0.08) * (1.0 - core * 0.12);
            p.sp = 34.0;
        }
        K::Planks => {
            // the art rows are 4 px boards: the board index seeds an individual grain phase / tone
            let board = ((v * 4.0).floor() as i32).rem_euclid(4);
            let bs = seed + (board as u32) * 17;
            let gn = fbma(u, v, 2, (CORE / 4) as i32, 3, bs);
            let kn = fbm(u, v, 3, 4, seed + 3);
            let g2 = fbma(u, v, 1, (CORE / 2) as i32, 1, seed + 9);
            let tone = 0.94 + hf(board, 3, seed) * 0.12;
            p.h = gn * 0.6 + g2 * 0.2 + kn * 0.2;
            p.m = tone * (1.0 + (gn - 0.5) * a * 1.8 + (kn - 0.5) * a * 0.8 + (g2 - 0.5) * a * 0.6);
            let (nu, nv) = ((u * 4.0).fract(), (v * 4.0).fract()); // nails near the board ends
            let nx = if nu < 0.5 { nu } else { 1.0 - nu };
            let nd = (sq(nx - 0.09) + sq(nv - 0.5) * 0.25).sqrt();
            if nd < 0.035 { p.m *= 0.7; p.sp = 150.0; p.h -= 0.1; } else { p.sp = 40.0; }
        }
        K::Strata => {
            let w = fbm(u, v, 3, 3, seed);
            let st = tri((v + 0.08 * w) * 6.0);
            let gr = vn(u, v, g, g, seed + 3);
            let lo = fbm(u, v, 4, 4, seed + 1);
            p.h = st * 0.3 + gr * 0.3 + lo * 0.4;
            p.m = 1.0 + (st - 0.5) * 0.09 + (lo - 0.5) * a + (gr - 0.5) * a * 0.7;
            p.sp = 30.0;
        }
        K::Metal => {
            let (a1, a2, id) = vor(u, v, 4, seed);
            let (b1, _b2, bid) = vor(u, v, 9, seed + 31);
            let facet = 0.92 + id * 0.16 + (bid - 0.5) * 0.10;
            let scr = fbma(u, v, 3, 90, 2, seed + 7);
            let edge = 1.0 - smooth(0.0, 0.06, a2 - a1);
            p.h = 0.5 + (id - 0.5) * 0.15 - edge * 0.2 + b1 * 0.05;
            p.m = facet * (1.0 + (scr - 0.5) * a * 0.9) * (1.0 - edge * 0.12);
            p.sp = (mat.sp * (0.88 + 0.12 * id)).min(255.0);
        }
    }
    p
}

// ---------------------------------------------------------------- per-tile bake
struct Tile { name: &'static str, idx: usize, fnv: u32, wrap: u8, d: u16, mean: [F; 3], rgb: Vec<u8>, h: Vec<u8>, sp: Vec<u8> }

fn fnv1a(b: &[u8]) -> u32 { let mut h: u32 = 0x811C9DC5; for &x in b { h ^= x as u32; h = h.wrapping_mul(16777619); } h }

fn bake(mat: &M, idx: usize, art_raw: &[u8]) -> Option<Tile> {
    let raw = &art_raw[idx * 1024..(idx + 1) * 1024];
    if raw.chunks(4).any(|p| p[3] != 255) { return None; } // only fully opaque tiles
    let mut art = Art { px: [[0.0; 3]; 256], wx: mat.wx, wy: mat.wy };
    let mut mean = [0.0 as F; 3];
    for i in 0..256 { for c in 0..3 { let v = raw[i * 4 + c] as F; art.px[i][c] = v; mean[c] += v / 256.0; } }
    let seed = (idx as u32) * 13 + 5;
    let n = CORE * CORE;
    // 1. warped art sampling -> colour field + luminance
    let mut cf = vec![[0.0 as F; 3]; n];
    let mut lf = vec![0.0 as F; n];
    for y in 0..CORE {
        for x in 0..CORE {
            let (u, v) = ((x as F + 0.5) / CORE as F, (y as F + 0.5) / CORE as F);
            let wu = (fbm(u, v, 6, 3, seed + 400) - 0.5) * 2.0 * mat.warp;
            let wv = (fbm(u, v, 6, 3, seed + 450) - 0.5) * 2.0 * mat.warp;
            let c = art.sample(u + wu, v + wv);
            cf[y * CORE + x] = c;
            lf[y * CORE + x] = lum(c) / 255.0;
        }
    }
    // 2. per-texel detail
    let mut r = vec![0.0 as F; n]; let mut g = r.clone(); let mut b = r.clone(); let mut h = r.clone(); let mut sp = r.clone();
    let rad = 2i32;
    let ix = |i: i32, wrap: bool| -> usize { if wrap { i.rem_euclid(CORE as i32) as usize } else { i.max(0).min(CORE as i32 - 1) as usize } };
    let mut tmp = lf.clone();
    for y in 0..CORE { for x in 0..CORE { let mut s = 0.0; for i in -rad..=rad { s += lf[y * CORE + ix(x as i32 + i, mat.wx)]; } tmp[y * CORE + x] = s / (2 * rad + 1) as F; } }
    let mut hb = lf.clone();
    for y in 0..CORE { for x in 0..CORE { let mut s = 0.0; for i in -rad..=rad { s += tmp[ix(y as i32 + i, mat.wy) * CORE + x]; } hb[y * CORE + x] = s / (2 * rad + 1) as F; } }
    let structured = mat.keep >= 0.99;
    let lm = lum(mean) / 255.0;
    for y in 0..CORE {
        for x in 0..CORE {
            let k = y * CORE + x;
            let (u, v) = ((x as F + 0.5) / CORE as F, (y as F + 0.5) / CORE as F);
            let c = cf[k];
            let base = [mean[0] + mat.keep * (c[0] - mean[0]), mean[1] + mat.keep * (c[1] - mean[1]), mean[2] + mat.keep * (c[2] - mean[2])];
            let p = detail(mat, u, v, c, seed);
            r[k] = base[0] * p.m * p.t[0];
            g[k] = base[1] * p.m * p.t[1];
            b[k] = base[2] * p.m * p.t[2];
            let sa = if structured { (hb[k] - 0.5) * 1.6 } else { (hb[k] - lm) * 0.5 }; // structure feeds height: darker art = grooves
            h[k] = p.h + sa;
            sp[k] = p.sp;
        }
    }
    // 3. height normalisation + 8-direction horizon-scan ambient occlusion
    let (mut hmean, mut hv) = (0.0 as F, 0.0 as F);
    for k in 0..n { hmean += h[k]; }
    hmean /= n as F;
    for k in 0..n { hv += (h[k] - hmean) * (h[k] - hmean); }
    let hstd = (hv / n as F).sqrt().max(1e-4);
    let hn: Vec<F> = h.iter().map(|&v| 0.5 + mat.rl * (v - hmean) / (4.0 * hstd)).collect();
    let dirs: [(i32, i32); 8] = [(1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (-1, -1), (1, -1), (-1, 1)];
    let steps = [2i32, 4, 7, 11, 16];
    let mut ao = vec![1.0 as F; n];
    for y in 0..CORE as i32 {
        for x in 0..CORE as i32 {
            let c = hn[y as usize * CORE + x as usize];
            let mut occ = 0.0 as F;
            for &(dx, dy) in dirs.iter() {
                let mut best = 0.0 as F;
                for &s in steps.iter() {
                    let q = hn[ix(y + dy * s, mat.wy) * CORE + ix(x + dx * s, mat.wx)];
                    let slope = (q - c) * 14.0 / s as F;
                    if slope > best { best = slope; }
                }
                occ += best.min(1.0);
            }
            ao[y as usize * CORE + x as usize] = 1.0 - mat.ao * 0.62 * occ / 8.0;
        }
    }
    // 4. AO + exact mean-colour correction (colour identity with the 16 px art)
    for k in 0..n { r[k] *= ao[k]; g[k] *= ao[k]; b[k] *= ao[k]; }
    for _ in 0..3 {
        let (mut sr, mut sg, mut sb) = (0.0 as F, 0.0 as F, 0.0 as F);
        for k in 0..n { sr += r[k].min(255.0); sg += g[k].min(255.0); sb += b[k].min(255.0); }
        let gain = [mean[0] / (sr / n as F).max(1.0), mean[1] / (sg / n as F).max(1.0), mean[2] / (sb / n as F).max(1.0)];
        for k in 0..n { r[k] *= gain[0]; g[k] *= gain[1]; b[k] *= gain[2]; }
    }
    let mut rgb = vec![0u8; n * 3]; let mut hh = vec![0u8; n]; let mut ss = vec![0u8; n];
    for k in 0..n {
        rgb[k * 3] = (r[k] + 0.5).max(0.0).min(255.0) as u8;
        rgb[k * 3 + 1] = (g[k] + 0.5).max(0.0).min(255.0) as u8;
        rgb[k * 3 + 2] = (b[k] + 0.5).max(0.0).min(255.0) as u8;
        hh[k] = (hn[k] * 255.0 + 0.5).max(0.0).min(255.0) as u8;
        ss[k] = (sp[k] + 0.5).max(0.0).min(255.0) as u8;
    }
    Some(Tile { name: mat.name, idx, fnv: fnv1a(raw), wrap: (mat.wx as u8) | ((mat.wy as u8) << 1), d: (mat.d * 1000.0 + 0.5) as u16, mean, rgb, h: hh, sp: ss })
}

fn main() {
    let args: Vec<String> = env::args().collect();
    if args.len() < 3 { eprintln!("usage: aurora art16.bin out.raw"); std::process::exit(2); }
    let art = fs::read(&args[1]).expect("art16.bin");
    let names_json = fs::read_to_string(format!("{}.json", args[1])).expect("art16.bin.json");
    let names: Vec<String> = names_json.trim().trim_start_matches('[').trim_end_matches(']').split(',').map(|s| s.trim().trim_matches('"').to_string()).collect();
    let mut tiles: Vec<Tile> = Vec::new();
    for mat in MATS {
        match names.iter().position(|n| n == mat.name) {
            Some(i) => { if let Some(t) = bake(mat, i, &art) { tiles.push(t); } }
            None => eprintln!("tile {} not in art table", mat.name),
        }
    }
    // container: "MKP1" | u32 json length | json | body (per tile: rgb, height, specular)
    let mut json = String::from("{\"pack\":\"aurora\",\"core\":128,\"ver\":1,\"tiles\":[");
    let mut body: Vec<u8> = Vec::new();
    for (i, t) in tiles.iter().enumerate() {
        if i > 0 { json.push(','); }
        json.push_str(&format!("{{\"n\":\"{}\",\"i\":{},\"f\":{},\"w\":{},\"d\":{},\"m\":[{:.2},{:.2},{:.2}],\"o\":{}}}", t.name, t.idx, t.fnv, t.wrap, t.d, t.mean[0], t.mean[1], t.mean[2], body.len()));
        body.extend_from_slice(&t.rgb);
        body.extend_from_slice(&t.h);
        body.extend_from_slice(&t.sp);
    }
    json.push_str(&format!("],\"body\":{},\"fnv\":{}}}", body.len(), fnv1a(&body)));
    let mut out: Vec<u8> = b"MKP1".to_vec();
    out.extend_from_slice(&(json.len() as u32).to_le_bytes());
    out.extend_from_slice(json.as_bytes());
    out.extend_from_slice(&body);
    fs::write(&args[2], &out).expect("write");
    eprintln!("aurora: {} tiles, {:.2} MB raw", tiles.len(), out.len() as f64 / 1048576.0);
}
