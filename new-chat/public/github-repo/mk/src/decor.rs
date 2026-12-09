// ============================================================
//  MineKaggle v4 - decor.rs   (Rust, std only)
//  Stage 2 of the world pipeline: trees, cacti, ground cover, cabins,
//  ruined towers and cave worms.  Chunk-addressable: every feature is derived
//  from hashes of its cell, so the output is bit-identical to gen.js.
//
//  usage: decor <seed> <cx0> <cz0> <ncx> <ncz> <colx0> <colz0> <colw> <colh> <region.bin> <cols.bin> <out.bin>
//    region.bin : terrain of ncx*ncz chunks, chunk (i,j) at (i*ncz+j)*16384   (C stage output)
//    cols.bin   : padded column map, 3 bytes (height, biome, top block) per column, index (x-colx0)*colh+(z-colz0)
// ============================================================
use std::collections::HashMap;
use std::env;
use std::fs;
use std::sync::Mutex;

const NY: i32 = 64;
const SEA: i32 = 22;
const CS: i32 = 16;
const AIR: u8 = 0; const STONE: u8 = 1; const GRASS: u8 = 2; const DIRT: u8 = 3; const COBBLE: u8 = 4; const PLANKS: u8 = 5;
const WATER: u8 = 7; const SAND: u8 = 9; const GRAVEL: u8 = 10; const LOG: u8 = 11; const LEAVES: u8 = 12;
const COAL_ORE: u8 = 13; const IRON_ORE: u8 = 14; const GOLD_ORE: u8 = 15; const DIAMOND_ORE: u8 = 16;
const SNOW: u8 = 17; const CACTUS: u8 = 19; const GLASS: u8 = 20; const BRICKS: u8 = 21; const CRAFTING: u8 = 22;
const FURNACE: u8 = 23; const TORCH: u8 = 24; const LAVA: u8 = 25; const TNT: u8 = 27; const BED: u8 = 28;
const TALLGRASS: u8 = 29; const FLOWER_R: u8 = 30; const FLOWER_Y: u8 = 31; const DEADBUSH: u8 = 32;
const SANDSTONE: u8 = 33; const MOSSY: u8 = 34; const GOLD_BLOCK: u8 = 35; const PINE_LEAVES: u8 = 38;
const B_OCEAN: i32 = 0; const B_BEACH: i32 = 1; const B_PLAINS: i32 = 2; const B_FOREST: i32 = 3;
const B_DESERT: i32 = 4; const B_TUNDRA: i32 = 5; const B_MOUNTAIN: i32 = 6; const B_TAIGA: i32 = 7;
const WORM_CELL: i32 = 64;
const WORMS_PER_CELL: i32 = 6;
const STRUCT_CELL: i32 = 48;
const TAU: f64 = 6.283185307179586;
const HALF_PI: f64 = 1.5707963267948966;

fn hash3(x: i32, y: i32, z: i32, s: u32) -> u32 {
    let mut h = s ^ (x as u32).wrapping_mul(374761393) ^ (y as u32).wrapping_mul(668265263) ^ (z as u32).wrapping_mul(2246822519);
    h = (h ^ (h >> 13)).wrapping_mul(1274126177);
    h ^= h >> 16;
    h = h.wrapping_mul(2654435761);
    h ^= h >> 15;
    h
}
fn rnd(h: u32) -> f64 { (h & 0xFFFFFF) as f64 / 16777216.0 }

fn fsin(x: f64) -> f64 {
    let x = x - TAU * (x / TAU + 0.5).floor();
    let x2 = x * x;
    x * (1.0 + x2 * (-1.0 / 6.0 + x2 * (1.0 / 120.0 + x2 * (-1.0 / 5040.0 + x2 * (1.0 / 362880.0 + x2 * (-1.0 / 39916800.0 + x2 * (1.0 / 6227020800.0 + x2 * (-1.0 / 1307674368000.0))))))))
}
fn fcos(x: f64) -> f64 { fsin(x + HALF_PI) }

struct Rng { a: u32 }
impl Rng {
    fn new(s: u32) -> Rng { Rng { a: s } }
    fn f(&mut self) -> f64 {
        self.a = self.a.wrapping_add(0x6D2B79F5);
        let mut t = (self.a ^ (self.a >> 15)).wrapping_mul(1 | self.a);
        t = (t.wrapping_add((t ^ (t >> 7)).wrapping_mul(61 | t))) ^ t;
        ((t ^ (t >> 14)) as f64) / 4294967296.0
    }
    fn range(&mut self, a: i32, b: i32) -> i32 { a + (self.f() * ((b - a + 1) as f64)).floor() as i32 }
}

#[derive(Default, Clone, Copy)]
struct Stats { worms: u64, carved: u64, oaks: u64, pines: u64, cacti: u64, plants: u64, cabins: u64, towers: u64 }

struct Cols { x0: i32, z0: i32, w: i32, h: i32, d: Vec<u8> }
impl Cols {
    /// packed like gen.js: height | biome<<8 | top<<16  (0 outside the padded grid)
    fn at(&self, x: i32, z: i32) -> u32 {
        let (i, j) = (x - self.x0, z - self.z0);
        if i < 0 || j < 0 || i >= self.w || j >= self.h { return 0; }
        let o = ((i * self.h + j) * 3) as usize;
        self.d[o] as u32 | ((self.d[o + 1] as u32) << 8) | ((self.d[o + 2] as u32) << 16)
    }
}
fn ground_of(v: u32) -> i32 { let ih = (v & 255) as i32; if ih < SEA { SEA } else { ih } }

#[derive(Clone)]
struct Site { kind: i32, x0: i32, z0: i32, gy: i32, r: [i32; 4] }

fn site_ok(c: &Cols, x0: i32, z0: i32, sx: i32, sz: i32, max_delta: i32, resv: Option<[i32; 4]>) -> i32 {
    let (mut lo, mut hi) = (999, -999);
    for x in (x0 - 1)..=(x0 + sx) {
        for z in (z0 - 1)..=(z0 + sz) {
            if let Some(r) = resv { if x >= r[0] && x <= r[2] && z >= r[1] && z <= r[3] { return -1; } }
            let v = c.at(x, z);
            let bio = ((v >> 8) & 255) as i32;
            let g = ground_of(v);
            if g <= SEA { return -1; }
            if bio == B_OCEAN || bio == B_BEACH { return -1; }
            if g < lo { lo = g; }
            if g > hi { hi = g; }
        }
    }
    if hi - lo > max_delta { -1 } else { hi }
}

fn cell_structs(seed: u32, c: &Cols, qx: i32, qz: i32) -> Vec<Site> {
    let mut out: Vec<Site> = Vec::new();
    let mut rng = Rng::new(hash3(qx, 3, qz, seed ^ 0xCAB1));
    if rng.f() < 0.5 {
        for _ in 0..6 {
            let x0 = qx * STRUCT_CELL + 6 + (rng.f() * 28.0).floor() as i32;
            let z0 = qz * STRUCT_CELL + 6 + (rng.f() * 28.0).floor() as i32;
            let gy = site_ok(c, x0, z0, 7, 6, 1, None);
            if gy >= 0 { out.push(Site { kind: 0, x0, z0, gy, r: [x0 - 2, z0 - 2, x0 + 8, z0 + 7] }); break; }
        }
    }
    if rng.f() < 0.35 {
        for _ in 0..6 {
            let x0 = qx * STRUCT_CELL + 6 + (rng.f() * 30.0).floor() as i32;
            let z0 = qz * STRUCT_CELL + 6 + (rng.f() * 30.0).floor() as i32;
            let resv = if out.is_empty() { None } else { Some(out[0].r) };
            let gy = site_ok(c, x0, z0, 5, 5, 2, resv);
            if gy >= 0 { out.push(Site { kind: 1, x0, z0, gy, r: [x0 - 2, z0 - 2, x0 + 6, z0 + 6] }); break; }
        }
    }
    out
}

fn floor_div(a: i32, b: i32) -> i32 { (a as f64 / b as f64).floor() as i32 }

struct Chunk<'a> { x0: i32, z0: i32, b: &'a mut [u8] }
impl<'a> Chunk<'a> {
    fn inside(&self, x: i32, z: i32) -> bool { x >= self.x0 && x < self.x0 + CS && z >= self.z0 && z < self.z0 + CS }
    fn get(&self, x: i32, y: i32, z: i32) -> u8 {
        if !self.inside(x, z) || y < 0 || y >= NY { return 255; }
        self.b[(((x - self.x0) * CS + (z - self.z0)) * NY + y) as usize]
    }
    fn set(&mut self, x: i32, y: i32, z: i32, v: u8) {
        if !self.inside(x, z) || y < 0 || y >= NY { return; }
        self.b[(((x - self.x0) * CS + (z - self.z0)) * NY + y) as usize] = v;
    }
}

fn carvable(b: u8) -> bool { matches!(b, STONE | GRASS | DIRT | SAND | GRAVEL | COAL_ORE | IRON_ORE | GOLD_ORE | DIAMOND_ORE | SNOW | SANDSTONE) }

fn decor_chunk(seed: u32, cols: &Cols, cx: i32, cz: i32, blocks: &mut [u8], st: &mut Stats, scache: &mut HashMap<(i32, i32), Vec<Site>>) {
    let (x0c, z0c) = (cx * CS, cz * CS);
    let (x1c, z1c) = (x0c + CS, z0c + CS);
    let mut ch = Chunk { x0: x0c, z0: z0c, b: blocks };
    let hr = |x: i32, y: i32, z: i32, salt: u32| rnd(hash3(x, y, z, seed ^ salt));

    // ---- structures touching this chunk
    let mut structs: Vec<Site> = Vec::new();
    for qx in floor_div(x0c - 14, STRUCT_CELL)..=floor_div(x1c + 14, STRUCT_CELL) {
        for qz in floor_div(z0c - 14, STRUCT_CELL)..=floor_div(z1c + 14, STRUCT_CELL) {
            let v = scache.entry((qx, qz)).or_insert_with(|| cell_structs(seed, cols, qx, qz));
            for s in v.iter() { structs.push(s.clone()); }
        }
    }
    let reserved = |x: i32, z: i32| structs.iter().any(|s| x >= s.r[0] && x <= s.r[2] && z >= s.r[1] && z <= s.r[3]);

    // ---- 1. trees + cacti
    const M: i32 = 5;
    let gw = CS + 2 * M;
    let mut cand = vec![0i8; (gw * gw) as usize];
    let mut cand_r = vec![0f64; (gw * gw) as usize];
    for i in 0..gw {
        for j in 0..gw {
            let (x, z) = (x0c - M + i, z0c - M + j);
            let v = cols.at(x, z);
            let bio = ((v >> 8) & 255) as i32;
            let top = ((v >> 16) & 255) as u8;
            let g = ground_of(v);
            if g <= SEA || g >= NY - 14 || reserved(x, z) { continue; }
            let r = hr(x, 7, z, 0x7EE5);
            let mut kind = 0i8;
            match bio {
                B_PLAINS => { if top == GRASS && r < 0.004 { kind = 1; } }
                B_FOREST => { if top == GRASS && r < 0.05 { kind = 1; } }
                B_TAIGA => { if (top == GRASS || top == SNOW) && r < 0.045 { kind = 2; } }
                B_TUNDRA => { if top == SNOW && r < 0.004 { kind = 2; } }
                B_DESERT => { if top == SAND && r < 0.006 { kind = 3; } }
                B_MOUNTAIN => {
                    if top == GRASS && r < 0.006 { kind = 1; }
                    else if (top == SNOW || top == STONE) && g < 50 && r < 0.003 { kind = 2; }
                }
                _ => {}
            }
            cand[(i * gw + j) as usize] = kind;
            cand_r[(i * gw + j) as usize] = r;
        }
    }
    let better = |i2: i32, j2: i32, r: f64, i: i32, j: i32| -> bool {
        let r2 = cand_r[(i2 * gw + j2) as usize];
        r2 < r || (r2 == r && (i2 * gw + j2) < (i * gw + j))
    };
    fn put_leaf(ch: &mut Chunk, x: i32, y: i32, z: i32, leaf: u8) {
        let b = ch.get(x, y, z);
        if b == AIR || b == TALLGRASS || b == FLOWER_R || b == FLOWER_Y { ch.set(x, y, z, leaf); }
    }
    for i in 2..(gw - 2) {
        for j in 2..(gw - 2) {
            let kind = cand[(i * gw + j) as usize];
            if kind == 0 { continue; }
            let (x, z) = (x0c - M + i, z0c - M + j);
            let g = ground_of(cols.at(x, z));
            let r = cand_r[(i * gw + j) as usize];
            if kind <= 2 {
                let mut ok = true;
                'o: for a in -2..=2 {
                    for b in -2..=2 {
                        if a == 0 && b == 0 { continue; }
                        let k2 = cand[((i + a) * gw + j + b) as usize];
                        if k2 != 0 && k2 <= 2 && better(i + a, j + b, r, i, j) { ok = false; break 'o; }
                    }
                }
                if !ok { continue; }
                if x < x0c - 3 || x >= x1c + 3 || z < z0c - 3 || z >= z1c + 3 { continue; }
                if kind == 1 {
                    let h = 4 + (hr(x, 8, z, 0x0A4B) * 3.0).floor() as i32;
                    let top = g + h;
                    for dy in -2..=1 {
                        let rr: i32 = if dy <= -1 { 2 } else { 1 };
                        for dx in -rr..=rr {
                            for dz in -rr..=rr {
                                if rr == 2 && dx.abs() == 2 && dz.abs() == 2 && hr(x + dx, top + dy, z + dz, 0x1EAF) < 0.55 { continue; }
                                if rr == 1 && dy == 1 && dx.abs() == 1 && dz.abs() == 1 { continue; }
                                put_leaf(&mut ch, x + dx, top + dy, z + dz, LEAVES);
                            }
                        }
                    }
                    for y in (g + 1)..=top { ch.set(x, y, z, LOG); }
                    if ch.get(x, g, z) == GRASS { ch.set(x, g, z, DIRT); }
                    if ch.inside(x, z) { st.oaks += 1; }
                } else {
                    let h = 6 + (hr(x, 9, z, 0x91E5) * 4.0).floor() as i32;
                    let top = g + h;
                    for y in (g + 2)..=(top + 1) {
                        let k = top + 1 - y;
                        let rr = std::cmp::min((k + 1) / 2, 3);
                        for dx in -rr..=rr {
                            for dz in -rr..=rr {
                                if rr == 0 { if dx == 0 && dz == 0 { put_leaf(&mut ch, x, y, z, PINE_LEAVES); } }
                                else if dx * dx + dz * dz <= rr * rr + 1 { put_leaf(&mut ch, x + dx, y, z + dz, PINE_LEAVES); }
                            }
                        }
                    }
                    for y in (g + 1)..=top { ch.set(x, y, z, LOG); }
                    if ch.inside(x, z) { st.pines += 1; }
                }
            } else if kind == 3 {
                if !ch.inside(x, z) { continue; }
                let mut ok = true;
                for (a, b) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                    if ground_of(cols.at(x + a, z + b)) > g { ok = false; }
                    let k2 = cand[((i + a) * gw + j + b) as usize];
                    if k2 == 3 && better(i + a, j + b, r, i, j) { ok = false; }
                }
                if !ok { continue; }
                let h = 1 + (hr(x, 10, z, 0xCAC7) * 3.0).floor() as i32;
                for y in 1..=h { ch.set(x, g + y, z, CACTUS); }
                st.cacti += 1;
            }
        }
    }

    // ---- 2. structures
    fn clear_box(ch: &mut Chunk, x0: i32, y0: i32, z0: i32, x1: i32, y1: i32, z1: i32) {
        for x in x0..=x1 { for z in z0..=z1 { for y in y0..=y1 {
            let b = ch.get(x, y, z);
            if b != AIR && b != 255 { ch.set(x, y, z, AIR); }
        } } }
    }
    fn foundation(ch: &mut Chunk, cols: &Cols, x: i32, z: i32, gy: i32, mat: u8) {
        if !ch.inside(x, z) { return; }
        let mut y = ground_of(cols.at(x, z));
        if y < 1 { y = 1; }
        while y <= gy { ch.set(x, y, z, mat); y += 1; }
    }
    for s in structs.iter() {
        let (x0, z0, gy) = (s.x0, s.z0, s.gy);
        if s.kind == 0 {
            let (sx, sz) = (7, 6);
            if x0 + sx + 1 < x0c || x0 - 2 >= x1c || z0 + sz + 1 < z0c || z0 - 2 >= z1c { continue; }
            let desert = ((cols.at(x0 + 3, z0 + 3) >> 8) & 255) as i32 == B_DESERT;
            let wall = if desert { SANDSTONE } else { PLANKS };
            clear_box(&mut ch, x0 - 1, gy + 1, z0 - 1, x0 + sx, gy + 8, z0 + sz);
            for x in x0..(x0 + sx) {
                for z in z0..(z0 + sz) {
                    foundation(&mut ch, cols, x, z, gy, COBBLE);
                    ch.set(x, gy, z, PLANKS);
                    let edge = x == x0 || x == x0 + sx - 1 || z == z0 || z == z0 + sz - 1;
                    let corner = (x == x0 || x == x0 + sx - 1) && (z == z0 || z == z0 + sz - 1);
                    if edge { for y in 1..=3 { ch.set(x, gy + y, z, if corner { LOG } else { wall }); } }
                    ch.set(x, gy + 4, z, if edge { COBBLE } else { PLANKS });
                }
            }
            for dx in [2, 4] { ch.set(x0 + dx, gy + 2, z0, GLASS); ch.set(x0 + dx, gy + 2, z0 + sz - 1, GLASS); }
            for dz in [2, 3] { ch.set(x0, gy + 2, z0 + dz, GLASS); ch.set(x0 + sx - 1, gy + 2, z0 + dz, GLASS); }
            let dxc = x0 + (sx >> 1);
            ch.set(dxc, gy + 1, z0 + sz - 1, AIR); ch.set(dxc, gy + 2, z0 + sz - 1, AIR); ch.set(dxc, gy + 1, z0 + sz, AIR);
            ch.set(x0 + 1, gy + 1, z0 + 1, CRAFTING); ch.set(x0 + 2, gy + 1, z0 + 1, FURNACE); ch.set(x0 + sx - 2, gy + 1, z0 + 1, BED);
            ch.set(x0 + 4, gy + 1, z0 + 1, TORCH); ch.set(x0 + 1, gy + 1, z0 + sz - 2, TORCH); ch.set(x0 + sx - 2, gy + 1, z0 + sz - 2, TORCH);
            if ch.inside(x0, z0) { st.cabins += 1; }
        } else {
            let sz = 5;
            let hgt = 9 + (hr(x0, 11, z0, 0x70E7) * 6.0).floor() as i32;
            if x0 + sz + 1 < x0c || x0 - 2 >= x1c || z0 + sz + 1 < z0c || z0 - 2 >= z1c { continue; }
            clear_box(&mut ch, x0 - 1, gy + 1, z0 - 1, x0 + sz, gy + hgt + 2, z0 + sz);
            for x in x0..(x0 + sz) {
                for z in z0..(z0 + sz) {
                    foundation(&mut ch, cols, x, z, gy, COBBLE);
                    ch.set(x, gy, z, BRICKS);
                    let edge = x == x0 || x == x0 + sz - 1 || z == z0 || z == z0 + sz - 1;
                    if edge {
                        let col_h = hgt - if hr(x, 12, z, 0xC01) < 0.5 { (hr(x, 13, z, 0xC02) * 5.0).floor() as i32 } else { 0 };
                        for y in 1..=col_h {
                            let r = hr(x, gy + y, z, 0xB41C);
                            let b = if r < 0.55 { BRICKS } else if r < 0.85 { MOSSY } else { COBBLE };
                            if y > 2 && hr(x, gy + y, z, 0x5A1) < 0.05 { continue; }
                            ch.set(x, gy + y, z, b);
                        }
                    }
                }
            }
            ch.set(x0 + 2, gy + 1, z0 + sz - 1, AIR); ch.set(x0 + 2, gy + 2, z0 + sz - 1, AIR);
            for y in [4, 8] { ch.set(x0 + 2, gy + y, z0, AIR); ch.set(x0, gy + y, z0 + 2, AIR); }
            for x in (x0 + 1)..(x0 + sz - 1) { for z in (z0 + 1)..(z0 + sz - 1) { if !(x == x0 + 1 && z == z0 + 1) { ch.set(x, gy + 5, z, PLANKS); } } }
            ch.set(x0 + 3, gy + 1, z0 + 1, TORCH); ch.set(x0 + 3, gy + 6, z0 + 3, TORCH);
            ch.set(x0 + 2, gy + 1, z0 + 2, GOLD_BLOCK); ch.set(x0 + 2, gy, z0 + 2, TNT);
            if ch.inside(x0, z0) { st.towers += 1; }
        }
    }

    // ---- 3. ground cover
    for lx in 0..CS {
        for lz in 0..CS {
            let (x, z) = (x0c + lx, z0c + lz);
            let v = cols.at(x, z);
            let bio = ((v >> 8) & 255) as i32;
            let top = ((v >> 16) & 255) as u8;
            let g = ground_of(v);
            if g <= SEA || g >= NY - 14 || reserved(x, z) { continue; }
            if ch.get(x, g, z) != top || ch.get(x, g + 1, z) != AIR { continue; }
            let r = hr(x, 7, z, 0x7EE5);
            let fl = if hr(x, 1, z, 0xF10E) < 0.5 { FLOWER_R } else { FLOWER_Y };
            let mut p = 0u8;
            match bio {
                B_PLAINS => { if top == GRASS { p = if r < 0.16 { TALLGRASS } else if r < 0.19 { fl } else { 0 }; } }
                B_FOREST => { if top == GRASS { p = if r < 0.14 { TALLGRASS } else if r < 0.15 { fl } else { 0 }; } }
                B_TAIGA => { if top == GRASS && r < 0.08 { p = TALLGRASS; } }
                B_DESERT => { if top == SAND && r >= 0.006 && r < 0.02 { p = DEADBUSH; } }
                B_MOUNTAIN => { if top == GRASS && r < 0.05 { p = TALLGRASS; } }
                _ => {}
            }
            if p != 0 { ch.set(x, g + 1, z, p); st.plants += 1; }
        }
    }

    // ---- 4. cave worms
    const REACH: i32 = 140;
    let wet = |x: i32, y: i32, z: i32| -> bool { let v = cols.at(x, z); y > (v & 255) as i32 && y <= SEA };
    for qx in floor_div(x0c - REACH, WORM_CELL)..=floor_div(x1c + REACH, WORM_CELL) {
        for qz in floor_div(z0c - REACH, WORM_CELL)..=floor_div(z1c + REACH, WORM_CELL) {
            for wi in 0..WORMS_PER_CELL {
                let mut rng = Rng::new(hash3(qx, wi, qz, seed ^ 0x57A1));
                let sx0 = (qx * WORM_CELL) as f64 + rng.f() * WORM_CELL as f64;
                let sz0 = (qz * WORM_CELL) as f64 + rng.f() * WORM_CELL as f64;
                let want_surface = rng.f() < 0.4;
                let ry_deep = rng.range(9, 36);
                let mut yaw = rng.f() * TAU;
                let r0 = 1.3 + rng.f() * 1.5;
                let steps = rng.range(70, 130);
                let bound = steps as f64 + r0 * 1.25 + 4.0;
                if sx0 + bound < x0c as f64 || sx0 - bound > x1c as f64 || sz0 + bound < z0c as f64 || sz0 - bound > z1c as f64 { continue; }
                let ih0 = (cols.at(sx0.floor() as i32, sz0.floor() as i32) & 255) as i32;
                let from_surface = want_surface && ih0 > SEA + 2;
                let mut y = if from_surface { (ih0 - 1) as f64 } else { ry_deep as f64 };
                let (mut x, mut z) = (sx0, sz0);
                let mut pitch: f64 = if from_surface { -0.4 } else { 0.0 };
                st.worms += 1;
                for s in 0..steps {
                    let cp = fcos(pitch);
                    x += cp * fcos(yaw); y += fsin(pitch); z += cp * fsin(yaw);
                    yaw += (rng.f() - 0.5) * 0.55;
                    pitch = pitch * 0.9 + (rng.f() - 0.5) * 0.3;
                    if y < 8.0 { pitch += 0.12; }
                    if y > (NY - 14) as f64 { pitch -= 0.12; }
                    if pitch > 0.7 { pitch = 0.7; }
                    if pitch < -0.7 { pitch = -0.7; }
                    let r = r0 * (0.8 + 0.45 * fsin(s as f64 * 0.09));
                    if x + r + 1.0 < x0c as f64 || x - r - 1.0 >= x1c as f64 || z + r + 1.0 < z0c as f64 || z - r - 1.0 >= z1c as f64 { continue; }
                    let ir = r.ceil() as i32;
                    let (bx, by, bz) = (x.floor() as i32, y.floor() as i32, z.floor() as i32);
                    for dx in -ir..=ir { for dy in -ir..=ir { for dz in -ir..=ir {
                        let d = (dx * dx) as f64 + (dy * dy) as f64 * 1.5 + (dz * dz) as f64;
                        if d > r * r { continue; }
                        let (px, py, pz) = (bx + dx, by + dy, bz + dz);
                        if !ch.inside(px, pz) { continue; }
                        if py < 3 || py >= NY - 2 { continue; }
                        let idx = (((px - x0c) * CS + (pz - z0c)) * NY + py) as usize;
                        if !carvable(ch.b[idx]) { continue; }
                        if wet(px, py + 1, pz) || wet(px + 1, py, pz) || wet(px - 1, py, pz) || wet(px, py, pz + 1) || wet(px, py, pz - 1) { continue; }
                        ch.b[idx] = if py <= 4 { LAVA } else { AIR };
                        st.carved += 1;
                    } } }
                }
            }
        }
    }

    // ---- 5. support clean-up
    for lx in 0..CS {
        for lz in 0..CS {
            let base = ((lx * CS + lz) * NY) as usize;
            for y in 1..NY as usize {
                let b = ch.b[base + y];
                if b == TALLGRASS || b == FLOWER_R || b == FLOWER_Y || b == DEADBUSH || b == CACTUS {
                    let u = ch.b[base + y - 1];
                    if u == AIR || u == LAVA || u == WATER { ch.b[base + y] = AIR; }
                }
            }
        }
    }
}

fn main() {
    let a: Vec<String> = env::args().collect();
    if a.len() < 13 {
        eprintln!("usage: decor seed cx0 cz0 ncx ncz colx0 colz0 colw colh region cols out [threads]");
        std::process::exit(2);
    }
    let p = |i: usize| -> i32 { a[i].parse().expect("int arg") };
    let seed: u32 = a[1].parse::<u64>().expect("seed") as u32;
    let (cx0, cz0, ncx, ncz) = (p(2), p(3), p(4), p(5));
    let (colx0, colz0, colw, colh) = (p(6), p(7), p(8), p(9));
    let mut region = fs::read(&a[10]).expect("read region");
    let cd = fs::read(&a[11]).expect("read cols");
    if region.len() != (ncx * ncz * CS * CS * NY) as usize || cd.len() != (colw * colh * 3) as usize {
        eprintln!("size mismatch");
        std::process::exit(3);
    }
    let cols = Cols { x0: colx0, z0: colz0, w: colw, h: colh, d: cd };
    // v11: chunks are independent (each reads only the shared read-only column map and writes only its own slice) -> work-stealing queue on every core.
    // Per-thread caches are pure memos of cell_structs(), so the result is byte-identical to the 1-thread run for any thread count.
    let want: usize = if a.len() > 13 { a[13].parse::<usize>().unwrap_or(1).max(1) } else { 1 };
    let csz = (CS * CS * NY) as usize;
    let jobs: Vec<(usize, &mut [u8])> = region.chunks_mut(csz).enumerate().collect();
    let nthreads = want.min(jobs.len().max(1));
    let queue = Mutex::new(jobs);
    let total = Mutex::new(Stats::default());
    std::thread::scope(|s| {
        for _ in 0..nthreads {
            s.spawn(|| {
                let mut st = Stats::default();
                let mut cache: HashMap<(i32, i32), Vec<Site>> = HashMap::new();
                loop {
                    let job = { let mut q = queue.lock().unwrap(); q.pop() };
                    match job {
                        Some((k, slice)) => {
                            let i = (k as i32) / ncz;
                            let j = (k as i32) % ncz;
                            decor_chunk(seed, &cols, cx0 + i, cz0 + j, slice, &mut st, &mut cache);
                        }
                        None => break,
                    }
                }
                let mut t = total.lock().unwrap();
                t.worms += st.worms; t.carved += st.carved; t.oaks += st.oaks; t.pines += st.pines;
                t.cacti += st.cacti; t.plants += st.plants; t.cabins += st.cabins; t.towers += st.towers;
            });
        }
    });
    drop(queue);
    let st = *total.lock().unwrap();
    fs::write(&a[12], &region).expect("write out");
    println!("{{\"worms\":{},\"carved\":{},\"oaks\":{},\"pines\":{},\"cacti\":{},\"plants\":{},\"cabins\":{},\"towers\":{}}}",
        st.worms, st.carved, st.oaks, st.pines, st.cacti, st.plants, st.cabins, st.towers);
}
