# -*- coding: utf-8 -*-
# =====================================================================================
#  M I N E K A G G L E   —  multi-language voxel sandbox for a CPU-only Kaggle notebook
# -------------------------------------------------------------------------------------
#  Paste this WHOLE file into ONE Kaggle code cell and press Run (no GPU, no internet,
#  no pip install needed).  What happens:
#
#     Python  ─ orchestrates the pipeline, detects toolchains, verifies, analyses,
#               compresses, renders the biome preview PNG and builds the page
#     C       ─ terrain.c : continents, biomes, caves, ore veins   (gcc -O2 + ctypes)
#     Rust    ─ decor.rs  : cave worms, forests, cabins, ruined towers (rustc -O)
#     JS      ─ the game itself: WebGL voxel engine, smooth lighting + AO, fluids,
#               survival, crafting, furnaces, mobs, TNT, day/night, saves
#
#  Every native stage has a fallback (a JavaScript port of the same algorithm), so the
#  game ALWAYS starts, even if gcc / rustc are missing.  Controls are shown in the menu.
# =====================================================================================
import os, sys, time, json, zlib, base64, struct, shutil, subprocess, platform, html as _html, collections

CONFIG = {
    "SEED": 20240607,            # world seed (any integer)
    "CHUNKS": 12,                # world size = CHUNKS x CHUNKS chunks of 16x16 blocks (8..16)
    "TRY_INSTALL_RUST": False,   # True: try to install rustc via rustup when it is missing (needs internet)
    "IFRAME_HEIGHT": 780,        # height of the game window inside the notebook
    "SHOW": True,                # display the game inside the notebook output
}

# ---------------------------------------------------------------------------- C source
C_SOURCE = r'''/* ============================================================
 *  MineKaggle  -  terrain.c   (C99, no dependencies besides libm)
 *  Stage 1 of the world pipeline: continents, biomes, caves, ores.
 *  Built by Python with `gcc -O2 -shared -fPIC` and called via ctypes.
 *  Voxel layout: idx = (x*NZ + z)*NY + y   (y is the fastest axis)
 * ============================================================ */
#include <stdint.h>
#include <math.h>
#include <string.h>

enum {
  AIR=0, STONE=1, GRASS=2, DIRT=3, COBBLE=4, PLANKS=5, BEDROCK=6, WATER=7,
  SAND=9, GRAVEL=10, COAL_ORE=13, IRON_ORE=14, GOLD_ORE=15, DIAMOND_ORE=16,
  SNOW=17, ICE=18, LAVA=25, SANDSTONE=33
};
enum { B_OCEAN=0, B_BEACH=1, B_PLAINS=2, B_FOREST=3, B_DESERT=4, B_TUNDRA=5, B_MOUNTAIN=6, B_TAIGA=7 };

#define SEA 22

static uint32_t g_seed;

static inline uint32_t hash3(int x, int y, int z, uint32_t s) {
  uint32_t h = s ^ ((uint32_t)x * 374761393u) ^ ((uint32_t)y * 668265263u) ^ ((uint32_t)z * 2246822519u);
  h = (h ^ (h >> 13)) * 1274126177u;
  h ^= h >> 16;
  h = h * 2654435761u;
  h ^= h >> 15;
  return h;
}
static inline double rnd(uint32_t h) { return (double)(h & 0xFFFFFFu) / 16777216.0; }
static inline double fade(double t) { return t * t * t * (t * (t * 6.0 - 15.0) + 10.0); }
static inline double lerp(double a, double b, double t) { return a + (b - a) * t; }
static inline double clamp01(double v) { return v < 0 ? 0 : (v > 1 ? 1 : v); }
static inline double smooth(double a, double b, double v) { double t = clamp01((v - a) / (b - a)); return t * t * (3 - 2 * t); }

static double noise2(double x, double z, uint32_t s) {
  int xi = (int)floor(x), zi = (int)floor(z);
  double xf = x - xi, zf = z - zi;
  double u = fade(xf), v = fade(zf);
  double a = rnd(hash3(xi, 0, zi, s)), b = rnd(hash3(xi + 1, 0, zi, s));
  double c = rnd(hash3(xi, 0, zi + 1, s)), d = rnd(hash3(xi + 1, 0, zi + 1, s));
  return lerp(lerp(a, b, u), lerp(c, d, u), v);
}
static double noise3(double x, double y, double z, uint32_t s) {
  int xi = (int)floor(x), yi = (int)floor(y), zi = (int)floor(z);
  double xf = x - xi, yf = y - yi, zf = z - zi;
  double u = fade(xf), v = fade(yf), w = fade(zf);
  double c000 = rnd(hash3(xi, yi, zi, s)),         c100 = rnd(hash3(xi + 1, yi, zi, s));
  double c010 = rnd(hash3(xi, yi + 1, zi, s)),     c110 = rnd(hash3(xi + 1, yi + 1, zi, s));
  double c001 = rnd(hash3(xi, yi, zi + 1, s)),     c101 = rnd(hash3(xi + 1, yi, zi + 1, s));
  double c011 = rnd(hash3(xi, yi + 1, zi + 1, s)), c111 = rnd(hash3(xi + 1, yi + 1, zi + 1, s));
  double x00 = lerp(c000, c100, u), x10 = lerp(c010, c110, u);
  double x01 = lerp(c001, c101, u), x11 = lerp(c011, c111, u);
  return lerp(lerp(x00, x10, v), lerp(x01, x11, v), w);
}
static double fbm2(double x, double z, int oct, uint32_t s) {
  double sum = 0, amp = 1, norm = 0, f = 1;
  for (int i = 0; i < oct; i++) {
    sum += amp * noise2(x * f, z * f, s + (uint32_t)i * 101u);
    norm += amp; amp *= 0.5; f *= 2.0;
  }
  return sum / norm;
}
static double fbm3(double x, double y, double z, int oct, uint32_t s) {
  double sum = 0, amp = 1, norm = 0, f = 1;
  for (int i = 0; i < oct; i++) {
    sum += amp * noise3(x * f, y * f, z * f, s + (uint32_t)i * 131u);
    norm += amp; amp *= 0.5; f *= 2.0;
  }
  return sum / norm;
}

int abi_version(void) { return 3; }

/* Fills blocks[nx*nz*ny], biomes[nx*nz], heights[nx*nz]. */
void gen_world(uint32_t seed, int nx, int ny, int nz,
               uint8_t *blocks, uint8_t *biomes, uint8_t *heights) {
  g_seed = seed;
  memset(blocks, 0, (size_t)nx * nz * ny);
  for (int x = 0; x < nx; x++) {
    for (int z = 0; z < nz; z++) {
      double fx = x, fz = z;
      /* ---- large scale shape ---- */
      double cont = fbm2(fx * 0.011, fz * 0.011, 4, seed + 11u);
      double mount = fbm2(fx * 0.022 + 100.0, fz * 0.022 + 100.0, 4, seed + 23u);
      double hills = fbm2(fx * 0.045, fz * 0.045, 3, seed + 37u);
      double temp = fbm2(fx * 0.017 + 500.0, fz * 0.017 + 500.0, 3, seed + 51u);
      double humid = fbm2(fx * 0.019 + 900.0, fz * 0.019 + 900.0, 3, seed + 67u);
      double t = (cont - 0.5) * 3.2;
      double h = SEA + 8.0 + t * 15.0 + (hills - 0.5) * 10.0;
      double mf = smooth(0.52, 0.72, mount) * smooth(0.42, 0.58, cont);
      h += mf * 30.0 * (0.55 + hills * 0.9);
      /* the world is an island: edges sink into the sea */
      int dEdge = x; if (z < dEdge) dEdge = z; if (nx - 1 - x < dEdge) dEdge = nx - 1 - x; if (nz - 1 - z < dEdge) dEdge = nz - 1 - z;
      double ef = smooth(0.0, 12.0, (double)dEdge);
      h = (SEA - 7.0) + (h - (SEA - 7.0)) * ef;
      if (h > ny - 4) h = ny - 4;
      if (h < 4) h = 4;
      int ih = (int)h;
      double tempH = temp - (h > 40 ? (h - 40) * 0.012 : 0.0);

      int bio;
      if (ih < SEA - 1) bio = B_OCEAN;
      else if (ih <= SEA + 1) bio = B_BEACH;
      else if (ih >= SEA + 17) bio = B_MOUNTAIN;
      else if (tempH < 0.42) bio = humid > 0.5 ? B_TAIGA : B_TUNDRA;
      else if (tempH > 0.57 && humid < 0.50) bio = B_DESERT;
      else if (humid > 0.5) bio = B_FOREST;
      else bio = B_PLAINS;
      biomes[x * nz + z] = (uint8_t)bio;
      heights[x * nz + z] = (uint8_t)ih;

      uint8_t top = DIRT, fill = DIRT; int fdepth = 3;
      switch (bio) {
        case B_OCEAN: {
          double gn = noise2(fx * 0.08, fz * 0.08, seed + 77u);
          top = gn > 0.62 ? GRAVEL : SAND; fill = top == GRAVEL ? GRAVEL : SAND; fdepth = 3; break; }
        case B_BEACH: top = SAND; fill = SAND; fdepth = 3; break;
        case B_DESERT: top = SAND; fill = SANDSTONE; fdepth = 4; break;
        case B_TUNDRA: top = SNOW; fill = DIRT; fdepth = 3; break;
        case B_TAIGA: top = GRASS; fill = DIRT; fdepth = 3; break;
        case B_MOUNTAIN:
          if (ih >= 46 || tempH < 0.36) { top = SNOW; fill = STONE; fdepth = 0; }
          else if (noise2(fx * 0.12, fz * 0.12, seed + 79u) > 0.6) { top = GRAVEL; fill = STONE; fdepth = 0; }
          else if (ih < 38) { top = GRASS; fill = DIRT; fdepth = 2; }
          else { top = STONE; fill = STONE; fdepth = 0; }
          break;
        default: top = GRASS; fill = DIRT; fdepth = 3 + (int)(hills * 2); break;
      }
      uint8_t *col = blocks + ((size_t)x * nz + z) * ny;
      for (int y = 0; y < ny; y++) {
        uint8_t b = AIR;
        if (y == 0) b = BEDROCK;
        else if (y <= 2 && rnd(hash3(x, y, z, seed + 5u)) < (y == 1 ? 0.7 : 0.3)) b = BEDROCK;
        else if (y < ih) {
          int depth = ih - y;
          b = STONE;
          if (depth <= fdepth) b = fill;
          /* ---- ores and pockets (only inside stone) ---- */
          if (b == STONE) {
            if (y <= 11 && noise3(fx * 0.23, y * 0.23, fz * 0.23, seed + 201u) > 0.968) b = DIAMOND_ORE;
            else if (y <= 18 && noise3(fx * 0.20, y * 0.20, fz * 0.20, seed + 211u) > 0.952) b = GOLD_ORE;
            else if (y <= 36 && noise3(fx * 0.19, y * 0.19, fz * 0.19, seed + 221u) > 0.93) b = IRON_ORE;
            else if (y <= 54 && noise3(fx * 0.17, y * 0.17, fz * 0.17, seed + 231u) > 0.905) b = COAL_ORE;
            else if (noise3(fx * 0.11, y * 0.11, fz * 0.11, seed + 241u) > 0.935) b = GRAVEL;
            else if (noise3(fx * 0.10, y * 0.10, fz * 0.10, seed + 251u) > 0.94) b = DIRT;
          }
          /* ---- caves: cheese + spaghetti ---- */
          if (y >= 3 && y < ih - 2 && depth > fdepth) {
            double a = fbm3(fx * 0.040, y * 0.062, fz * 0.040, 2, seed + 301u);
            int carve = a > 0.69;
            if (!carve) {
              double p = noise3(fx * 0.028, y * 0.045, fz * 0.028, seed + 311u) - 0.5;
              double q = noise3(fx * 0.028, y * 0.045 + 50.0, fz * 0.028, seed + 317u) - 0.5;
              carve = (p * p + q * q) < 0.0007;
            }
            if (carve) b = (y <= 4) ? LAVA : AIR;
          }
        } else if (y == ih) {
          b = top;
        } else if (y <= SEA) {
          b = WATER;
          if (y == SEA && bio == B_OCEAN && tempH < 0.30) b = ICE;
        }
        col[y] = b;
      }
      /* the surface block of an underwater column must not be grass */
      if (ih < SEA && col[ih] == GRASS) col[ih] = DIRT;
    }
  }
}
'''

# -------------------------------------------------------------------------- Rust source
RUST_SOURCE = r'''// ============================================================
//  MineKaggle - decor.rs   (Rust, std only)
//  Stage 2 of the world pipeline: cave worms, flora, cabins, ruined towers.
//  usage: decor <seed> <nx> <ny> <nz> <world.bin> <biomes.bin> <out.bin>
//  Voxel layout: idx = (x*NZ + z)*NY + y
// ============================================================
use std::env;
use std::fs;

const AIR: u8 = 0;
const STONE: u8 = 1;
const GRASS: u8 = 2;
const DIRT: u8 = 3;
const COBBLE: u8 = 4;
const PLANKS: u8 = 5;
const WATER: u8 = 7;
const FLOW: u8 = 8;
const SAND: u8 = 9;
const GRAVEL: u8 = 10;
const LOG: u8 = 11;
const LEAVES: u8 = 12;
const SNOW: u8 = 17;
const ICE: u8 = 18;
const CACTUS: u8 = 19;
const GLASS: u8 = 20;
const BRICKS: u8 = 21;
const CRAFTING: u8 = 22;
const FURNACE: u8 = 23;
const TORCH: u8 = 24;
const LAVA: u8 = 25;
const BED: u8 = 28;
const TALLGRASS: u8 = 29;
const FLOWER_R: u8 = 30;
const FLOWER_Y: u8 = 31;
const DEADBUSH: u8 = 32;
const SANDSTONE: u8 = 33;
const MOSSY: u8 = 34;
const GOLD_BLOCK: u8 = 35;
const PINE_LEAVES: u8 = 38;

const B_OCEAN: u8 = 0;
const B_BEACH: u8 = 1;
const B_PLAINS: u8 = 2;
const B_FOREST: u8 = 3;
const B_DESERT: u8 = 4;
const B_TUNDRA: u8 = 5;
const B_MOUNTAIN: u8 = 6;
const B_TAIGA: u8 = 7;
const SEA: i32 = 22;

struct Rng(u64);
impl Rng {
    fn new(seed: u64) -> Rng {
        Rng(seed ^ 0x9E37_79B9_7F4A_7C15)
    }
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    fn f(&mut self) -> f64 {
        (self.next() >> 11) as f64 / ((1u64 << 53) as f64)
    }
    fn range(&mut self, a: i32, b: i32) -> i32 {
        a + (self.next() % ((b - a + 1) as u64)) as i32
    }
}

struct World {
    nx: i32,
    ny: i32,
    nz: i32,
    b: Vec<u8>,
    bio: Vec<u8>,
    reserved: Vec<bool>,
}

impl World {
    fn inb(&self, x: i32, y: i32, z: i32) -> bool {
        x >= 0 && y >= 0 && z >= 0 && x < self.nx && y < self.ny && z < self.nz
    }
    fn idx(&self, x: i32, y: i32, z: i32) -> usize {
        ((x * self.nz + z) * self.ny + y) as usize
    }
    fn get(&self, x: i32, y: i32, z: i32) -> u8 {
        if !self.inb(x, y, z) {
            return 255;
        }
        self.b[self.idx(x, y, z)]
    }
    fn set(&mut self, x: i32, y: i32, z: i32, v: u8) {
        if self.inb(x, y, z) {
            let i = self.idx(x, y, z);
            self.b[i] = v;
        }
    }
    fn biome(&self, x: i32, z: i32) -> u8 {
        self.bio[(x * self.nz + z) as usize]
    }
    fn is_ground(b: u8) -> bool {
        !matches!(b, AIR | TALLGRASS | FLOWER_R | FLOWER_Y | DEADBUSH | LEAVES | PINE_LEAVES | LOG | CACTUS | TORCH | 255)
    }
    /// y of the highest solid ground block in the column (-1 if none)
    fn ground(&self, x: i32, z: i32) -> i32 {
        let mut y = self.ny - 1;
        while y >= 0 {
            if World::is_ground(self.get(x, y, z)) {
                return y;
            }
            y -= 1;
        }
        -1
    }
    fn is_reserved(&self, x: i32, z: i32) -> bool {
        if x < 0 || z < 0 || x >= self.nx || z >= self.nz {
            return true;
        }
        self.reserved[(x * self.nz + z) as usize]
    }
    fn reserve(&mut self, x0: i32, z0: i32, x1: i32, z1: i32) {
        for x in x0..=x1 {
            for z in z0..=z1 {
                if x >= 0 && z >= 0 && x < self.nx && z < self.nz {
                    let i = (x * self.nz + z) as usize;
                    self.reserved[i] = true;
                }
            }
        }
    }
}

#[derive(Default)]
struct Stats {
    worms: u32,
    carved: u64,
    oaks: u32,
    pines: u32,
    cacti: u32,
    plants: u32,
    cabins: u32,
    towers: u32,
}

// ---------------------------------------------------------------- caves
fn carvable(b: u8) -> bool {
    matches!(b, STONE | GRASS | DIRT | SAND | GRAVEL | 13 | 14 | 15 | 16 | SNOW | SANDSTONE)
}

fn carve_sphere(w: &mut World, cx: f64, cy: f64, cz: f64, r: f64, st: &mut Stats) {
    let ir = r.ceil() as i32;
    let (bx, by, bz) = (cx.floor() as i32, cy.floor() as i32, cz.floor() as i32);
    for dx in -ir..=ir {
        for dy in -ir..=ir {
            for dz in -ir..=ir {
                let d = (dx * dx) as f64 + (dy * dy) as f64 * 1.5 + (dz * dz) as f64;
                if d > r * r {
                    continue;
                }
                let (x, y, z) = (bx + dx, by + dy, bz + dz);
                if y < 3 || x < 2 || z < 2 || x >= w.nx - 2 || z >= w.nz - 2 || y >= w.ny - 2 {
                    continue;
                }
                if !carvable(w.get(x, y, z)) {
                    continue;
                }
                let wet = |b: u8| b == WATER || b == FLOW || b == ICE;
                if wet(w.get(x, y + 1, z)) || wet(w.get(x + 1, y, z)) || wet(w.get(x - 1, y, z)) || wet(w.get(x, y, z + 1)) || wet(w.get(x, y, z - 1)) {
                    continue;
                }
                w.set(x, y, z, if y <= 4 { LAVA } else { AIR });
                st.carved += 1;
            }
        }
    }
}

fn cave_worms(w: &mut World, rng: &mut Rng, count: i32, st: &mut Stats) {
    for _ in 0..count {
        let x0 = rng.range(14, w.nx - 15) as f64;
        let z0 = rng.range(14, w.nz - 15) as f64;
        let g = w.ground(x0 as i32, z0 as i32);
        let from_surface = rng.f() < 0.4 && g > SEA + 2;
        let mut y = if from_surface { (g - 1) as f64 } else { rng.range(9, 36) as f64 };
        let (mut x, mut z) = (x0, z0);
        let mut yaw = rng.f() * std::f64::consts::TAU;
        let mut pitch: f64 = if from_surface { -0.4 } else { 0.0 };
        let r0 = 1.3 + rng.f() * 1.5;
        let steps = rng.range(90, 220);
        for s in 0..steps {
            x += pitch.cos() * yaw.cos();
            y += pitch.sin();
            z += pitch.cos() * yaw.sin();
            yaw += (rng.f() - 0.5) * 0.55;
            pitch = pitch * 0.9 + (rng.f() - 0.5) * 0.3;
            if y < 8.0 {
                pitch += 0.12;
            }
            if y > (w.ny - 14) as f64 {
                pitch -= 0.12;
            }
            pitch = pitch.max(-0.7).min(0.7);
            let r = r0 * (0.8 + 0.45 * ((s as f64) * 0.09).sin());
            carve_sphere(w, x, y, z, r, st);
            if x < 4.0 || z < 4.0 || x > (w.nx - 4) as f64 || z > (w.nz - 4) as f64 {
                break;
            }
        }
        st.worms += 1;
    }
}

// ---------------------------------------------------------------- trees
fn put_leaf(w: &mut World, x: i32, y: i32, z: i32, leaf: u8) {
    if w.get(x, y, z) == AIR || matches!(w.get(x, y, z), TALLGRASS | FLOWER_R | FLOWER_Y) {
        w.set(x, y, z, leaf);
    }
}

fn oak(w: &mut World, rng: &mut Rng, x: i32, g: i32, z: i32) {
    let h = rng.range(4, 6);
    let top = g + h;
    for dy in -2i32..=1 {
        let r: i32 = if dy <= -1 { 2 } else { 1 };
        for dx in -r..=r {
            for dz in -r..=r {
                if r == 2 && dx.abs() == 2 && dz.abs() == 2 && rng.f() < 0.55 {
                    continue;
                }
                if r == 1 && dy == 1 && dx.abs() == 1 && dz.abs() == 1 {
                    continue;
                }
                put_leaf(w, x + dx, top + dy, z + dz, LEAVES);
            }
        }
    }
    for y in (g + 1)..=top {
        w.set(x, y, z, LOG);
    }
    if w.get(x, g, z) == GRASS {
        w.set(x, g, z, DIRT);
    }
}

fn pine(w: &mut World, rng: &mut Rng, x: i32, g: i32, z: i32) {
    let h = rng.range(6, 9);
    let top = g + h;
    let mut y = g + 2;
    while y <= top + 1 {
        let k = top + 1 - y;
        let r = ((k + 1) / 2).min(3);
        for dx in -r..=r {
            for dz in -r..=r {
                if r == 0 {
                    if dx == 0 && dz == 0 {
                        put_leaf(w, x, y, z, PINE_LEAVES);
                    }
                } else if dx * dx + dz * dz <= r * r + 1 {
                    put_leaf(w, x + dx, y, z + dz, PINE_LEAVES);
                }
            }
        }
        y += 1;
    }
    for yy in (g + 1)..=top {
        w.set(x, yy, z, LOG);
    }
}

fn cactus(w: &mut World, rng: &mut Rng, x: i32, g: i32, z: i32) -> bool {
    for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
        if w.get(x + dx, g + 1, z + dz) != AIR {
            return false;
        }
    }
    let h = rng.range(1, 3);
    for y in 1..=h {
        w.set(x, g + y, z, CACTUS);
    }
    true
}

// ---------------------------------------------------------------- structures
fn clear_box(w: &mut World, x0: i32, y0: i32, z0: i32, x1: i32, y1: i32, z1: i32) {
    for x in x0..=x1 {
        for z in z0..=z1 {
            for y in y0..=y1 {
                if w.get(x, y, z) != AIR && w.get(x, y, z) != 255 {
                    w.set(x, y, z, AIR);
                }
            }
        }
    }
}

fn site_ok(w: &World, x0: i32, z0: i32, sx: i32, sz: i32, max_delta: i32) -> Option<(i32, i32)> {
    let mut lo = 999;
    let mut hi = -999;
    for x in x0 - 1..=x0 + sx {
        for z in z0 - 1..=z0 + sz {
            if w.is_reserved(x, z) {
                return None;
            }
            let g = w.ground(x, z);
            let b = w.get(x, g, z);
            if g <= SEA || matches!(b, WATER | FLOW | ICE | LAVA) {
                return None;
            }
            let bi = w.biome(x, z);
            if bi == B_OCEAN || bi == B_BEACH {
                return None;
            }
            lo = lo.min(g);
            hi = hi.max(g);
        }
    }
    if hi - lo > max_delta {
        return None;
    }
    Some((lo, hi))
}

fn foundation(w: &mut World, x: i32, z: i32, gy: i32, mat: u8) {
    let mut y = w.ground(x, z);
    if y < 1 {
        y = 1;
    }
    while y <= gy {
        w.set(x, y, z, mat);
        y += 1;
    }
}

fn cabin(w: &mut World, rng: &mut Rng, x0: i32, z0: i32, gy: i32) {
    let (sx, sz) = (7, 6);
    let desert = w.biome(x0 + 3, z0 + 3) == B_DESERT;
    let wall = if desert { SANDSTONE } else { PLANKS };
    clear_box(w, x0 - 1, gy + 1, z0 - 1, x0 + sx, gy + 8, z0 + sz);
    for x in x0..x0 + sx {
        for z in z0..z0 + sz {
            foundation(w, x, z, gy, COBBLE);
            w.set(x, gy, z, PLANKS);
            let edge = x == x0 || x == x0 + sx - 1 || z == z0 || z == z0 + sz - 1;
            let corner = (x == x0 || x == x0 + sx - 1) && (z == z0 || z == z0 + sz - 1);
            if edge {
                for y in 1..=3 {
                    let b = if corner { LOG } else { wall };
                    w.set(x, gy + y, z, b);
                }
            }
            w.set(x, gy + 4, z, if edge { COBBLE } else { PLANKS });
        }
    }
    // windows
    for dy in [2] {
        for dx in [2, 4] {
            w.set(x0 + dx, gy + dy, z0, GLASS);
            w.set(x0 + dx, gy + dy, z0 + sz - 1, GLASS);
        }
        for dz in [2, 3] {
            w.set(x0, gy + dy, z0 + dz, GLASS);
            w.set(x0 + sx - 1, gy + dy, z0 + dz, GLASS);
        }
    }
    // door (south side, centre) + porch step
    let dxc = x0 + sx / 2;
    w.set(dxc, gy + 1, z0 + sz - 1, AIR);
    w.set(dxc, gy + 2, z0 + sz - 1, AIR);
    w.set(dxc, gy + 1, z0 + sz, if rng.f() < 0.5 { AIR } else { AIR });
    // furniture
    w.set(x0 + 1, gy + 1, z0 + 1, CRAFTING);
    w.set(x0 + 2, gy + 1, z0 + 1, FURNACE);
    w.set(x0 + sx - 2, gy + 1, z0 + 1, BED);
    w.set(x0 + 4, gy + 1, z0 + 1, TORCH);
    w.set(x0 + 1, gy + 1, z0 + sz - 2, TORCH);
    w.set(x0 + sx - 2, gy + 1, z0 + sz - 2, TORCH);
    w.reserve(x0 - 2, z0 - 2, x0 + sx + 1, z0 + sz + 1);
}

fn tower(w: &mut World, rng: &mut Rng, x0: i32, z0: i32, gy: i32) {
    let s = 5;
    let hgt = rng.range(9, 14);
    clear_box(w, x0 - 1, gy + 1, z0 - 1, x0 + s, gy + hgt + 2, z0 + s);
    for x in x0..x0 + s {
        for z in z0..z0 + s {
            foundation(w, x, z, gy, COBBLE);
            w.set(x, gy, z, BRICKS);
            let edge = x == x0 || x == x0 + s - 1 || z == z0 || z == z0 + s - 1;
            if edge {
                let col_h = hgt - rng.range(0, 4) * (if rng.f() < 0.5 { 1 } else { 0 });
                for y in 1..=col_h {
                    let r = rng.f();
                    let b = if r < 0.55 { BRICKS } else if r < 0.85 { MOSSY } else { COBBLE };
                    if y > 2 && rng.f() < 0.05 {
                        continue;
                    }
                    w.set(x, gy + y, z, b);
                }
            }
        }
    }
    // door
    w.set(x0 + 2, gy + 1, z0 + s - 1, AIR);
    w.set(x0 + 2, gy + 2, z0 + s - 1, AIR);
    // arrow slits
    for y in [4, 8] {
        w.set(x0 + 2, gy + y, z0, AIR);
        w.set(x0, gy + y, z0 + 2, AIR);
    }
    // middle floor with a hole in one corner
    for x in (x0 + 1)..(x0 + s - 1) {
        for z in (z0 + 1)..(z0 + s - 1) {
            if !(x == x0 + 1 && z == z0 + 1) {
                w.set(x, gy + 5, z, PLANKS);
            }
        }
    }
    w.set(x0 + 3, gy + 1, z0 + 1, TORCH);
    w.set(x0 + 3, gy + 6, z0 + 3, TORCH);
    // treasure
    w.set(x0 + 2, gy + 1, z0 + 2, GOLD_BLOCK);
    w.set(x0 + 2, gy, z0 + 2, 27); // TNT under the gold
    w.reserve(x0 - 2, z0 - 2, x0 + s + 1, z0 + s + 1);
}

fn structures(w: &mut World, rng: &mut Rng, st: &mut Stats) {
    let mut tries = 0;
    while st.cabins < 7 && tries < 400 {
        tries += 1;
        let x0 = rng.range(10, w.nx - 20);
        let z0 = rng.range(10, w.nz - 20);
        if let Some((_lo, hi)) = site_ok(w, x0, z0, 7, 6, 1) {
            cabin(w, rng, x0, z0, hi);
            st.cabins += 1;
        }
    }
    tries = 0;
    while st.towers < 5 && tries < 400 {
        tries += 1;
        let x0 = rng.range(10, w.nx - 18);
        let z0 = rng.range(10, w.nz - 18);
        if let Some((_lo, hi)) = site_ok(w, x0, z0, 5, 5, 2) {
            tower(w, rng, x0, z0, hi);
            st.towers += 1;
        }
    }
}

// ---------------------------------------------------------------- flora
fn flora(w: &mut World, rng: &mut Rng, st: &mut Stats) {
    let mut tree_map = vec![false; (w.nx * w.nz) as usize];
    for x in 3..w.nx - 3 {
        for z in 3..w.nz - 3 {
            if w.is_reserved(x, z) {
                continue;
            }
            let g = w.ground(x, z);
            if g <= SEA || g >= w.ny - 14 {
                continue;
            }
            let top = w.get(x, g, z);
            if w.get(x, g + 1, z) != AIR {
                continue;
            }
            let bio = w.biome(x, z);
            let r = rng.f();
            let near_tree = {
                let mut n = false;
                for dx in -2..=2 {
                    for dz in -2..=2 {
                        if tree_map[((x + dx) * w.nz + (z + dz)) as usize] {
                            n = true;
                        }
                    }
                }
                n
            };
            match bio {
                B_PLAINS => {
                    if top == GRASS && r < 0.004 && !near_tree {
                        oak(w, rng, x, g, z);
                        tree_map[(x * w.nz + z) as usize] = true;
                        st.oaks += 1;
                    } else if top == GRASS && r < 0.16 {
                        w.set(x, g + 1, z, TALLGRASS);
                        st.plants += 1;
                    } else if top == GRASS && r < 0.19 {
                        w.set(x, g + 1, z, if rng.f() < 0.5 { FLOWER_R } else { FLOWER_Y });
                        st.plants += 1;
                    }
                }
                B_FOREST => {
                    if top == GRASS && r < 0.05 && !near_tree {
                        oak(w, rng, x, g, z);
                        tree_map[(x * w.nz + z) as usize] = true;
                        st.oaks += 1;
                    } else if top == GRASS && r < 0.14 {
                        w.set(x, g + 1, z, TALLGRASS);
                        st.plants += 1;
                    } else if top == GRASS && r < 0.15 {
                        w.set(x, g + 1, z, if rng.f() < 0.5 { FLOWER_R } else { FLOWER_Y });
                        st.plants += 1;
                    }
                }
                B_TAIGA => {
                    if (top == GRASS || top == SNOW) && r < 0.045 && !near_tree {
                        pine(w, rng, x, g, z);
                        tree_map[(x * w.nz + z) as usize] = true;
                        st.pines += 1;
                    } else if top == GRASS && r < 0.08 {
                        w.set(x, g + 1, z, TALLGRASS);
                        st.plants += 1;
                    }
                }
                B_TUNDRA => {
                    if top == SNOW && r < 0.004 && !near_tree {
                        pine(w, rng, x, g, z);
                        tree_map[(x * w.nz + z) as usize] = true;
                        st.pines += 1;
                    }
                }
                B_DESERT => {
                    if top == SAND && r < 0.006 {
                        if cactus(w, rng, x, g, z) {
                            st.cacti += 1;
                        }
                    } else if top == SAND && r < 0.02 {
                        w.set(x, g + 1, z, DEADBUSH);
                        st.plants += 1;
                    }
                }
                B_MOUNTAIN => {
                    if top == GRASS && r < 0.006 && !near_tree {
                        oak(w, rng, x, g, z);
                        tree_map[(x * w.nz + z) as usize] = true;
                        st.oaks += 1;
                    } else if top == GRASS && r < 0.05 {
                        w.set(x, g + 1, z, TALLGRASS);
                        st.plants += 1;
                    } else if (top == SNOW || top == STONE) && g < 50 && r < 0.003 && !near_tree {
                        pine(w, rng, x, g, z);
                        tree_map[(x * w.nz + z) as usize] = true;
                        st.pines += 1;
                    }
                }
                _ => {}
            }
        }
    }
    let _ = (GRAVEL, B_OCEAN);
}

fn main() {
    let a: Vec<String> = env::args().collect();
    if a.len() < 8 {
        eprintln!("usage: decor seed nx ny nz world biomes out");
        std::process::exit(2);
    }
    let seed: u64 = a[1].parse().unwrap();
    let nx: i32 = a[2].parse().unwrap();
    let ny: i32 = a[3].parse().unwrap();
    let nz: i32 = a[4].parse().unwrap();
    let blocks = fs::read(&a[5]).expect("read world");
    let bio = fs::read(&a[6]).expect("read biomes");
    if blocks.len() != (nx * ny * nz) as usize || bio.len() != (nx * nz) as usize {
        eprintln!("size mismatch");
        std::process::exit(3);
    }
    let mut w = World { nx, ny, nz, b: blocks, bio, reserved: vec![false; (nx * nz) as usize] };
    let mut rng = Rng::new(seed.wrapping_mul(0x2545_F491_4F6C_DD1D) ^ 0xD1B5_4A32_D192_ED03);
    let mut st = Stats::default();
    cave_worms(&mut w, &mut rng, (nx * nz / 520) as i32, &mut st);
    structures(&mut w, &mut rng, &mut st);
    flora(&mut w, &mut rng, &mut st);
    fs::write(&a[7], &w.b).expect("write world");
    println!(
        "{{\"worms\":{},\"carved\":{},\"oaks\":{},\"pines\":{},\"cacti\":{},\"plants\":{},\"cabins\":{},\"towers\":{}}}",
        st.worms, st.carved, st.oaks, st.pines, st.cacti, st.plants, st.cabins, st.towers
    );
}
'''

# ------------------------------------------------------- the game (HTML + CSS + JS, WebGL)
GAME_TEMPLATE = r'''<!DOCTYPE html>
<html lang="zh">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>MineKaggle</title>
<style>
*{box-sizing:border-box;margin:0;padding:0}
html,body{width:100%;height:100%;overflow:hidden;background:#000;font-family:"Microsoft YaHei","PingFang SC",system-ui,-apple-system,"Segoe UI",sans-serif;color:#fff;user-select:none;-webkit-user-select:none}
#app{position:relative;width:100%;height:100%;overflow:hidden;background:#0b1220}
#gl{position:absolute;inset:0;width:100%;height:100%;display:block;outline:none;cursor:crosshair}
#hud{position:absolute;inset:0;pointer-events:none;display:none}
#vig{position:absolute;inset:0;transition:background .1s}
#cross{position:absolute;left:50%;top:50%;width:22px;height:22px;transform:translate(-50%,-50%);mix-blend-mode:difference}
#cross:before,#cross:after{content:"";position:absolute;background:#fff}
#cross:before{left:10px;top:3px;width:2px;height:16px}#cross:after{left:3px;top:10px;width:16px;height:2px}
#tip{position:absolute;left:50%;top:calc(50% + 24px);transform:translateX(-50%);font-size:13px;text-shadow:0 1px 3px #000,0 0 6px #000;opacity:.9;white-space:nowrap}
#msg{position:absolute;top:12%;left:50%;transform:translateX(-50%);background:rgba(0,0,0,.55);padding:8px 16px;border-radius:8px;font-size:15px;opacity:0;transition:opacity .4s;max-width:80%;text-align:center;border:1px solid rgba(255,255,255,.15)}
#msg.show{opacity:1}
#clock{position:absolute;left:10px;top:8px;font-size:13px;text-shadow:0 1px 3px #000;background:rgba(0,0,0,.35);padding:3px 8px;border-radius:6px}
#dbg{display:none;position:absolute;left:10px;top:36px;font:12px/1.45 Consolas,monospace;background:rgba(0,0,0,.5);padding:6px 9px;border-radius:6px;color:#e8ffe8}
#mini{position:absolute;right:10px;top:10px;width:128px;height:128px;border:2px solid rgba(0,0,0,.7);border-radius:6px;image-rendering:pixelated;box-shadow:0 2px 10px #0008}
#mini.big{width:min(70vh,520px);height:min(70vh,520px);right:50%;top:50%;transform:translate(50%,-50%);border-width:3px}
#hand{position:absolute;right:calc(50% - 360px);bottom:-14px;width:260px;height:260px;image-rendering:pixelated;transform-origin:80% 100%;filter:drop-shadow(0 6px 6px rgba(0,0,0,.5));rotate:-8deg}
#hand.swing{animation:swing .28s ease-out}
@keyframes swing{0%{translate:0 0;rotate:0deg}35%{translate:-60px -50px;rotate:-38deg}100%{translate:0 0;rotate:0deg}}
#bars{position:absolute;left:50%;bottom:10px;transform:translateX(-50%);display:flex;flex-direction:column;align-items:stretch;gap:4px;pointer-events:auto}
#vitals{display:flex;justify-content:space-between;gap:20px}
#hearts,#food{display:flex;gap:1px;font-size:17px;text-shadow:0 1px 2px #000}
#food{flex-direction:row-reverse}
#hearts .ht.full{color:#ee2b2b}#hearts .ht.half{color:#ee2b2b;opacity:.55}#hearts .ht.empty{color:#401414}
#hearts .shake{animation:shk .25s infinite}@keyframes shk{50%{transform:translateY(-2px)}}
#food .fd.full{filter:none}#food .fd.half{opacity:.55}#food .fd.empty{filter:grayscale(1) brightness(.35)}
#airbar{display:flex;gap:2px;justify-content:flex-end;color:#7fd4ff;font-size:12px;visibility:hidden;text-shadow:0 0 4px #09f}
#hotbar{display:flex;gap:3px;padding:3px;background:rgba(10,10,14,.55);border:2px solid #000;border-radius:6px}
.hslot{position:relative;width:46px;height:46px;background:rgba(120,120,130,.35);border:2px solid #2a2a30;display:flex;align-items:center;justify-content:center;cursor:pointer}
.hslot.sel{border-color:#fff;background:rgba(255,255,255,.22);transform:translateY(-3px);box-shadow:0 0 12px #fff6}
.hslot img,.slot img{width:34px;height:34px;image-rendering:pixelated;pointer-events:none}
.hslot b,.slot b{position:absolute;right:2px;bottom:0;font-size:13px;text-shadow:1px 1px 0 #000,-1px -1px 0 #000,1px -1px 0 #000,-1px 1px 0 #000}
.hslot i,.slot i{position:absolute;left:3px;bottom:2px;height:3px;border-radius:2px}
#screen{display:none;position:absolute;inset:0;background:rgba(0,0,0,.55);align-items:center;justify-content:center;gap:16px;z-index:20}
.panel{background:#c6c6c6;border:4px solid #fff;border-right-color:#555;border-bottom-color:#555;padding:12px 14px;border-radius:4px;color:#333;display:flex;flex-direction:column;gap:10px;box-shadow:0 10px 40px #000a;max-height:96%;overflow:auto}
.ptitle{font-weight:700;font-size:15px;display:flex;gap:8px;align-items:center}.ptitle span{margin-right:auto}
.tab{font:12px inherit;padding:4px 10px;border:2px solid #555;background:#9a9a9a;cursor:pointer;color:#222}.tab.on{background:#e8e8e8}
.slot{position:relative;width:42px;height:42px;background:#8b8b8b;border:2px solid #373737;border-right-color:#fff;border-bottom-color:#fff;display:flex;align-items:center;justify-content:center;cursor:pointer}
.slot:hover{background:#b0b0c0}.slot.big{width:56px;height:56px}.slot.big img{width:44px;height:44px}
.igrid{display:grid;grid-template-columns:repeat(9,42px);gap:0}.igrid.hot{margin-top:4px;padding-top:8px;border-top:3px solid #8b8b8b}
.crow{display:flex;align-items:center;justify-content:center;gap:22px}.cgrid{display:grid;gap:0}.cgrid.g2{grid-template-columns:repeat(2,42px)}.cgrid.g3{grid-template-columns:repeat(3,42px)}
.arrow{font-size:30px;color:#555}.frow{display:flex;align-items:center;justify-content:center;gap:20px}.fcol{display:flex;flex-direction:column;align-items:center;gap:2px}
.flame{font-size:22px;filter:grayscale(1) brightness(.5)}.flame.on{filter:none;animation:fl .4s infinite alternate}@keyframes fl{to{transform:scale(1.15)}}
.fprog{width:60px;height:14px;background:#777;border:2px solid #333}.fprog div{height:100%;background:#2a2}
.palette{display:grid;grid-template-columns:repeat(10,42px);gap:0;max-height:300px;overflow:auto}
.trash{background:#9a4a4a;color:#fff;padding:6px;text-align:center;cursor:pointer;font-size:13px;border-radius:3px}
.rbook{background:#b7b7b7;border:4px solid #fff;border-right-color:#555;border-bottom-color:#555;padding:10px;color:#222;width:250px;max-height:92%;display:flex;flex-direction:column;gap:8px;border-radius:4px}
.rtitle{font-weight:700;font-size:14px}.rtitle small{font-weight:400;color:#555}
.rlist{display:grid;grid-template-columns:repeat(5,42px);gap:2px;overflow:auto;align-content:start}
.rec{position:relative;width:42px;height:42px;background:#8f8f8f;border:2px solid #555;display:flex;align-items:center;justify-content:center;cursor:pointer;opacity:.45}
.rec.ok{opacity:1;border-color:#2c9a2c;background:#a5c9a5;box-shadow:0 0 6px #2c9a2c88}.rec img{width:32px;height:32px;image-rendering:pixelated}.rec b{position:absolute;right:1px;bottom:0;font-size:11px;color:#fff;text-shadow:1px 1px 0 #000}
#cursor{position:fixed;left:-100px;top:-100px;width:40px;height:40px;transform:translate(-50%,-50%);pointer-events:none;z-index:100}
#cursor img{width:36px;height:36px;image-rendering:pixelated}#cursor b{position:absolute;right:0;bottom:0;font-size:13px;text-shadow:1px 1px 0 #000}#cursor i{display:none}
#menu{display:none;position:absolute;inset:0;z-index:30;background:radial-gradient(ellipse at center,rgba(5,10,20,.35),rgba(5,10,20,.8));backdrop-filter:blur(2px);overflow:auto}
#menu>*{margin:auto}
#menu.titlemenu{background:linear-gradient(180deg,rgba(5,10,25,.25),rgba(5,10,25,.82));padding-top:2vh}
#menu.titlemenu>*{margin:0 auto auto}
.logo{font:900 56px/1 "Courier New",monospace;letter-spacing:6px;color:#e8e8e8;text-shadow:4px 4px 0 #444,6px 6px 0 #222;text-align:center}.logo span{color:#6ee06e;text-shadow:4px 4px 0 #1e5a1e,6px 6px 0 #123512}
.title{display:flex;flex-direction:column;align-items:center;gap:8px;width:min(1040px,96%)}.sub{color:#b9d4ff;font-size:14px;margin-bottom:6px;text-shadow:0 1px 4px #000}
.tcols{display:flex;gap:20px;width:100%;align-items:flex-start;justify-content:center;flex-wrap:wrap}.tleft{display:flex;flex-direction:column;gap:10px;width:340px}.tright{display:flex;flex-direction:column;gap:10px;width:min(620px,100%)}
button.big{font:700 17px inherit;font-family:inherit;padding:13px 16px;background:linear-gradient(#7a7a7a,#585858);color:#fff;border:3px solid #111;border-top-color:#bbb;border-left-color:#bbb;cursor:pointer;text-shadow:2px 2px 0 #222;pointer-events:auto}
button.big:hover{background:linear-gradient(#6f8fe0,#4a62b5)}button.big.alt{background:linear-gradient(#5a7a5a,#3d5a3d)}
.mini-help{font-size:12px;line-height:1.7;background:rgba(0,0,0,.5);padding:10px 12px;border-radius:8px;color:#d8e6ff;border:1px solid rgba(255,255,255,.12)}
.prev{background:rgba(0,0,0,.5);border-radius:10px;padding:10px;border:1px solid rgba(255,255,255,.12);display:flex;flex-direction:column;align-items:center;gap:6px}.prev img{width:200px;height:200px;image-rendering:pixelated;border:2px solid #000;border-radius:4px}.cap{font-size:12px;color:#aac}
.rep{background:rgba(0,0,0,.55);border-radius:10px;padding:10px 12px;border:1px solid rgba(255,255,255,.12);font-size:12px}.rt{font-weight:700;color:#8fd;margin-bottom:6px}
.rep table{width:100%;border-collapse:collapse}.rep td{padding:2px 6px;border-bottom:1px solid rgba(255,255,255,.07);vertical-align:top}.rep tr.ok td:first-child{color:#6f6}.rep tr.bad td:first-child{color:#fa6}.rep tr.bad{opacity:.8}
.stat{margin-top:6px;color:#bcd;line-height:1.6}
.pause{display:flex;flex-direction:column;gap:9px;width:380px;max-width:94%;padding:20px;background:rgba(20,22,30,.82);border:2px solid #556;border-radius:10px}.pause h2{text-align:center;margin-bottom:4px}.pause.dead{background:rgba(90,10,10,.8);text-align:center}.pause.dead h2{font-size:30px;color:#ff7b7b}
.setd{background:rgba(0,0,0,.35);padding:8px 10px;border-radius:8px;font-size:13px;pointer-events:auto}.setd summary{cursor:pointer;font-weight:700;margin-bottom:6px}
.set{display:flex;flex-direction:column;gap:6px}.set label{display:flex;flex-direction:column;font-size:12px;gap:2px}.set label.chk{flex-direction:row;gap:6px;align-items:center}.set input[type=range]{width:100%}
#loading{position:absolute;inset:0;z-index:50;background:radial-gradient(circle at 50% 40%,#16233b,#05080f);display:flex;flex-direction:column;align-items:center;justify-content:center;gap:22px}
#lbarw{width:min(420px,70%);height:14px;background:#111;border:2px solid #556;border-radius:7px;overflow:hidden}#lbar{height:100%;width:0;background:linear-gradient(90deg,#3fae3f,#9cf06a);transition:width .15s}#lt{font-size:14px;color:#aac;text-align:center;padding:0 20px}

</style>
</head>
<body>
<div id="app">
  <canvas id="gl" tabindex="0"></canvas>
  <div id="hud">
    <div id="vig"></div>
    <div id="cross"></div>
    <div id="tip"></div>
    <div id="msg"></div>
    <div id="clock"></div>
    <pre id="dbg"></pre>
    <canvas id="mini" width="128" height="128"></canvas>
    <canvas id="hand" width="48" height="48"></canvas>
    <div id="bars">
      <div id="vitals"><div id="hearts"></div><div id="food"></div></div>
      <div id="airbar"></div>
      <div id="hotbar"></div>
    </div>
  </div>
  <div id="screen"></div>
  <div id="cursor"></div>
  <div id="menu"></div>
  <div id="loading">
    <div class="logo">MINE<span>KAGGLE</span></div>
    <div id="lbarw"><div id="lbar"></div></div>
    <div id="lt">启动中…</div>
  </div>
</div>
<script>
window.__MK = /*__MK_DATA__*/null;
</script>
<script>
/* ---- 01_blocks.js ---- */
'use strict';
/* ================= MineKaggle :: blocks, items, recipes ================= */
const B = {AIR:0,STONE:1,GRASS:2,DIRT:3,COBBLE:4,PLANKS:5,BEDROCK:6,WATER:7,FLOW:8,SAND:9,GRAVEL:10,LOG:11,LEAVES:12,COAL_ORE:13,IRON_ORE:14,GOLD_ORE:15,DIAMOND_ORE:16,SNOW:17,ICE:18,CACTUS:19,GLASS:20,BRICKS:21,CRAFTING:22,FURNACE:23,TORCH:24,LAVA:25,OBSIDIAN:26,TNT:27,BED:28,TALLGRASS:29,FLOWER_R:30,FLOWER_Y:31,DEADBUSH:32,SANDSTONE:33,MOSSY:34,GOLD_BLOCK:35,IRON_BLOCK:36,DIAMOND_BLOCK:37,PINE_LEAVES:38,FURNACE_ON:39};
const I = {STICK:256,COAL:257,IRON_INGOT:258,GOLD_INGOT:259,DIAMOND:260,APPLE:261,RAW_PORK:262,COOKED_PORK:263,ROTTEN:264,GUNPOWDER:265,FIBER:266,TOOL0:270};
const TILE_NAMES = ['stone','dirt','grass_top','grass_side','cobble','planks','bedrock','water','sand','gravel','log_side','log_top','leaves','pine_leaves','coal_ore','iron_ore','gold_ore','diamond_ore','snow','ice','cactus_side','cactus_top','glass','bricks','crafting_top','crafting_side','crafting_front','furnace_front','furnace_front_on','furnace_side','furnace_top','torch','lava','obsidian','tnt_side','tnt_top','tnt_bottom','bed_top','bed_side','tallgrass','flower_r','flower_y','deadbush','sandstone_top','sandstone_side','mossy','gold_block','iron_block','diamond_block','crack0','crack1','crack2','crack3','crack4','crack5','crack6','crack7','crack8','crack9'];
const T = {}; TILE_NAMES.forEach((n, i) => T[n] = i);
const SH = {CUBE:0, CROSS:1, TORCH:2, SLAB:3, LIQ:4};

const BL = new Array(256).fill(null);
function def(id, name, o) { BL[id] = Object.assign({id, name, sh:0, op:true, so:true, hd:1, tl:'', tr:-1, em:0, tc:false, hh:1, snd:'stone', front:-1}, o); }
const all = n => [T[n],T[n],T[n],T[n],T[n],T[n]];
const tb = (top, bot, side) => [T[side],T[side],T[top],T[bot],T[side],T[side]];

def(B.STONE,'石头',{t:all('stone'),hd:1.5,tl:'pick',tr:0,dr:B.COBBLE});
def(B.GRASS,'草方块',{t:[T.grass_side,T.grass_side,T.grass_top,T.dirt,T.grass_side,T.grass_side],hd:0.6,tl:'shovel',snd:'grass',dr:B.DIRT});
def(B.DIRT,'泥土',{t:all('dirt'),hd:0.5,tl:'shovel',snd:'grass'});
def(B.COBBLE,'圆石',{t:all('cobble'),hd:2,tl:'pick',tr:0});
def(B.PLANKS,'木板',{t:all('planks'),hd:2,tl:'axe',snd:'wood'});
def(B.BEDROCK,'基岩',{t:all('bedrock'),hd:-1,dr:0});
def(B.WATER,'水',{t:all('water'),sh:4,op:false,so:false,hd:-1,dr:0});
def(B.FLOW,'流水',{t:all('water'),sh:4,op:false,so:false,hd:-1,dr:0});
def(B.SAND,'沙子',{t:all('sand'),hd:0.5,tl:'shovel',snd:'sand'});
def(B.GRAVEL,'沙砾',{t:all('gravel'),hd:0.6,tl:'shovel',snd:'sand'});
def(B.LOG,'原木',{t:tb('log_top','log_top','log_side'),hd:2,tl:'axe',snd:'wood'});
def(B.LEAVES,'树叶',{t:all('leaves'),op:false,tc:true,hd:0.2,snd:'grass',dr:0});
def(B.COAL_ORE,'煤矿石',{t:all('coal_ore'),hd:3,tl:'pick',tr:0,dr:I.COAL});
def(B.IRON_ORE,'铁矿石',{t:all('iron_ore'),hd:3,tl:'pick',tr:1});
def(B.GOLD_ORE,'金矿石',{t:all('gold_ore'),hd:3,tl:'pick',tr:2});
def(B.DIAMOND_ORE,'钻石矿石',{t:all('diamond_ore'),hd:3,tl:'pick',tr:2,dr:I.DIAMOND});
def(B.SNOW,'雪块',{t:all('snow'),hd:0.2,tl:'shovel',snd:'grass'});
def(B.ICE,'冰',{t:all('ice'),op:false,tc:true,hd:0.5,tl:'pick',snd:'glass',dr:0});
def(B.CACTUS,'仙人掌',{t:tb('cactus_top','cactus_top','cactus_side'),op:false,hd:0.4,snd:'grass'});
def(B.GLASS,'玻璃',{t:all('glass'),op:false,tc:true,hd:0.3,snd:'glass',dr:0});
def(B.BRICKS,'石砖',{t:all('bricks'),hd:2,tl:'pick',tr:0});
def(B.CRAFTING,'工作台',{t:[T.crafting_side,T.crafting_side,T.crafting_top,T.planks,T.crafting_side,T.crafting_side],front:T.crafting_front,hd:2.5,tl:'axe',snd:'wood'});
def(B.FURNACE,'熔炉',{t:[T.furnace_side,T.furnace_side,T.furnace_top,T.furnace_top,T.furnace_side,T.furnace_side],front:T.furnace_front,hd:3.5,tl:'pick',tr:0});
def(B.FURNACE_ON,'熔炉(燃烧)',{t:[T.furnace_side,T.furnace_side,T.furnace_top,T.furnace_top,T.furnace_side,T.furnace_side],front:T.furnace_front_on,hd:3.5,tl:'pick',tr:0,em:13,dr:B.FURNACE});
def(B.TORCH,'火把',{t:all('torch'),sh:2,op:false,so:false,hd:0,em:14,snd:'wood'});
def(B.LAVA,'岩浆',{t:all('lava'),op:false,so:false,hd:-1,em:15,dr:0,sh:0});
def(B.OBSIDIAN,'黑曜石',{t:all('obsidian'),hd:50,tl:'pick',tr:3});
def(B.TNT,'TNT',{t:[T.tnt_side,T.tnt_side,T.tnt_top,T.tnt_bottom,T.tnt_side,T.tnt_side],hd:0,snd:'grass'});
def(B.BED,'床',{t:[T.bed_side,T.bed_side,T.bed_top,T.planks,T.bed_side,T.bed_side],sh:3,hh:0.5625,op:false,hd:0.2,snd:'wood'});
def(B.TALLGRASS,'草丛',{t:all('tallgrass'),sh:1,op:false,so:false,hd:0,snd:'grass',dr:0});
def(B.FLOWER_R,'红色花',{t:all('flower_r'),sh:1,op:false,so:false,hd:0,snd:'grass'});
def(B.FLOWER_Y,'黄色花',{t:all('flower_y'),sh:1,op:false,so:false,hd:0,snd:'grass'});
def(B.DEADBUSH,'枯萎的灌木',{t:all('deadbush'),sh:1,op:false,so:false,hd:0,snd:'grass',dr:I.STICK});
def(B.SANDSTONE,'砂岩',{t:tb('sandstone_top','sandstone_top','sandstone_side'),hd:0.8,tl:'pick',tr:0});
def(B.MOSSY,'苔石',{t:all('mossy'),hd:2,tl:'pick',tr:0});
def(B.GOLD_BLOCK,'金块',{t:all('gold_block'),hd:3,tl:'pick',tr:2});
def(B.IRON_BLOCK,'铁块',{t:all('iron_block'),hd:5,tl:'pick',tr:1});
def(B.DIAMOND_BLOCK,'钻石块',{t:all('diamond_block'),hd:5,tl:'pick',tr:2});
def(B.PINE_LEAVES,'松树叶',{t:all('pine_leaves'),op:false,tc:true,hd:0.2,snd:'grass',dr:0});

const OPAQUE = new Uint8Array(256), SOLID = new Uint8Array(256), LBLOCK = new Uint8Array(256), EMIT = new Uint8Array(256), SHAPE = new Uint8Array(256), TCUBE = new Uint8Array(256), TARGET = new Uint8Array(256), REPL = new Uint8Array(256);
const HH = new Float32Array(256).fill(1);
for (const b of BL) if (b) {
  OPAQUE[b.id] = b.op && b.sh === 0 && b.id !== B.LAVA ? 1 : 0;
  SOLID[b.id] = b.so ? 1 : 0;
  EMIT[b.id] = b.em; SHAPE[b.id] = b.sh; TCUBE[b.id] = b.tc ? 1 : 0; HH[b.id] = b.hh;
  TARGET[b.id] = (b.id !== B.WATER && b.id !== B.FLOW) ? 1 : 0;
}
LBLOCK.set(OPAQUE); LBLOCK[B.LEAVES] = 1; LBLOCK[B.PINE_LEAVES] = 1;
for (const id of [B.AIR, B.WATER, B.FLOW, B.LAVA, B.TALLGRASS, B.FLOWER_R, B.FLOWER_Y, B.DEADBUSH]) REPL[id] = 1;
const isLiquid = id => id === B.WATER || id === B.FLOW || id === B.LAVA;
const isWater = id => id === B.WATER || id === B.FLOW;
const isPlant = id => id === B.TALLGRASS || id === B.FLOWER_R || id === B.FLOWER_Y || id === B.DEADBUSH;
const isFalling = id => id === B.SAND || id === B.GRAVEL;

/* ---------------- tools ---------------- */
const TIER_NAMES = ['木','石','铁','钻石'], TOOL_NAMES = ['镐','斧','锹','剑'], TOOL_KEYS = ['pick','axe','shovel','sword'];
const TIER_SPEED = [2, 4, 6, 9], TIER_DUR = [59, 131, 250, 1561], SWORD_DMG = [4, 5, 6, 7];
function toolInfo(id) { if (id < I.TOOL0 || id >= I.TOOL0 + 16) return null; const k = id - I.TOOL0; return {tier: k >> 2, type: TOOL_KEYS[k & 3], dur: TIER_DUR[k >> 2]}; }

const ITEMS = {};
function defItem(id, name, o) { ITEMS[id] = Object.assign({name}, o || {}); }
defItem(I.STICK,'木棍',{fuel:5}); defItem(I.COAL,'煤炭',{fuel:80}); defItem(I.IRON_INGOT,'铁锭'); defItem(I.GOLD_INGOT,'金锭'); defItem(I.DIAMOND,'钻石');
defItem(I.APPLE,'苹果',{food:4}); defItem(I.RAW_PORK,'生猪肉',{food:3}); defItem(I.COOKED_PORK,'熟猪肉',{food:8}); defItem(I.ROTTEN,'腐肉',{food:2});
defItem(I.GUNPOWDER,'火药'); defItem(I.FIBER,'植物纤维');
for (let t = 0; t < 4; t++) for (let k = 0; k < 4; k++) defItem(I.TOOL0 + t * 4 + k, TIER_NAMES[t] + TOOL_NAMES[k]);
function itemName(id) { return id < 256 ? (BL[id] ? BL[id].name : '?') : (ITEMS[id] ? ITEMS[id].name : '?'); }
function fuelOf(id) { if (id === B.LOG || id === B.CRAFTING) return 15; if (id === B.PLANKS) return 8; return ITEMS[id] && ITEMS[id].fuel || 0; }
const SMELT = {[B.IRON_ORE]: I.IRON_INGOT, [B.GOLD_ORE]: I.GOLD_INGOT, [B.SAND]: B.GLASS, [B.COBBLE]: B.STONE, [B.LOG]: I.COAL, [I.RAW_PORK]: I.COOKED_PORK, [B.SANDSTONE]: B.SAND};

/* ---------------- drops & mining ---------------- */
function canHarvest(id, held) {
  const b = BL[id]; if (b.tr < 0) return true;
  const ti = toolInfo(held); return !!(ti && ti.type === 'pick' && ti.tier >= b.tr);
}
function mineTime(id, held) {
  const b = BL[id]; if (b.hd < 0) return Infinity; if (b.hd === 0) return 0;
  const ti = toolInfo(held); const ok = canHarvest(id, held);
  const match = ti && b.tl && ti.type === b.tl;
  return b.hd * (ok ? 1.5 : 5) / (match ? TIER_SPEED[ti.tier] : 1);
}
function dropsOf(id, held, rnd) {
  const b = BL[id]; if (!b) return [];
  if (!canHarvest(id, held)) return [];
  if (id === B.LEAVES) { const r = rnd(); return r < 0.06 ? [[I.APPLE, 1]] : r < 0.30 ? [[I.STICK, 1]] : []; }
  if (id === B.PINE_LEAVES) return rnd() < 0.2 ? [[I.STICK, 1]] : [];
  if (id === B.TALLGRASS) return rnd() < 0.3 ? [[I.FIBER, 1]] : [];
  if (id === B.COAL_ORE) return [[I.COAL, 1]];
  if (b.dr === 0) return [];
  return [[b.dr === undefined ? id : b.dr, 1]];
}

/* ---------------- recipes ---------------- */
const RECIPES = [];
function shaped(rows, key, out, n) {
  const h = rows.length, w = rows[0].length, cells = [];
  for (const r of rows) for (const ch of r) cells.push(ch === ' ' ? 0 : key[ch]);
  RECIPES.push({w, h, cells, out, n: n || 1});
}
function shapeless(list, out, n) { RECIPES.push({list, out, n: n || 1}); }
shapeless([B.LOG], B.PLANKS, 4);
shaped(['P', 'P'], {P: B.PLANKS}, I.STICK, 4);
shaped(['PP', 'PP'], {P: B.PLANKS}, B.CRAFTING, 1);
shaped(['CCC', 'C C', 'CCC'], {C: B.COBBLE}, B.FURNACE, 1);
shaped(['C', 'S'], {C: I.COAL, S: I.STICK}, B.TORCH, 4);
const MATS = [B.PLANKS, B.COBBLE, I.IRON_INGOT, I.DIAMOND];
MATS.forEach((m, t) => {
  const k = {M: m, S: I.STICK};
  shaped(['MMM', ' S ', ' S '], k, I.TOOL0 + t * 4 + 0);
  shaped(['MM', 'MS', ' S'], k, I.TOOL0 + t * 4 + 1);
  shaped(['M', 'S', 'S'], k, I.TOOL0 + t * 4 + 2);
  shaped(['M', 'M', 'S'], k, I.TOOL0 + t * 4 + 3);
});
shaped(['SS', 'SS'], {S: B.STONE}, B.BRICKS, 4);
shaped(['SS', 'SS'], {S: B.SAND}, B.SANDSTONE, 1);
shaped(['GSG', 'SGS', 'GSG'], {G: I.GUNPOWDER, S: B.SAND}, B.TNT, 1);
shaped(['FFF', 'PPP'], {F: I.FIBER, P: B.PLANKS}, B.BED, 1);
shaped(['GGG', 'GGG', 'GGG'], {G: I.GOLD_INGOT}, B.GOLD_BLOCK, 1);
shaped(['GGG', 'GGG', 'GGG'], {G: I.IRON_INGOT}, B.IRON_BLOCK, 1);
shaped(['GGG', 'GGG', 'GGG'], {G: I.DIAMOND}, B.DIAMOND_BLOCK, 1);
shapeless([B.GOLD_BLOCK], I.GOLD_INGOT, 9);
shapeless([B.IRON_BLOCK], I.IRON_INGOT, 9);
shapeless([B.DIAMOND_BLOCK], I.DIAMOND, 9);
shaped(['GG', 'GG'], {G: B.GRAVEL}, B.COBBLE, 1);

/** grid: array of item ids (0 = empty), gw/gh grid size. returns recipe or null */
function matchRecipe(grid, gw, gh) {
  let x0 = 99, y0 = 99, x1 = -1, y1 = -1, count = 0;
  for (let y = 0; y < gh; y++) for (let x = 0; x < gw; x++) if (grid[y * gw + x]) { count++; if (x < x0) x0 = x; if (x > x1) x1 = x; if (y < y0) y0 = y; if (y > y1) y1 = y; }
  if (!count) return null;
  const w = x1 - x0 + 1, h = y1 - y0 + 1;
  for (const r of RECIPES) {
    if (r.list) {
      if (r.list.length !== count) continue;
      const rest = r.list.slice(); let ok = true;
      for (const v of grid) if (v) { const i = rest.indexOf(v); if (i < 0) { ok = false; break; } rest.splice(i, 1); }
      if (ok) return r; continue;
    }
    if (r.w !== w || r.h !== h) continue;
    for (const mirror of [false, true]) {
      let ok = true;
      for (let y = 0; y < h && ok; y++) for (let x = 0; x < w; x++) {
        const gx = mirror ? (w - 1 - x) : x;
        if ((grid[(y0 + y) * gw + x0 + x] || 0) !== r.cells[y * w + gx]) { ok = false; break; }
      }
      if (ok) return r;
    }
  }
  return null;
}
function recipeNeeds(r) {
  const need = {};
  const arr = r.list ? r.list : r.cells;
  for (const v of arr) if (v) need[v] = (need[v] || 0) + 1;
  return need;
}

/* ---- 02_worldgen.js ---- */
'use strict';
/* ================= MineKaggle :: JS fallback world generator =================
 * Same algorithm as native/terrain.c + native/decor.rs. It is only used when the
 * native stages could not run (no gcc / no rustc), e.g. inside the browser simulator. */
const JSGEN = (function () {
  const SEA = 22;
  const hash3 = (x, y, z, s) => {
    let h = (s ^ Math.imul(x, 374761393) ^ Math.imul(y, 668265263) ^ Math.imul(z, 2246822519)) >>> 0;
    h = Math.imul(h ^ (h >>> 13), 1274126177) >>> 0; h = (h ^ (h >>> 16)) >>> 0;
    h = Math.imul(h, 2654435761) >>> 0; h = (h ^ (h >>> 15)) >>> 0; return h;
  };
  const rnd = h => (h & 0xFFFFFF) / 16777216;
  const fade = t => t * t * t * (t * (t * 6 - 15) + 10);
  const lerp = (a, b, t) => a + (b - a) * t;
  const clamp01 = v => v < 0 ? 0 : v > 1 ? 1 : v;
  const smooth = (a, b, v) => { const t = clamp01((v - a) / (b - a)); return t * t * (3 - 2 * t); };
  function noise2(x, z, s) {
    const xi = Math.floor(x), zi = Math.floor(z), u = fade(x - xi), v = fade(z - zi);
    return lerp(lerp(rnd(hash3(xi, 0, zi, s)), rnd(hash3(xi + 1, 0, zi, s)), u), lerp(rnd(hash3(xi, 0, zi + 1, s)), rnd(hash3(xi + 1, 0, zi + 1, s)), u), v);
  }
  function noise3(x, y, z, s) {
    const xi = Math.floor(x), yi = Math.floor(y), zi = Math.floor(z), u = fade(x - xi), v = fade(y - yi), w = fade(z - zi);
    const c = (a, b, d) => rnd(hash3(xi + a, yi + b, zi + d, s));
    return lerp(lerp(lerp(c(0,0,0), c(1,0,0), u), lerp(c(0,1,0), c(1,1,0), u), v), lerp(lerp(c(0,0,1), c(1,0,1), u), lerp(c(0,1,1), c(1,1,1), u), v), w);
  }
  function fbm2(x, z, oct, s) { let sum = 0, amp = 1, norm = 0, f = 1; for (let i = 0; i < oct; i++) { sum += amp * noise2(x * f, z * f, s + i * 101); norm += amp; amp *= 0.5; f *= 2; } return sum / norm; }
  function fbm3(x, y, z, oct, s) { let sum = 0, amp = 1, norm = 0, f = 1; for (let i = 0; i < oct; i++) { sum += amp * noise3(x * f, y * f, z * f, s + i * 131); norm += amp; amp *= 0.5; f *= 2; } return sum / norm; }
  const yieldUI = () => new Promise(r => setTimeout(r, 0));

  async function terrain(seed, nx, ny, nz, progress) {
    seed = seed >>> 0;
    const blocks = new Uint8Array(nx * nz * ny), biomes = new Uint8Array(nx * nz), heights = new Uint8Array(nx * nz);
    for (let x = 0; x < nx; x++) {
      for (let z = 0; z < nz; z++) {
        const fx = x, fz = z;
        const cont = fbm2(fx * 0.011, fz * 0.011, 4, seed + 11), mount = fbm2(fx * 0.022 + 100, fz * 0.022 + 100, 4, seed + 23);
        const hills = fbm2(fx * 0.045, fz * 0.045, 3, seed + 37), temp = fbm2(fx * 0.017 + 500, fz * 0.017 + 500, 3, seed + 51), humid = fbm2(fx * 0.019 + 900, fz * 0.019 + 900, 3, seed + 67);
        const t = (cont - 0.5) * 3.2;
        let h = SEA + 8 + t * 15 + (hills - 0.5) * 10;
        h += smooth(0.52, 0.72, mount) * smooth(0.42, 0.58, cont) * 30 * (0.55 + hills * 0.9);
        const dEdge = Math.min(x, z, nx - 1 - x, nz - 1 - z), ef = smooth(0, 12, dEdge);
        h = (SEA - 7) + (h - (SEA - 7)) * ef;
        if (h > ny - 4) h = ny - 4; if (h < 4) h = 4;
        const ih = Math.floor(h), tempH = temp - (h > 40 ? (h - 40) * 0.012 : 0);
        let bio;
        if (ih < SEA - 1) bio = 0; else if (ih <= SEA + 1) bio = 1; else if (ih >= SEA + 17) bio = 6;
        else if (tempH < 0.42) bio = humid > 0.5 ? 7 : 5; else if (tempH > 0.57 && humid < 0.50) bio = 4; else if (humid > 0.5) bio = 3; else bio = 2;
        biomes[x * nz + z] = bio; heights[x * nz + z] = ih;
        let top = B.DIRT, fill = B.DIRT, fd = 3;
        switch (bio) {
          case 0: { const gn = noise2(fx * 0.08, fz * 0.08, seed + 77); top = gn > 0.62 ? B.GRAVEL : B.SAND; fill = top; fd = 3; break; }
          case 1: top = B.SAND; fill = B.SAND; fd = 3; break;
          case 4: top = B.SAND; fill = B.SANDSTONE; fd = 4; break;
          case 5: top = B.SNOW; fill = B.DIRT; fd = 3; break;
          case 7: top = B.GRASS; fill = B.DIRT; fd = 3; break;
          case 6:
            if (ih >= 46 || tempH < 0.36) { top = B.SNOW; fill = B.STONE; fd = 0; }
            else if (noise2(fx * 0.12, fz * 0.12, seed + 79) > 0.6) { top = B.GRAVEL; fill = B.STONE; fd = 0; }
            else if (ih < 38) { top = B.GRASS; fill = B.DIRT; fd = 2; } else { top = B.STONE; fill = B.STONE; fd = 0; }
            break;
          default: top = B.GRASS; fill = B.DIRT; fd = 3 + Math.floor(hills * 2);
        }
        const base = (x * nz + z) * ny;
        for (let y = 0; y < ny; y++) {
          let b = 0;
          if (y === 0) b = B.BEDROCK;
          else if (y <= 2 && rnd(hash3(x, y, z, seed + 5)) < (y === 1 ? 0.7 : 0.3)) b = B.BEDROCK;
          else if (y < ih) {
            const depth = ih - y; b = B.STONE; if (depth <= fd) b = fill;
            if (b === B.STONE) {
              if (y <= 11 && noise3(fx * 0.23, y * 0.23, fz * 0.23, seed + 201) > 0.968) b = B.DIAMOND_ORE;
              else if (y <= 18 && noise3(fx * 0.20, y * 0.20, fz * 0.20, seed + 211) > 0.952) b = B.GOLD_ORE;
              else if (y <= 36 && noise3(fx * 0.19, y * 0.19, fz * 0.19, seed + 221) > 0.93) b = B.IRON_ORE;
              else if (y <= 54 && noise3(fx * 0.17, y * 0.17, fz * 0.17, seed + 231) > 0.905) b = B.COAL_ORE;
              else if (noise3(fx * 0.11, y * 0.11, fz * 0.11, seed + 241) > 0.935) b = B.GRAVEL;
              else if (noise3(fx * 0.10, y * 0.10, fz * 0.10, seed + 251) > 0.94) b = B.DIRT;
            }
            if (y >= 3 && y < ih - 2 && depth > fd) {
              let carve = fbm3(fx * 0.040, y * 0.062, fz * 0.040, 2, seed + 301) > 0.69;
              if (!carve) { const p = noise3(fx * 0.028, y * 0.045, fz * 0.028, seed + 311) - 0.5, q = noise3(fx * 0.028, y * 0.045 + 50, fz * 0.028, seed + 317) - 0.5; carve = p * p + q * q < 0.0007; }
              if (carve) b = y <= 4 ? B.LAVA : 0;
            }
          } else if (y === ih) b = top;
          else if (y <= SEA) { b = B.WATER; if (y === SEA && bio === 0 && tempH < 0.30) b = B.ICE; }
          blocks[base + y] = b;
        }
        if (ih < SEA && blocks[base + ih] === B.GRASS) blocks[base + ih] = B.DIRT;
      }
      if (x % 6 === 0) { if (progress) progress(x / nx); await yieldUI(); }
    }
    return {blocks, biomes, heights};
  }

  async function decor(blocks, biomes, nx, ny, nz, seed, progress) {
    let rs = (seed * 2654435761 + 12345) >>> 0;
    const R = () => { rs = (rs + 0x6D2B79F5) >>> 0; let t = rs; t = Math.imul(t ^ (t >>> 15), t | 1); t ^= t + Math.imul(t ^ (t >>> 7), t | 61); return ((t ^ (t >>> 14)) >>> 0) / 4294967296; };
    const range = (a, b) => a + Math.floor(R() * (b - a + 1));
    const reserved = new Uint8Array(nx * nz);
    const inb = (x, y, z) => x >= 0 && y >= 0 && z >= 0 && x < nx && y < ny && z < nz;
    const get = (x, y, z) => inb(x, y, z) ? blocks[(x * nz + z) * ny + y] : 255;
    const set = (x, y, z, v) => { if (inb(x, y, z)) blocks[(x * nz + z) * ny + y] = v; };
    const isGround = b => !(b === 0 || b === 29 || b === 30 || b === 31 || b === 32 || b === 12 || b === 38 || b === 11 || b === 19 || b === 24 || b === 255);
    const ground = (x, z) => { for (let y = ny - 1; y >= 0; y--) if (isGround(get(x, y, z))) return y; return -1; };
    const isRes = (x, z) => x < 0 || z < 0 || x >= nx || z >= nz || reserved[x * nz + z] === 1;
    const reserve = (x0, z0, x1, z1) => { for (let x = x0; x <= x1; x++) for (let z = z0; z <= z1; z++) if (x >= 0 && z >= 0 && x < nx && z < nz) reserved[x * nz + z] = 1; };
    const bio = (x, z) => biomes[x * nz + z];
    const carvable = b => b === 1 || b === 2 || b === 3 || b === 9 || b === 10 || b === 13 || b === 14 || b === 15 || b === 16 || b === 17 || b === 33;
    const wet = b => b === 7 || b === 8 || b === 18;
    function sphere(cx, cy, cz, r) {
      const ir = Math.ceil(r), bx = Math.floor(cx), by = Math.floor(cy), bz = Math.floor(cz);
      for (let dx = -ir; dx <= ir; dx++) for (let dy = -ir; dy <= ir; dy++) for (let dz = -ir; dz <= ir; dz++) {
        if (dx * dx + dy * dy * 1.5 + dz * dz > r * r) continue;
        const x = bx + dx, y = by + dy, z = bz + dz;
        if (y < 3 || x < 2 || z < 2 || x >= nx - 2 || z >= nz - 2 || y >= ny - 2) continue;
        if (!carvable(get(x, y, z))) continue;
        if (wet(get(x, y + 1, z)) || wet(get(x + 1, y, z)) || wet(get(x - 1, y, z)) || wet(get(x, y, z + 1)) || wet(get(x, y, z - 1))) continue;
        set(x, y, z, y <= 4 ? B.LAVA : 0);
      }
    }
    const worms = Math.floor(nx * nz / 520);
    for (let i = 0; i < worms; i++) {
      let x = range(14, nx - 15), z = range(14, nz - 15); const g = ground(x, z);
      const fromSurface = R() < 0.4 && g > SEA + 2;
      let y = fromSurface ? g - 1 : range(9, 36), yaw = R() * Math.PI * 2, pitch = fromSurface ? -0.4 : 0;
      const r0 = 1.3 + R() * 1.5, steps = range(90, 220);
      for (let s = 0; s < steps; s++) {
        x += Math.cos(pitch) * Math.cos(yaw); y += Math.sin(pitch); z += Math.cos(pitch) * Math.sin(yaw);
        yaw += (R() - 0.5) * 0.55; pitch = pitch * 0.9 + (R() - 0.5) * 0.3;
        if (y < 8) pitch += 0.12; if (y > ny - 14) pitch -= 0.12; pitch = Math.max(-0.7, Math.min(0.7, pitch));
        sphere(x, y, z, r0 * (0.8 + 0.45 * Math.sin(s * 0.09)));
        if (x < 4 || z < 4 || x > nx - 4 || z > nz - 4) break;
      }
    }
    if (progress) { progress(0.3); await yieldUI(); }
    const clearBox = (x0, y0, z0, x1, y1, z1) => { for (let x = x0; x <= x1; x++) for (let z = z0; z <= z1; z++) for (let y = y0; y <= y1; y++) { const b = get(x, y, z); if (b !== 0 && b !== 255) set(x, y, z, 0); } };
    function site(x0, z0, sx, sz, maxd) {
      let lo = 999, hi = -999;
      for (let x = x0 - 1; x <= x0 + sx; x++) for (let z = z0 - 1; z <= z0 + sz; z++) {
        if (isRes(x, z)) return null;
        const g = ground(x, z), b = get(x, g, z);
        if (g <= SEA || b === 7 || b === 8 || b === 18 || b === 25) return null;
        const bi = bio(x, z); if (bi === 0 || bi === 1) return null;
        lo = Math.min(lo, g); hi = Math.max(hi, g);
      }
      return hi - lo > maxd ? null : hi;
    }
    const foundation = (x, z, gy, mat) => { for (let y = Math.max(1, ground(x, z)); y <= gy; y++) set(x, y, z, mat); };
    let cabins = 0, towers = 0, tries = 0;
    while (cabins < 7 && tries++ < 400) {
      const x0 = range(10, nx - 20), z0 = range(10, nz - 20), gy = site(x0, z0, 7, 6, 1);
      if (gy === null) continue; cabins++;
      const sx = 7, sz = 6, wall = bio(x0 + 3, z0 + 3) === 4 ? B.SANDSTONE : B.PLANKS;
      clearBox(x0 - 1, gy + 1, z0 - 1, x0 + sx, gy + 8, z0 + sz);
      for (let x = x0; x < x0 + sx; x++) for (let z = z0; z < z0 + sz; z++) {
        foundation(x, z, gy, B.COBBLE); set(x, gy, z, B.PLANKS);
        const edge = x === x0 || x === x0 + sx - 1 || z === z0 || z === z0 + sz - 1, corner = (x === x0 || x === x0 + sx - 1) && (z === z0 || z === z0 + sz - 1);
        if (edge) for (let y = 1; y <= 3; y++) set(x, gy + y, z, corner ? B.LOG : wall);
        set(x, gy + 4, z, edge ? B.COBBLE : B.PLANKS);
      }
      for (const dx of [2, 4]) { set(x0 + dx, gy + 2, z0, B.GLASS); set(x0 + dx, gy + 2, z0 + sz - 1, B.GLASS); }
      for (const dz of [2, 3]) { set(x0, gy + 2, z0 + dz, B.GLASS); set(x0 + sx - 1, gy + 2, z0 + dz, B.GLASS); }
      const dxc = x0 + 3; set(dxc, gy + 1, z0 + sz - 1, 0); set(dxc, gy + 2, z0 + sz - 1, 0);
      set(x0 + 1, gy + 1, z0 + 1, B.CRAFTING); set(x0 + 2, gy + 1, z0 + 1, B.FURNACE); set(x0 + sx - 2, gy + 1, z0 + 1, B.BED);
      set(x0 + 4, gy + 1, z0 + 1, B.TORCH); set(x0 + 1, gy + 1, z0 + sz - 2, B.TORCH); set(x0 + sx - 2, gy + 1, z0 + sz - 2, B.TORCH);
      reserve(x0 - 2, z0 - 2, x0 + sx + 1, z0 + sz + 1);
    }
    tries = 0;
    while (towers < 5 && tries++ < 400) {
      const x0 = range(10, nx - 18), z0 = range(10, nz - 18), gy = site(x0, z0, 5, 5, 2);
      if (gy === null) continue; towers++;
      const s = 5, hg = range(9, 14);
      clearBox(x0 - 1, gy + 1, z0 - 1, x0 + s, gy + hg + 2, z0 + s);
      for (let x = x0; x < x0 + s; x++) for (let z = z0; z < z0 + s; z++) {
        foundation(x, z, gy, B.COBBLE); set(x, gy, z, B.BRICKS);
        if (x === x0 || x === x0 + s - 1 || z === z0 || z === z0 + s - 1) {
          const ch = hg - (R() < 0.5 ? range(0, 4) : 0);
          for (let y = 1; y <= ch; y++) { const r = R(); if (y > 2 && R() < 0.05) continue; set(x, gy + y, z, r < 0.55 ? B.BRICKS : r < 0.85 ? B.MOSSY : B.COBBLE); }
        }
      }
      set(x0 + 2, gy + 1, z0 + s - 1, 0); set(x0 + 2, gy + 2, z0 + s - 1, 0);
      for (const y of [4, 8]) { set(x0 + 2, gy + y, z0, 0); set(x0, gy + y, z0 + 2, 0); }
      for (let x = x0 + 1; x < x0 + s - 1; x++) for (let z = z0 + 1; z < z0 + s - 1; z++) if (!(x === x0 + 1 && z === z0 + 1)) set(x, gy + 5, z, B.PLANKS);
      set(x0 + 3, gy + 1, z0 + 1, B.TORCH); set(x0 + 3, gy + 6, z0 + 3, B.TORCH);
      set(x0 + 2, gy + 1, z0 + 2, B.GOLD_BLOCK); set(x0 + 2, gy, z0 + 2, B.TNT);
      reserve(x0 - 2, z0 - 2, x0 + s + 1, z0 + s + 1);
    }
    if (progress) { progress(0.6); await yieldUI(); }
    const leaf = (x, y, z, l) => { const b = get(x, y, z); if (b === 0 || b === 29 || b === 30 || b === 31) set(x, y, z, l); };
    const treeMap = new Uint8Array(nx * nz);
    function oak(x, g, z) {
      const top = g + range(4, 6);
      for (let dy = -2; dy <= 1; dy++) { const r = dy <= -1 ? 2 : 1;
        for (let dx = -r; dx <= r; dx++) for (let dz = -r; dz <= r; dz++) {
          if (r === 2 && Math.abs(dx) === 2 && Math.abs(dz) === 2 && R() < 0.55) continue;
          if (r === 1 && dy === 1 && Math.abs(dx) === 1 && Math.abs(dz) === 1) continue;
          leaf(x + dx, top + dy, z + dz, B.LEAVES);
        } }
      for (let y = g + 1; y <= top; y++) set(x, y, z, B.LOG);
      if (get(x, g, z) === B.GRASS) set(x, g, z, B.DIRT);
    }
    function pine(x, g, z) {
      const top = g + range(6, 9);
      for (let y = g + 2; y <= top + 1; y++) {
        const k = top + 1 - y, r = Math.min(3, (k + 1) >> 1);
        for (let dx = -r; dx <= r; dx++) for (let dz = -r; dz <= r; dz++) {
          if (r === 0) { if (dx === 0 && dz === 0) leaf(x, y, z, B.PINE_LEAVES); } else if (dx * dx + dz * dz <= r * r + 1) leaf(x + dx, y, z + dz, B.PINE_LEAVES);
        }
      }
      for (let y = g + 1; y <= top; y++) set(x, y, z, B.LOG);
    }
    const near = (x, z) => { for (let dx = -2; dx <= 2; dx++) for (let dz = -2; dz <= 2; dz++) if (treeMap[(x + dx) * nz + z + dz]) return true; return false; };
    for (let x = 3; x < nx - 3; x++) {
      for (let z = 3; z < nz - 3; z++) {
        if (isRes(x, z)) continue;
        const g = ground(x, z); if (g <= SEA || g >= ny - 14) continue;
        const top = get(x, g, z); if (get(x, g + 1, z) !== 0) continue;
        const r = R(), bi = bio(x, z);
        const mark = () => { treeMap[x * nz + z] = 1; };
        if (bi === 2) { if (top === B.GRASS && r < 0.004 && !near(x, z)) { oak(x, g, z); mark(); } else if (top === B.GRASS && r < 0.16) set(x, g + 1, z, B.TALLGRASS); else if (top === B.GRASS && r < 0.19) set(x, g + 1, z, R() < 0.5 ? B.FLOWER_R : B.FLOWER_Y); }
        else if (bi === 3) { if (top === B.GRASS && r < 0.05 && !near(x, z)) { oak(x, g, z); mark(); } else if (top === B.GRASS && r < 0.14) set(x, g + 1, z, B.TALLGRASS); else if (top === B.GRASS && r < 0.15) set(x, g + 1, z, R() < 0.5 ? B.FLOWER_R : B.FLOWER_Y); }
        else if (bi === 7) { if ((top === B.GRASS || top === B.SNOW) && r < 0.045 && !near(x, z)) { pine(x, g, z); mark(); } else if (top === B.GRASS && r < 0.08) set(x, g + 1, z, B.TALLGRASS); }
        else if (bi === 5) { if (top === B.SNOW && r < 0.004 && !near(x, z)) { pine(x, g, z); mark(); } }
        else if (bi === 4) {
          if (top === B.SAND && r < 0.006) { let ok = true; for (const [a, b] of [[1,0],[-1,0],[0,1],[0,-1]]) if (get(x + a, g + 1, z + b) !== 0) ok = false; if (ok) { const h = range(1, 3); for (let y = 1; y <= h; y++) set(x, g + y, z, B.CACTUS); } }
          else if (top === B.SAND && r < 0.02) set(x, g + 1, z, B.DEADBUSH);
        } else if (bi === 6) {
          if (top === B.GRASS && r < 0.006 && !near(x, z)) { oak(x, g, z); mark(); } else if (top === B.GRASS && r < 0.05) set(x, g + 1, z, B.TALLGRASS);
          else if ((top === B.SNOW || top === B.STONE) && g < 50 && r < 0.003 && !near(x, z)) { pine(x, g, z); mark(); }
        }
      }
      if (x % 16 === 0) { if (progress) progress(0.6 + 0.4 * x / nx); await yieldUI(); }
    }
    return blocks;
  }
  return {terrain, decor};
})();

/* ---- 03_textures.js ---- */
'use strict';
/* ================= MineKaggle :: procedural textures + icons ================= */
const hsh = (x, y, s) => { let h = Math.imul((x | 0) * 73856093 ^ (y | 0) * 19349663 ^ (s | 0) * 83492791, 0x9E3779B1); h ^= h >>> 15; h = Math.imul(h, 0x85EBCA6B); h ^= h >>> 13; return (h >>> 0) / 4294967296; };
const vnoise = (x, y, s) => { const xi = Math.floor(x), yi = Math.floor(y), u = x - xi, v = y - yi, a = hsh(xi, yi, s), b = hsh(xi + 1, yi, s), c = hsh(xi, yi + 1, s), d = hsh(xi + 1, yi + 1, s); const su = u * u * (3 - 2 * u), sv = v * v * (3 - 2 * v); return a + (b - a) * su + (c - a) * sv + (a - b - c + d) * su * sv; };
const clamp255 = v => v < 0 ? 0 : v > 255 ? 255 : v | 0;
const col = (r, g, b, j, x, y, s) => { const k = (hsh(x, y, s || 1) - 0.5) * 2 * j; return [clamp255(r + k), clamp255(g + k), clamp255(b + k), 255]; };
const mix = (a, b, t) => [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t, 255];
const NONE = [0, 0, 0, 0];

const stoneBase = (x, y, s, v) => { const m = vnoise(x * 0.5, y * 0.5, s + 9); const base = v || 125; return col(base + (m - 0.5) * 30, base + (m - 0.5) * 30, base + (m - 0.5) * 30, 10, x, y, s); };
function oreTile(c1, s) {
  const spots = new Set();
  for (let i = 0; i < 7; i++) { const cx = 1 + Math.floor(hsh(i, 1, s) * 13), cy = 1 + Math.floor(hsh(i, 2, s) * 13); [[0,0],[1,0],[0,1],[1,1]].forEach(([a, b]) => { if (hsh(i, a * 3 + b + 4, s) < 0.75) spots.add((cx + a) + ',' + (cy + b)); }); }
  return (x, y) => spots.has(x + ',' + y) ? col(c1[0], c1[1], c1[2], 22, x, y, s + 3) : stoneBase(x, y, 5);
}
const cobbleFn = (x, y, tint) => {
  const row = y >> 2, off = (row % 2) * 2, cx = ((x + off) >> 2), id = hsh(cx, row, 7);
  const edge = ((x + off) % 4 === 0) || (y % 4 === 0);
  const b = 95 + id * 55; const c = edge ? [70, 70, 70, 255] : col(b, b, b, 9, x, y, 3);
  if (tint) return mix(c, tint, 0.45 * (vnoise(x * 0.4, y * 0.4, 21) > 0.5 ? 1 : 0.2));
  return c;
};
const PAINT = {
  stone: (x, y) => stoneBase(x, y, 1),
  dirt: (x, y) => { const c = col(134, 96, 67, 16, x, y, 2); return hsh(x, y, 40) < 0.08 ? col(95, 70, 50, 8, x, y, 3) : c; },
  grass_top: (x, y) => { const m = vnoise(x * 0.4, y * 0.4, 5); return col(88 + m * 20, 150 + m * 20, 50 + m * 10, 12, x, y, 4); },
  grass_side: (x, y) => { const d = 3 + Math.floor(hsh(x, 0, 6) * 3); return y < d ? PAINT.grass_top(x, y) : PAINT.dirt(x, y); },
  cobble: (x, y) => cobbleFn(x, y),
  mossy: (x, y) => cobbleFn(x, y, [60, 130, 50]),
  planks: (x, y) => { const row = y >> 2, shade = 0.9 + hsh(row, 1, 8) * 0.2; const c = col(165 * shade, 130 * shade, 76 * shade, 7, x, y, 9); return (y % 4 === 3) ? [110, 85, 48, 255] : c; },
  bedrock: (x, y) => { const m = vnoise(x * 0.6, y * 0.6, 12); const b = 30 + m * 70; return col(b, b, b, 18, x, y, 13); },
  water: (x, y) => { const w = Math.sin((x + y * 0.5) * 0.9) * 0.5 + vnoise(x * 0.5, y * 0.5, 14); return col(40 + w * 14, 98 + w * 18, 205 + w * 14, 5, x, y, 15); },
  sand: (x, y) => col(219, 207, 142, 9, x, y, 16),
  gravel: (x, y) => { const b = 95 + vnoise(x * 0.8, y * 0.8, 17) * 70; return col(b, b - 4, b - 8, 12, x, y, 18); },
  log_side: (x, y) => { const b = 0.82 + 0.35 * hsh(x >> 0, 3, 19) * (x % 2 ? 1 : 0.6); return col(104 * b, 80 * b, 48 * b, 8, x, y, 20); },
  log_top: (x, y) => { const d = Math.max(Math.abs(x - 7.5), Math.abs(y - 7.5)); if (d > 6.6) return col(95, 74, 44, 8, x, y, 21); const r = Math.floor(Math.hypot(x - 7.5, y - 7.5)); return r % 3 === 0 ? col(140, 110, 66, 8, x, y, 22) : col(176, 142, 86, 8, x, y, 23); },
  leaves: (x, y) => hsh(x, y, 24) < 0.1 ? NONE : col(58 + vnoise(x, y, 25) * 25, 138 + vnoise(x, y, 25) * 25, 38, 18, x, y, 26),
  pine_leaves: (x, y) => hsh(x, y, 27) < 0.08 ? NONE : col(30, 84 + vnoise(x, y, 28) * 20, 48, 14, x, y, 29),
  coal_ore: oreTile([28, 28, 30], 31), iron_ore: oreTile([218, 176, 148], 32), gold_ore: oreTile([250, 236, 70], 33), diamond_ore: oreTile([92, 224, 215], 34),
  snow: (x, y) => col(244, 248, 252, 6, x, y, 35),
  ice: (x, y) => { const d = (x + y) % 11 === 0 ? 14 : 0; return col(150 + d, 196 + d, 240, 8, x, y, 36); },
  cactus_side: (x, y) => { const stripe = (x % 4 === 1) ? 16 : 0; if (hsh(x, y, 37) < 0.07) return [230, 240, 200, 255]; return col(24 + stripe, 110 + stripe, 34, 8, x, y, 38); },
  cactus_top: (x, y) => { const e = x === 0 || y === 0 || x === 15 || y === 15; return e ? col(20, 90, 28, 5, x, y, 39) : col(42, 140, 52, 8, x, y, 40); },
  glass: (x, y) => { const e = x === 0 || y === 0 || x === 15 || y === 15; if (e) return [210, 235, 245, 255]; if ((x === 3 && y >= 3 && y <= 5) || (x === 4 && y === 3) || (y === 3 && x >= 3 && x <= 5)) return [255, 255, 255, 230]; return NONE; },
  bricks: (x, y) => { const row = y >> 2, off = (row % 2) * 4; const mortar = (y % 4 === 3) || (((x + off) % 8) === 7); return mortar ? [150, 150, 150, 255] : col(122 + hsh(row, (x + off) >> 3, 41) * 12, 118, 114, 7, x, y, 42); },
  crafting_top: (x, y) => { const g = (x % 5 === 0 || y % 5 === 0); const c = PAINT.planks(x, y); return g ? [110, 80, 40, 255] : c; },
  crafting_side: (x, y) => { if (y < 3) return [96, 66, 34, 255]; if ((x === 3 || x === 4) && y >= 5 && y <= 11) return [180, 180, 190, 255]; if (x >= 8 && x <= 12 && y >= 5 && y <= 6) return [190, 70, 70, 255]; return PAINT.planks(x, y); },
  crafting_front: (x, y) => { if (y < 3) return [96, 66, 34, 255]; if ((x === 4 || x === 11) && y >= 4 && y <= 12) return [60, 40, 20, 255]; if (y === 8 && x >= 4 && x <= 11) return [200, 200, 205, 255]; return PAINT.planks(x, y); },
  furnace_side: (x, y) => cobbleFn(x, y),
  furnace_top: (x, y) => stoneBase(x, y, 50, 115),
  furnace_front: (x, y) => { if (x >= 4 && x <= 11 && y >= 7 && y <= 12) return [18, 18, 18, 255]; if (x >= 5 && x <= 10 && y >= 2 && y <= 4) return [40, 40, 40, 255]; return cobbleFn(x, y); },
  furnace_front_on: (x, y) => { if (x >= 4 && x <= 11 && y >= 7 && y <= 12) { const f = vnoise(x * 0.8, y * 0.8, 51); return f > 0.5 ? [255, 190 + f * 40, 40, 255] : [230, 90, 20, 255]; } if (x >= 5 && x <= 10 && y >= 2 && y <= 4) return [40, 40, 40, 255]; return cobbleFn(x, y); },
  torch: (x, y) => { if (x >= 7 && x <= 8 && y >= 6 && y <= 15) { if (y <= 7) return y === 6 ? [255, 230, 90, 255] : [255, 160, 30, 255]; return col(130, 96, 50, 8, x, y, 52); } return NONE; },
  lava: (x, y) => { const m = vnoise(x * 0.35, y * 0.35, 53) + vnoise(x * 0.8, y * 0.8, 54) * 0.5; return m > 1.0 ? [255, 220, 80, 255] : m > 0.7 ? [245, 130, 20, 255] : [210, 70, 10, 255]; },
  obsidian: (x, y) => { const m = vnoise(x * 0.5, y * 0.5, 55); return col(18 + m * 26, 10 + m * 12, 34 + m * 30, 6, x, y, 56); },
  tnt_side: (x, y) => { if (y >= 5 && y <= 10) { const letter = (y >= 6 && y <= 9) && (((x >= 3 && x <= 5) && (y === 6 || x === 4)) || ((x === 7 || x === 9) && true) || ((x === 11 || x === 13) && true) || ((x === 8) && y === 6) || ((x === 12) && y === 6)); return letter ? [40, 40, 40, 255] : [226, 220, 205, 255]; } return col(205, 52, 40, 10, x, y, 57); },
  tnt_top: (x, y) => (x >= 6 && x <= 9 && y >= 6 && y <= 9) ? [60, 60, 60, 255] : col(205, 52, 40, 10, x, y, 58),
  tnt_bottom: (x, y) => col(180, 46, 36, 10, x, y, 59),
  bed_top: (x, y) => y < 5 ? col(235, 235, 235, 5, x, y, 60) : col(176, 38, 38, 10, x, y, 61),
  bed_side: (x, y) => y < 9 ? col(176, 38, 38, 8, x, y, 62) : PAINT.planks(x, y),
  tallgrass: (x, y) => { const blades = [[2,9],[4,12],[6,8],[7,13],[9,10],[11,14],[13,9]]; for (const [bx, h] of blades) if (x === bx && y >= 16 - h) return col(78 + (y * 3), 150, 46, 14, x, y, 63); if (x >= 2 && x <= 14 && y > 12 && hsh(x, y, 64) < 0.5) return col(70, 140, 40, 10, x, y, 65); return NONE; },
  flower_r: (x, y) => flowerPx(x, y, [214, 30, 36]), flower_y: (x, y) => flowerPx(x, y, [250, 214, 40]),
  deadbush: (x, y) => { const twigs = [[7,15],[7,14],[7,13],[6,12],[5,11],[4,10],[8,12],[9,11],[10,10],[11,9],[7,11],[7,10],[7,9],[6,8],[8,8]]; for (const [a, b] of twigs) if (x === a && y === b) return col(120, 86, 44, 12, x, y, 66); return NONE; },
  sandstone_top: (x, y) => col(222, 208, 150, 7, x, y, 67),
  sandstone_side: (x, y) => (y === 3 || y === 12) ? col(190, 172, 112, 6, x, y, 68) : col(222, 208, 150, 7, x, y, 69),
  gold_block: (x, y) => blockFn(x, y, [252, 220, 70], [255, 245, 150], [210, 160, 30]), iron_block: (x, y) => blockFn(x, y, [215, 215, 218], [245, 245, 248], [160, 160, 168]), diamond_block: (x, y) => blockFn(x, y, [90, 215, 205], [190, 255, 250], [40, 150, 150])
};
function flowerPx(x, y, c) {
  if ((x === 7 || x === 8) && y >= 8) return [50, 130, 40, 255];
  if (x >= 5 && x <= 10 && y >= 3 && y <= 8) { if ((x === 7 || x === 8) && (y === 5 || y === 6)) return [250, 220, 60, 255]; if ((x === 5 || x === 10) && (y === 3 || y === 8)) return NONE; return col(c[0], c[1], c[2], 14, x, y, 70); }
  if ((x === 4 || x === 11) && y >= 5 && y <= 6) return col(c[0], c[1], c[2], 10, x, y, 71);
  return NONE;
}
function blockFn(x, y, base, hi, lo) {
  const e = Math.min(x, y, 15 - x, 15 - y);
  if (e === 0) return col(lo[0], lo[1], lo[2], 4, x, y, 72);
  if (e === 1) return col(hi[0], hi[1], hi[2], 4, x, y, 73);
  if (x + y < 12 && (x + y) % 5 === 0 && e > 2) return col(hi[0], hi[1], hi[2], 6, x, y, 74);
  return col(base[0], base[1], base[2], 8, x, y, 75);
}
for (let k = 0; k < 10; k++) PAINT['crack' + k] = (x, y) => { const m = vnoise(x * 0.9, y * 0.9, 80); const line = Math.abs(m - 0.5) < 0.04 + k * 0.022; const near = hsh(x, y, 81) < k * 0.06; return (line || near) && k > 0 ? [0, 0, 0, 255] : NONE; };

let ATLAS = null;
function buildAtlas() {
  const c = document.createElement('canvas'); c.width = c.height = 256; const g = c.getContext('2d'); const img = g.createImageData(256, 256);
  TILE_NAMES.forEach((name, i) => {
    const tx = (i % 16) * 16, ty = (i >> 4) * 16, f = PAINT[name];
    for (let y = 0; y < 16; y++) for (let x = 0; x < 16; x++) {
      const p = f ? f(x, y) : [255, 0, 255, 255]; const o = ((ty + y) * 256 + tx + x) * 4;
      img.data[o] = p[0]; img.data[o + 1] = p[1]; img.data[o + 2] = p[2]; img.data[o + 3] = p[3];
    }
  });
  g.putImageData(img, 0, 0); ATLAS = c; return c;
}
function tileAvgColor(tile) {
  const g = ATLAS.getContext('2d'), d = g.getImageData((tile % 16) * 16, (tile >> 4) * 16, 16, 16).data; let r = 0, gg = 0, b = 0, n = 0;
  for (let i = 0; i < d.length; i += 4) if (d[i + 3] > 128) { r += d[i]; gg += d[i + 1]; b += d[i + 2]; n++; }
  return n ? [r / n / 255, gg / n / 255, b / n / 255] : [0.5, 0.5, 0.5];
}

/* ---------------- item icons ---------------- */
const TIER_COL = [[166, 130, 70], [140, 140, 142], [226, 226, 230], [80, 232, 222]];
function pxCanvas() { const c = document.createElement('canvas'); c.width = c.height = 16; const g = c.getContext('2d'); return {c, g, px: (x, y, col) => { g.fillStyle = `rgb(${col[0]},${col[1]},${col[2]})`; g.fillRect(x, y, 1, 1); }}; }
function bline(px, x0, y0, x1, y1, col) { const dx = Math.abs(x1 - x0), dy = -Math.abs(y1 - y0), sx = x0 < x1 ? 1 : -1, sy = y0 < y1 ? 1 : -1; let err = dx + dy; for (;;) { px(x0, y0, col); if (x0 === x1 && y0 === y1) break; const e2 = 2 * err; if (e2 >= dy) { err += dy; x0 += sx; } if (e2 <= dx) { err += dx; y0 += sy; } } }
function disc(px, cx, cy, r, col, j) { for (let y = -r; y <= r; y++) for (let x = -r; x <= r; x++) if (x * x + y * y <= r * r + 0.5) { const k = 1 + (hsh(cx + x, cy + y, 90) - 0.5) * (j || 0.2); px(cx + x, cy + y, [clamp255(col[0] * k), clamp255(col[1] * k), clamp255(col[2] * k)]); } }
function itemCanvas(id) {
  const {c, g, px} = pxCanvas(); const BR = [120, 86, 46];
  const ti = toolInfo(id);
  if (ti) {
    const tc = TIER_COL[ti.tier], hi = tc.map(v => clamp255(v * 1.2 + 15)), lo = tc.map(v => v * 0.72);
    if (ti.type === 'sword') { bline(px, 2, 14, 5, 11, BR); bline(px, 6, 10, 13, 3, tc); bline(px, 7, 10, 13, 4, lo); bline(px, 6, 9, 12, 3, hi); [[3,9],[4,10],[5,11],[6,12],[7,13]].forEach(p => px(p[0], p[1], lo)); }
    else {
      bline(px, 2, 14, 10, 6, BR); bline(px, 3, 14, 10, 7, [96, 68, 36]);
      const pts = ti.type === 'pick' ? [[3,5],[4,4],[5,3],[6,2],[7,2],[8,2],[9,2],[10,3],[11,4],[12,5],[13,6],[13,7],[4,5],[5,4],[6,3],[7,3],[8,3],[9,3],[10,4],[11,5],[12,6]]
        : ti.type === 'axe' ? [[9,2],[10,2],[11,2],[8,3],[9,3],[10,3],[11,3],[12,3],[8,4],[9,4],[10,4],[11,4],[12,4],[9,5],[10,5],[11,5],[10,6],[9,6]]
        : [[11,2],[12,2],[13,3],[10,3],[11,3],[12,3],[10,4],[11,4],[12,4],[13,4],[11,5],[12,5],[13,5],[11,6],[12,6]];
      pts.forEach(([x, y], i) => px(x, y, i % 3 === 0 ? hi : (i % 3 === 1 ? tc : lo)));
    }
    return c;
  }
  switch (id) {
    case I.STICK: bline(px, 3, 13, 12, 4, BR); bline(px, 4, 13, 12, 5, [150, 108, 60]); break;
    case I.COAL: disc(px, 8, 8, 4, [34, 34, 38], 0.5); px(6, 6, [90, 90, 96]); px(7, 6, [70, 70, 76]); break;
    case I.IRON_INGOT: case I.GOLD_INGOT: { const t = id === I.IRON_INGOT ? [225, 225, 228] : [250, 210, 60]; for (let y = 6; y <= 10; y++) for (let x = 3 + (10 - y) / 2 | 0; x <= 11 + (10 - y) / 2 | 0; x++) px(x, y, y === 6 ? t.map(v => clamp255(v * 1.15 + 10)) : (y === 10 ? t.map(v => v * 0.7) : t)); break; }
    case I.DIAMOND: { for (let y = 4; y <= 12; y++) { const w = y <= 7 ? (y - 3) * 2 : (13 - y) * 1.5; for (let x = Math.round(8 - w / 2); x <= Math.round(8 + w / 2); x++) px(x, y, [70, 225, 215].map(v => clamp255(v * (0.8 + hsh(x, y, 91) * 0.35)))); } px(7, 5, [220, 255, 255]); px(8, 6, [200, 255, 255]); break; }
    case I.APPLE: disc(px, 8, 9, 4, [210, 36, 40], 0.18); px(7, 7, [255, 150, 150]); px(8, 3, [100, 70, 30]); px(8, 4, [100, 70, 30]); px(9, 3, [60, 160, 50]); px(10, 3, [60, 160, 50]); break;
    case I.RAW_PORK: case I.COOKED_PORK: { const t = id === I.RAW_PORK ? [235, 140, 150] : [160, 90, 50]; disc(px, 8, 8, 5, t, 0.15); disc(px, 8, 8, 2, t.map(v => clamp255(v * 1.18)), 0.1); px(5, 6, [250, 235, 220]); break; }
    case I.ROTTEN: disc(px, 8, 8, 5, [110, 128, 60], 0.35); disc(px, 6, 7, 2, [150, 70, 50], 0.3); break;
    case I.GUNPOWDER: for (let i = 0; i < 40; i++) { const a = hsh(i, 1, 92) * 6.28, r = hsh(i, 2, 92) * 5; px(Math.round(8 + Math.cos(a) * r), Math.round(10 + Math.sin(a) * r * 0.6), [70 + hsh(i, 3, 92) * 60 | 0, 70 + hsh(i, 3, 92) * 60 | 0, 74 + hsh(i, 3, 92) * 60 | 0]); } break;
    case I.FIBER: for (let i = 0; i < 6; i++) bline(px, 3 + i * 2, 13, 4 + i * 2 - (i % 2), 3 + i % 3, [225, 225, 215]); break;
    default: px(7, 7, [255, 0, 255]);
  }
  return c;
}
const ICON_CACHE = {};
function iconURL(id) {
  if (ICON_CACHE[id]) return ICON_CACHE[id];
  const c = document.createElement('canvas'); c.width = c.height = 32; const g = c.getContext('2d'); g.imageSmoothingEnabled = false;
  if (id >= 256) g.drawImage(itemCanvas(id), 0, 0, 32, 32);
  else {
    const b = BL[id]; const sh = b.sh;
    if (sh === SH.CROSS || sh === SH.TORCH) g.drawImage(ATLAS, (b.t[0] % 16) * 16, (b.t[0] >> 4) * 16, 16, 16, 0, 0, 32, 32);
    else {
      const face = (tile, m, shade) => {
        g.save(); g.setTransform(m[0], m[1], m[2], m[3], m[4], m[5]); g.drawImage(ATLAS, (tile % 16) * 16, (tile >> 4) * 16, 16, 16, 0, 0, 16, 16);
        if (shade) { g.fillStyle = `rgba(0,0,0,${shade})`; g.fillRect(0, 0, 16, 16); } g.restore();
      };
      const k = 14 / 16, q = 7 / 16;
      const frontTile = b.front >= 0 ? b.front : b.t[4];
      face(b.t[2], [k, q, -k, q, 16, 2], 0);
      face(frontTile, [k, q, 0, k, 2, 9], 0.22);
      face(b.t[0], [k, -q, 0, k, 16, 16], 0.42);
    }
  }
  return ICON_CACHE[id] = c.toDataURL();
}

/* ---- 04_world.js ---- */
'use strict';
/* ================= MineKaggle :: voxel world, lighting, fluids, physics helpers ================= */
class World {
  constructor(nx, ny, nz, blocks, biomes) {
    this.nx = nx; this.ny = ny; this.nz = nz; this.blocks = blocks; this.biomes = biomes;
    const n = nx * ny * nz;
    this.meta = new Uint8Array(n); this.sky = new Uint8Array(n); this.blk = new Uint8Array(n);
    this.hmap = new Uint8Array(nx * nz);
    this.ccx = nx >> 4; this.ccz = nz >> 4;
    this.dirty = new Set(); this.urgent = new Set();
    this.edits = new Map(); this.ticks = new Map(); this.furnaces = new Map();
    this.q = []; this.time = 0; this.tickAcc = 0; this.record = true;
    this.onBreakNatural = null; this.onTNT = null;
  }
  idx(x, y, z) { return (x * this.nz + z) * this.ny + y; }
  inb(x, y, z) { return x >= 0 && y >= 0 && z >= 0 && x < this.nx && y < this.ny && z < this.nz; }
  get(x, y, z) {
    if (y < 0) return B.BEDROCK; if (y >= this.ny) return 0;
    if (x < 0 || z < 0 || x >= this.nx || z >= this.nz) return B.BEDROCK;
    return this.blocks[(x * this.nz + z) * this.ny + y];
  }
  getMeta(x, y, z) { return this.inb(x, y, z) ? this.meta[this.idx(x, y, z)] : 0; }
  skyAt(x, y, z) { if (y >= this.ny) return 15; if (y < 0 || x < 0 || z < 0 || x >= this.nx || z >= this.nz) return x < 0 || z < 0 || x >= this.nx || z >= this.nz ? 15 : 0; return this.sky[(x * this.nz + z) * this.ny + y]; }
  blkAt(x, y, z) { return this.inb(x, y, z) ? this.blk[(x * this.nz + z) * this.ny + y] : 0; }
  solid(x, y, z) { return SOLID[this.get(x, y, z)] === 1; }
  computeHmap() {
    const {nx, ny, nz, blocks, hmap} = this;
    for (let c = 0; c < nx * nz; c++) { let h = ny; const base = c * ny; while (h > 0 && !LBLOCK[blocks[base + h - 1]]) h--; hmap[c] = h; }
  }
  /* Re-computes sky + block light inside a box (clipped), seeding from the outside. Returns bounding box of changed cells. */
  relight(x0, y0, z0, x1, y1, z1, track) {
    const {nx, ny, nz, blocks, sky, blk, hmap} = this;
    x0 = Math.max(0, x0); y0 = Math.max(0, y0); z0 = Math.max(0, z0); x1 = Math.min(nx - 1, x1); y1 = Math.min(ny - 1, y1); z1 = Math.min(nz - 1, z1);
    const sx = x1 - x0 + 1, sy = y1 - y0 + 1, sz = z1 - z0 + 1;
    let snapS = null, snapB = null;
    if (track) { snapS = new Uint8Array(sx * sy * sz); snapB = new Uint8Array(sx * sy * sz); let k = 0; for (let x = x0; x <= x1; x++) for (let z = z0; z <= z1; z++) { const base = (x * nz + z) * ny; for (let y = y0; y <= y1; y++, k++) { snapS[k] = sky[base + y]; snapB[k] = blk[base + y]; } } }
    const q = this.q; q.length = 0;
    const NY = ny, NZY = nz * ny;
    for (let x = x0; x <= x1; x++) for (let z = z0; z <= z1; z++) {
      const col = x * nz + z, base = col * ny, h = hmap[col];
      for (let y = y0; y <= y1; y++) {
        const i = base + y; blk[i] = 0;
        if (y >= h) { sky[i] = 15; let need = false;
          if (x > 0 && hmap[col - nz] > y) need = true; else if (x < nx - 1 && hmap[col + nz] > y) need = true; else if (z > 0 && hmap[col - 1] > y) need = true; else if (z < nz - 1 && hmap[col + 1] > y) need = true;
          if (need) q.push(i);
        } else sky[i] = 0;
      }
    }
    // boundary inflow of sky light from outside the box
    const inflow = (arr, i, ni) => { const v = arr[ni] - 1; if (v > arr[i] && !OPAQUE[blocks[i]]) { arr[i] = v; return true; } return false; };
    const bnd = [];
    for (let x = x0; x <= x1; x++) for (let z = z0; z <= z1; z++) { const base = (x * nz + z) * ny; for (let y = y0; y <= y1; y++) {
      if (x !== x0 && x !== x1 && z !== z0 && z !== z1 && y !== y0 && y !== y1) { if (y !== y0 + 1) { y = y1 - 1; } continue; }
      const i = base + y; if (OPAQUE[blocks[i]]) continue;
      if (x === x0 && x0 > 0 && inflow(sky, i, i - NZY)) bnd.push(i); if (x === x1 && x1 < nx - 1 && inflow(sky, i, i + NZY)) bnd.push(i);
      if (z === z0 && z0 > 0 && inflow(sky, i, i - NY)) bnd.push(i); if (z === z1 && z1 < nz - 1 && inflow(sky, i, i + NY)) bnd.push(i);
      if (y === y0 && y0 > 0 && inflow(sky, i, i - 1)) bnd.push(i); if (y === y1 && y1 < ny - 1 && inflow(sky, i, i + 1)) bnd.push(i);
    } }
    for (const i of bnd) q.push(i);
    this._bfs(sky, x0, y0, z0, x1, y1, z1);
    // block light
    q.length = 0; bnd.length = 0;
    for (let x = x0; x <= x1; x++) for (let z = z0; z <= z1; z++) { const base = (x * nz + z) * ny; for (let y = y0; y <= y1; y++) { const i = base + y, e = EMIT[blocks[i]]; if (e) { blk[i] = e; q.push(i); } } }
    for (let x = x0; x <= x1; x++) for (let z = z0; z <= z1; z++) { const base = (x * nz + z) * ny; for (let y = y0; y <= y1; y++) {
      if (x !== x0 && x !== x1 && z !== z0 && z !== z1 && y !== y0 && y !== y1) { if (y !== y0 + 1) { y = y1 - 1; } continue; }
      const i = base + y; if (OPAQUE[blocks[i]]) continue;
      if (x === x0 && x0 > 0 && inflow(blk, i, i - NZY)) q.push(i); if (x === x1 && x1 < nx - 1 && inflow(blk, i, i + NZY)) q.push(i);
      if (z === z0 && z0 > 0 && inflow(blk, i, i - NY)) q.push(i); if (z === z1 && z1 < nz - 1 && inflow(blk, i, i + NY)) q.push(i);
      if (y === y0 && y0 > 0 && inflow(blk, i, i - 1)) q.push(i); if (y === y1 && y1 < ny - 1 && inflow(blk, i, i + 1)) q.push(i);
    } }
    this._bfs(blk, x0, y0, z0, x1, y1, z1);
    if (!track) return null;
    let bx0 = 1e9, by0 = 1e9, bz0 = 1e9, bx1 = -1, by1 = -1, bz1 = -1, k = 0;
    for (let x = x0; x <= x1; x++) for (let z = z0; z <= z1; z++) { const base = (x * nz + z) * ny; for (let y = y0; y <= y1; y++, k++) {
      if (snapS[k] !== sky[base + y] || snapB[k] !== blk[base + y]) { if (x < bx0) bx0 = x; if (x > bx1) bx1 = x; if (y < by0) by0 = y; if (y > by1) by1 = y; if (z < bz0) bz0 = z; if (z > bz1) bz1 = z; }
    } }
    return bx1 < 0 ? null : {x0: bx0, y0: by0, z0: bz0, x1: bx1, y1: by1, z1: bz1};
  }
  _bfs(arr, x0, y0, z0, x1, y1, z1) {
    const {nx, ny, nz, blocks} = this, q = this.q; const NZY = nz * ny;
    for (let qi = 0; qi < q.length; qi++) {
      const i = q[qi], L = arr[i]; if (L <= 1) continue;
      const y = i % ny, t = (i - y) / ny, z = t % nz, x = (t - z) / nz, nl = L - 1;
      let n;
      if (x > x0) { n = i - NZY; if (arr[n] < nl && !OPAQUE[blocks[n]]) { arr[n] = nl; q.push(n); } }
      if (x < x1) { n = i + NZY; if (arr[n] < nl && !OPAQUE[blocks[n]]) { arr[n] = nl; q.push(n); } }
      if (z > z0) { n = i - ny; if (arr[n] < nl && !OPAQUE[blocks[n]]) { arr[n] = nl; q.push(n); } }
      if (z < z1) { n = i + ny; if (arr[n] < nl && !OPAQUE[blocks[n]]) { arr[n] = nl; q.push(n); } }
      if (y > y0) { n = i - 1; if (arr[n] < nl && !OPAQUE[blocks[n]]) { arr[n] = nl; q.push(n); } }
      if (y < y1) { n = i + 1; if (arr[n] < nl && !OPAQUE[blocks[n]]) { arr[n] = nl; q.push(n); } }
    }
    q.length = 0;
  }
  fullRelight() { this.computeHmap(); this.relight(0, 0, 0, this.nx - 1, this.ny - 1, this.nz - 1, false); }

  markChunks(x0, z0, x1, z1, urgent) {
    const cx0 = Math.max(0, x0 >> 4), cx1 = Math.min(this.ccx - 1, x1 >> 4), cz0 = Math.max(0, z0 >> 4), cz1 = Math.min(this.ccz - 1, z1 >> 4);
    for (let cx = cx0; cx <= cx1; cx++) for (let cz = cz0; cz <= cz1; cz++) { const k = cx * this.ccz + cz; this.dirty.add(k); if (urgent) this.urgent.add(k); }
  }
  /* Single block change with full bookkeeping. */
  set(x, y, z, id, meta) {
    meta = meta || 0;
    if (!this.inb(x, y, z)) return false;
    const i = this.idx(x, y, z);
    if (this.blocks[i] === id && this.meta[i] === meta) return false;
    this.blocks[i] = id; this.meta[i] = meta;
    const col = x * this.nz + z;
    if (LBLOCK[id]) { if (y + 1 > this.hmap[col]) this.hmap[col] = y + 1; }
    else if (y + 1 === this.hmap[col]) { let h = y; while (h > 0 && !LBLOCK[this.blocks[col * this.ny + h - 1]]) h--; this.hmap[col] = h; }
    if (this.record) this.edits.set(i, id | (meta << 8));
    const ch = this.relight(x - 15, y - 15, z - 15, x + 15, y + 15, z + 15, true);
    this.markChunks(x - 1, z - 1, x + 1, z + 1, true);
    if (ch) this.markChunks(ch.x0 - 1, ch.z0 - 1, ch.x1 + 1, ch.z1 + 1, false);
    this.notify(x, y, z);
    return true;
  }
  /* Many changes (explosions): list of [x,y,z,id,meta] */
  batch(list) {
    if (!list.length) return;
    let x0 = 1e9, y0 = 1e9, z0 = 1e9, x1 = -1, y1 = -1, z1 = -1;
    const cols = new Set();
    for (const [x, y, z, id, meta] of list) {
      if (!this.inb(x, y, z)) continue;
      const i = this.idx(x, y, z); this.blocks[i] = id; this.meta[i] = meta || 0;
      if (this.record) this.edits.set(i, id | ((meta || 0) << 8));
      cols.add(x * this.nz + z);
      if (x < x0) x0 = x; if (x > x1) x1 = x; if (y < y0) y0 = y; if (y > y1) y1 = y; if (z < z0) z0 = z; if (z > z1) z1 = z;
    }
    for (const c of cols) { let h = this.ny; const base = c * this.ny; while (h > 0 && !LBLOCK[this.blocks[base + h - 1]]) h--; this.hmap[c] = h; }
    const ch = this.relight(x0 - 15, y0 - 15, z0 - 15, x1 + 15, y1 + 15, z1 + 15, true);
    this.markChunks(x0 - 1, z0 - 1, x1 + 1, z1 + 1, true);
    if (ch) this.markChunks(ch.x0 - 1, ch.z0 - 1, ch.x1 + 1, ch.z1 + 1, false);
    for (const [x, y, z] of list) this.notify(x, y, z);
  }
  active(id) { return id === B.WATER || id === B.FLOW || id === B.SAND || id === B.GRAVEL || isPlant(id) || id === B.TORCH || id === B.CACTUS; }
  schedule(x, y, z, delay) {
    if (!this.inb(x, y, z)) return;
    if (!this.active(this.blocks[this.idx(x, y, z)])) return;
    const i = this.idx(x, y, z); if (!this.ticks.has(i)) this.ticks.set(i, this.time + delay);
  }
  notify(x, y, z) {
    this.schedule(x, y, z, 0.12);
    this.schedule(x + 1, y, z, 0.12); this.schedule(x - 1, y, z, 0.12); this.schedule(x, y + 1, z, 0.12); this.schedule(x, y - 1, z, 0.12); this.schedule(x, y, z + 1, 0.12); this.schedule(x, y, z - 1, 0.12);
    // fluids need slower pacing: handled in runTick by rescheduling
  }
  update(dt) {
    this.time += dt; this.tickAcc += dt;
    if (this.tickAcc < 0.1) return; this.tickAcc = 0;
    if (!this.ticks.size) return;
    const due = []; for (const [i, t] of this.ticks) if (t <= this.time) { due.push(i); if (due.length > 300) break; }
    for (const i of due) {
      this.ticks.delete(i);
      const y = i % this.ny, t = (i - y) / this.ny, z = t % this.nz, x = (t - z) / this.nz;
      this.runTick(x, y, z);
    }
  }
  runTick(x, y, z) {
    const id = this.get(x, y, z);
    if (isFalling(id)) {
      const b = this.get(x, y - 1, z);
      if (y > 0 && (b === 0 || isLiquid(b) || isPlant(b) || b === B.TORCH)) { this.set(x, y, z, 0); this.set(x, y - 1, z, id); }
    } else if (isPlant(id)) {
      const b = this.get(x, y - 1, z);
      const ok = id === B.DEADBUSH ? (b === B.SAND || b === B.DIRT || b === B.SANDSTONE || b === B.GRASS) : (b === B.GRASS || b === B.DIRT || b === B.SNOW);
      if (!ok) this.breakNatural(x, y, z, id);
    } else if (id === B.CACTUS) {
      const b = this.get(x, y - 1, z);
      if (!(b === B.SAND || b === B.CACTUS) || this.solid(x + 1, y, z) || this.solid(x - 1, y, z) || this.solid(x, y, z + 1) || this.solid(x, y, z - 1)) this.breakNatural(x, y, z, id);
    } else if (id === B.TORCH) {
      const m = this.getMeta(x, y, z); const ox = [0, -1, 1, 0, 0][m], oz = [0, 0, 0, -1, 1][m];
      const ok = m === 0 ? this.solid(x, y - 1, z) : this.solid(x + ox, y, z + oz);
      if (!ok) this.breakNatural(x, y, z, id);
    } else if (isWater(id)) this.flow(x, y, z, id);
  }
  breakNatural(x, y, z, id) { this.set(x, y, z, 0); if (this.onBreakNatural) this.onBreakNatural(x, y, z, id); }
  flow(x, y, z, id) {
    const i = this.idx(x, y, z); const m = this.meta[i];
    const D = [[1, 0], [-1, 0], [0, 1], [0, -1]];
    const pace = 0.28;
    if (id === B.FLOW) {
      let feed = 0;
      if (isWater(this.get(x, y + 1, z))) feed = 8;
      for (const [dx, dz] of D) {
        const nb = this.get(x + dx, y, z + dz);
        if (nb === B.WATER) feed = Math.max(feed, 7);
        else if (nb === B.FLOW) { const nm = this.getMeta(x + dx, y, z + dz); if (nm <= 7) feed = Math.max(feed, nm - 1); else { const bl = this.get(x + dx, y - 1, z + dz); if (!(bl === 0 || isWater(bl) || isPlant(bl))) feed = Math.max(feed, 7); } }
      }
      if (feed <= 0) { this.set(x, y, z, 0); return; }
      if (feed !== m) { this.set(x, y, z, B.FLOW, feed); this.ticks.set(i, this.time + pace); return; }
    }
    const below = this.get(x, y - 1, z);
    if (y > 0 && (below === 0 || isPlant(below))) { this.set(x, y - 1, z, B.FLOW, 8); return; }
    if (y > 0 && isWater(below)) { if (below === B.FLOW && this.getMeta(x, y - 1, z) !== 8) this.set(x, y - 1, z, B.FLOW, 8); return; }
    const L = id === B.WATER ? 7 : (m === 8 ? 7 : m - 1);
    if (L < 1) return;
    for (const [dx, dz] of D) {
      const nx = x + dx, nz = z + dz, nb = this.get(nx, y, nz);
      if (REPL[nb] && !isLiquid(nb)) this.set(nx, y, nz, B.FLOW, L);
      else if (nb === B.FLOW) { const nm = this.getMeta(nx, y, nz); if (nm < L) { this.set(nx, y, nz, B.FLOW, L); } }
      else if (nb === B.LAVA) { this.set(nx, y, nz, nb === B.LAVA ? B.COBBLE : nb); }
    }
    for (const [dx, dz] of D) { const nx = x + dx, nz = z + dz; if (this.get(nx, y, nz) === B.FLOW) { const k = this.idx(nx, y, nz); if (!this.ticks.has(k)) this.ticks.set(k, this.time + pace); } }
  }
  raycast(ox, oy, oz, dx, dy, dz, maxd) {
    let x = Math.floor(ox), y = Math.floor(oy), z = Math.floor(oz);
    const sx = dx > 0 ? 1 : -1, sy = dy > 0 ? 1 : -1, sz = dz > 0 ? 1 : -1;
    const tdx = dx !== 0 ? Math.abs(1 / dx) : 1e30, tdy = dy !== 0 ? Math.abs(1 / dy) : 1e30, tdz = dz !== 0 ? Math.abs(1 / dz) : 1e30;
    let tmx = dx !== 0 ? ((sx > 0 ? x + 1 - ox : ox - x) * tdx) : 1e30, tmy = dy !== 0 ? ((sy > 0 ? y + 1 - oy : oy - y) * tdy) : 1e30, tmz = dz !== 0 ? ((sz > 0 ? z + 1 - oz : oz - z) * tdz) : 1e30;
    let nxn = 0, nyn = 0, nzn = 0, t = 0;
    for (let n = 0; n < 200; n++) {
      const id = this.get(x, y, z);
      if (id !== 0 && TARGET[id] && id !== B.LAVA) {
        return {x, y, z, id, nx: nxn, ny: nyn, nz: nzn, t};
      }
      if (tmx < tmy && tmx < tmz) { t = tmx; if (t > maxd) return null; x += sx; tmx += tdx; nxn = -sx; nyn = 0; nzn = 0; }
      else if (tmy < tmz) { t = tmy; if (t > maxd) return null; y += sy; tmy += tdy; nxn = 0; nyn = -sy; nzn = 0; }
      else { t = tmz; if (t > maxd) return null; z += sz; tmz += tdz; nxn = 0; nyn = 0; nzn = -sz; }
    }
    return null;
  }
  /* AABB collision: moves entity e (x,y,z feet-centre, hw half width, h height) along an axis */
  collideAxis(e, axis, d) {
    if (d === 0) return false;
    const eps = 0.0005; e[axis] += d;
    const x0 = Math.floor(e.x - e.hw), x1 = Math.floor(e.x + e.hw - 1e-6), y0 = Math.floor(e.y), y1 = Math.floor(e.y + e.h - 1e-6), z0 = Math.floor(e.z - e.hw), z1 = Math.floor(e.z + e.hw - 1e-6);
    let hit = false;
    for (let bx = x0; bx <= x1; bx++) for (let by = y0; by <= y1; by++) for (let bz = z0; bz <= z1; bz++) {
      const id = this.get(bx, by, bz); if (!SOLID[id]) continue;
      const top = by + HH[id];
      if (e.y >= top - 1e-6 || e.y + e.h <= by + 1e-6) continue;
      if (axis === 'x') { e.x = d > 0 ? bx - e.hw - eps : bx + 1 + e.hw + eps; hit = true; }
      else if (axis === 'z') { e.z = d > 0 ? bz - e.hw - eps : bz + 1 + e.hw + eps; hit = true; }
      else { if (d > 0) e.y = by - e.h - eps; else { e.y = top + eps; e.onGround = true; } hit = true; }
    }
    return hit;
  }
  /* returns overlapping block ids test for liquids */
  inLiquid(e, which) {
    const x = Math.floor(e.x), z = Math.floor(e.z);
    for (const yy of [e.y + 0.1, e.y + e.h * 0.5, e.y + e.h - 0.1]) { const id = this.get(x, Math.floor(yy), z); if (which === 'water' ? isWater(id) : id === B.LAVA) return true; }
    return false;
  }
  waterHeight(id, meta) { return id === B.WATER ? 0.875 : (meta === 8 ? 1 : 0.1 + meta * 0.1); }
  findSpawn() {
    const cx = this.nx >> 1, cz = this.nz >> 1; let best = null, bd = 1e9;
    for (let r = 0; r < 90; r += 1) for (let a = 0; a < Math.max(1, r * 4); a++) {
      const th = a / Math.max(1, r * 4) * Math.PI * 2, x = Math.floor(cx + Math.cos(th) * r), z = Math.floor(cz + Math.sin(th) * r);
      if (x < 6 || z < 6 || x >= this.nx - 6 || z >= this.nz - 6) continue;
      const h = this.hmap[x * this.nz + z]; if (h <= 23) continue;
      const g = this.get(x, h - 1, z); if (g !== B.GRASS && g !== B.SAND && g !== B.SNOW && g !== B.STONE) continue;
      if (this.get(x, h, z) !== 0 && !isPlant(this.get(x, h, z))) continue;
      if (this.get(x, h + 1, z) !== 0) continue;
      const bi = this.biomes ? this.biomes[x * this.nz + z] : 2; const score = r + (bi === 2 || bi === 3 ? 0 : 25);
      if (score < bd) { bd = score; best = [x + 0.5, h, z + 0.5]; }
    }
    return best || [cx + 0.5, this.ny - 2, cz + 0.5];
  }
  serializeEdits() { const a = []; for (const [i, v] of this.edits) a.push(i, v); return a; }
  applyEdits(a) { for (let k = 0; k < a.length; k += 2) { const i = a[k], v = a[k + 1]; this.blocks[i] = v & 255; this.meta[i] = v >> 8; this.edits.set(i, v); } }
}

/* ---- 05_render.js ---- */
'use strict';
/* ================= MineKaggle :: WebGL renderer (chunk mesher, sky, entities) ================= */
const M4 = {
  id() { return new Float32Array([1,0,0,0, 0,1,0,0, 0,0,1,0, 0,0,0,1]); },
  mul(a, b) { const o = new Float32Array(16); for (let c = 0; c < 4; c++) for (let r = 0; r < 4; r++) { let s = 0; for (let k = 0; k < 4; k++) s += a[k * 4 + r] * b[c * 4 + k]; o[c * 4 + r] = s; } return o; },
  persp(fov, asp, n, f) { const t = 1 / Math.tan(fov / 2), o = new Float32Array(16); o[0] = t / asp; o[5] = t; o[10] = (f + n) / (n - f); o[11] = -1; o[14] = 2 * f * n / (n - f); return o; },
  trans(x, y, z) { const m = M4.id(); m[12] = x; m[13] = y; m[14] = z; return m; },
  scale(x, y, z) { const m = M4.id(); m[0] = x; m[5] = y; m[10] = z; return m; },
  rotY(a) { const m = M4.id(), c = Math.cos(a), s = Math.sin(a); m[0] = c; m[2] = -s; m[8] = s; m[10] = c; return m; },
  rotX(a) { const m = M4.id(), c = Math.cos(a), s = Math.sin(a); m[5] = c; m[6] = s; m[9] = -s; m[10] = c; return m; },
  rotZ(a) { const m = M4.id(), c = Math.cos(a), s = Math.sin(a); m[0] = c; m[1] = s; m[4] = -s; m[5] = c; return m; },
  view(e, f, r, u) { const m = M4.id(); m[0] = r[0]; m[4] = r[1]; m[8] = r[2]; m[1] = u[0]; m[5] = u[1]; m[9] = u[2]; m[2] = -f[0]; m[6] = -f[1]; m[10] = -f[2]; m[12] = -(r[0]*e[0]+r[1]*e[1]+r[2]*e[2]); m[13] = -(u[0]*e[0]+u[1]*e[1]+u[2]*e[2]); m[14] = f[0]*e[0]+f[1]*e[1]+f[2]*e[2]; return m; }
};
const FACES = [
  {n: [1,0,0],  c: [[1,0,1],[1,0,0],[1,1,0],[1,1,1]], sh: 0.80},
  {n: [-1,0,0], c: [[0,0,0],[0,0,1],[0,1,1],[0,1,0]], sh: 0.80},
  {n: [0,1,0],  c: [[0,1,1],[1,1,1],[1,1,0],[0,1,0]], sh: 1.00},
  {n: [0,-1,0], c: [[0,0,0],[1,0,0],[1,0,1],[0,0,1]], sh: 0.50},
  {n: [0,0,1],  c: [[0,0,1],[1,0,1],[1,1,1],[0,1,1]], sh: 0.64},
  {n: [0,0,-1], c: [[1,0,0],[0,0,0],[0,1,0],[1,1,0]], sh: 0.64}
];
const FUV = [[0,1],[1,1],[1,0],[0,0]];
const AOV = [0.42, 0.62, 0.82, 1.0];

class MeshBuf {
  constructor() { this.buf = new ArrayBuffer(1 << 20); this.f = new Float32Array(this.buf); this.u = new Uint32Array(this.buf); this.n = 0; }
  grow() { const nb = new ArrayBuffer(this.buf.byteLength * 2); new Uint8Array(nb).set(new Uint8Array(this.buf)); this.buf = nb; this.f = new Float32Array(nb); this.u = new Uint32Array(nb); }
  vert(x, y, z, u, v, p) { if ((this.n + 1) * 24 > this.buf.byteLength) this.grow(); const o = this.n * 6; this.f[o] = x; this.f[o+1] = y; this.f[o+2] = z; this.f[o+3] = u; this.f[o+4] = v; this.u[o+5] = p; this.n++; }
  quad(P, U, V, L, flip) { // P: 4 positions (arrays), U/V uv, L packed light x4
    const o = flip ? [1,2,3,1,3,0] : [0,1,2,0,2,3];
    for (const k of o) this.vert(P[k][0], P[k][1], P[k][2], U[k], V[k], L[k]);
  }
  take() { return new Float32Array(this.buf.slice(0, this.n * 24)); }
  reset() { this.n = 0; }
}
const pack = (sky, blk, shade, flag) => ((Math.max(0, Math.min(255, sky | 0))) | (Math.max(0, Math.min(255, blk | 0)) << 8) | (Math.max(0, Math.min(255, shade | 0)) << 16) | (flag << 24)) >>> 0;
const TS = 1 / 16, EPS = 0.0008;
const tileUV = (tile, u) => ((tile % 16) + u * (1 - 2 * EPS * 16) + EPS * 16) * TS;
const tileV = (tile, v) => ((tile >> 4) + v * (1 - 2 * EPS * 16) + EPS * 16) * TS;

const VS_WORLD = `attribute vec3 aPos; attribute vec2 aUV; attribute vec4 aL;
uniform mat4 uVP; uniform float uTime; uniform vec3 uCam;
varying vec2 vUV; varying vec4 vL; varying float vDist; varying vec3 vW;
void main(){ vec3 p=aPos; float f=floor(aL.w*255.0+0.5);
 if(f>0.5&&f<1.5){ p.y+=sin(p.x*1.7+uTime*1.8)*0.03+sin(p.z*1.3+uTime*1.4)*0.03-0.025; }
 else if(f>2.5){ p.x+=sin(uTime*2.0+p.y*3.0+p.z)*0.035; p.z+=cos(uTime*1.7+p.y*2.0+p.x)*0.035; }
 vUV=aUV; vL=aL; vW=p; vDist=length(p-uCam); gl_Position=uVP*vec4(p,1.0); }`;
const FS_WORLD = `#ifdef GL_FRAGMENT_PRECISION_HIGH
precision highp float;
#else
precision mediump float;
#endif
uniform sampler2D uTex; uniform float uDay; uniform vec3 uSkyTint; uniform vec3 uFog; uniform vec2 uFogR; uniform float uTime; uniform float uPass;
varying vec2 vUV; varying vec4 vL; varying float vDist; varying vec3 vW;
void main(){ vec4 t=texture2D(uTex,vUV); float f=floor(vL.w*255.0+0.5);
 if(uPass<0.5&&t.a<0.5) discard;
 float sk=pow(vL.x,1.55)*uDay; float bl=pow(vL.y,1.9);
 vec3 lc=max(uSkyTint*sk, vec3(1.18,0.9,0.62)*bl)+0.02;
 vec3 c=t.rgb*lc*vL.z; float a=1.0;
 if(f>1.5&&f<2.5){ float sh=0.85+0.15*sin(vW.x*3.0+uTime*2.0)*sin(vW.z*3.0+uTime*1.6); c=t.rgb*sh*1.15; }
 if(uPass>0.5){ c*=0.9+0.1*sin(vW.x*2.3+uTime*1.3)*sin(vW.z*2.1+uTime*1.1); a=0.72; }
 float fg=clamp((vDist-uFogR.x)/(uFogR.y-uFogR.x),0.0,1.0);
 c=mix(c,uFog,fg*fg*(3.0-2.0*fg)); gl_FragColor=vec4(c,a); }`;
const VS_SKY = `attribute vec2 aP; varying vec2 vN; void main(){ vN=aP; gl_Position=vec4(aP,0.9999,1.0); }`;
const FS_SKY = `precision highp float; varying vec2 vN;
uniform vec3 uF,uR,uU,uSun,uMoon,uZen,uHor,uCam; uniform float uDusk,uNight,uStars,uTime,uCloudY,uCloudL,uDayF;
float h21(vec2 p){ return fract(sin(dot(p,vec2(127.1,311.7)))*43758.5453); }
float h31(vec3 p){ return fract(sin(dot(p,vec3(127.1,311.7,74.7)))*43758.5453); }
float vn(vec2 p){ vec2 i=floor(p),f=fract(p); f=f*f*(3.0-2.0*f); return mix(mix(h21(i),h21(i+vec2(1,0)),f.x),mix(h21(i+vec2(0,1)),h21(i+vec2(1,1)),f.x),f.y); }
float fbm(vec2 p){ return vn(p)*0.55+vn(p*2.1)*0.28+vn(p*4.3)*0.17; }
void main(){ vec3 d=normalize(uF+uR*vN.x+uU*vN.y);
 float h=clamp(d.y,0.0,1.0); vec3 c=mix(uHor,uZen,pow(h,0.5));
 if(d.y<0.0) c=mix(uHor,uHor*0.75,clamp(-d.y*4.0,0.0,1.0));
 float sd=max(dot(d,uSun),0.0);
 c+=vec3(1.0,0.5,0.2)*pow(sd,5.0)*uDusk*0.7*(1.0-h*0.6);
 c+=vec3(1.0,0.9,0.7)*pow(sd,48.0)*0.5*uDayF;
 float disk=smoothstep(0.9988,0.9994,dot(d,uSun)); c=mix(c,vec3(1.0,0.96,0.8),disk*uDayF);
 float md=dot(d,uMoon); c=mix(c,vec3(0.92,0.95,1.0),smoothstep(0.9990,0.9995,md)*uNight);
 if(d.y>0.0){ vec3 sp=d*70.0; float r=h31(floor(sp)); float tw=0.6+0.4*sin(uTime*2.0+r*40.0); c+=vec3(1.0)*step(0.9965,r)*uStars*tw*smoothstep(0.0,0.2,d.y); }
 if(d.y>0.015){ vec2 uv=(uCam.xz+d.xz*((uCloudY-uCam.y)/d.y))*0.011+vec2(uTime*0.006,uTime*0.002); float n=fbm(uv); float cov=smoothstep(0.50,0.68,n)*smoothstep(0.015,0.16,d.y); vec3 cc=mix(uHor,vec3(1.0),0.6)*uCloudL; c=mix(c,cc,cov*0.88); }
 gl_FragColor=vec4(c,1.0); }`;
const VS_ENT = `attribute vec3 aPos; attribute vec3 aNor; uniform mat4 uVP,uM; uniform vec3 uCam; varying float vSh; varying float vDist;
void main(){ vec4 w=uM*vec4(aPos,1.0); vec3 n=normalize(mat3(uM[0].xyz,uM[1].xyz,uM[2].xyz)*aNor+vec3(0.0001)); vSh=n.y>0.5?1.0:(n.y<-0.5?0.55:(abs(n.x)>0.5?0.82:0.68)); vDist=length(w.xyz-uCam); gl_Position=uVP*w; }`;
const FS_ENT = `precision mediump float; uniform vec3 uColor,uLight,uFog; uniform vec2 uFogR; uniform vec4 uFlash; uniform float uFlat,uAlpha; varying float vSh; varying float vDist;
void main(){ vec3 c=uColor*uLight*(uFlat>0.5?1.0:vSh); c=mix(c,uFlash.rgb,uFlash.a); float fg=clamp((vDist-uFogR.x)/(uFogR.y-uFogR.x),0.0,1.0); c=mix(c,uFog,fg*fg); gl_FragColor=vec4(c,uAlpha); }`;

class Renderer {
  constructor(canvas, world) {
    this.canvas = canvas; this.w = world;
    const opt = {antialias: true, alpha: false, powerPreference: 'high-performance', preserveDrawingBuffer: false};
    const gl = canvas.getContext('webgl', opt) || canvas.getContext('experimental-webgl', opt);
    if (!gl) throw new Error('WebGL not available');
    this.gl = gl;
    this.pWorld = this.prog(VS_WORLD, FS_WORLD, ['aPos','aUV','aL']); this.pSky = this.prog(VS_SKY, FS_SKY, ['aP']); this.pEnt = this.prog(VS_ENT, FS_ENT, ['aPos','aNor']);
    const tex = gl.createTexture(); gl.bindTexture(gl.TEXTURE_2D, tex);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, ATLAS);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.NEAREST); gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.NEAREST);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE); gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
    this.tex = tex;
    this.skyVB = gl.createBuffer(); gl.bindBuffer(gl.ARRAY_BUFFER, this.skyVB); gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1,-1, 3,-1, -1,3]), gl.STATIC_DRAW);
    // unit cube (centered) for entities / particles
    const cv = []; for (const f of FACES) { const o = [0,1,2,0,2,3]; for (const k of o) { const c = f.c[k]; cv.push(c[0] - 0.5, c[1] - 0.5, c[2] - 0.5, f.n[0], f.n[1], f.n[2]); } }
    this.cubeVB = gl.createBuffer(); gl.bindBuffer(gl.ARRAY_BUFFER, this.cubeVB); gl.bufferData(gl.ARRAY_BUFFER, new Float32Array(cv), gl.STATIC_DRAW);
    const ev = [], E = [[0,0,0,1,0,0],[1,0,0,1,1,0],[1,1,0,0,1,0],[0,1,0,0,0,0],[0,0,1,1,0,1],[1,0,1,1,1,1],[1,1,1,0,1,1],[0,1,1,0,0,1],[0,0,0,0,0,1],[1,0,0,1,0,1],[1,1,0,1,1,1],[0,1,0,0,1,1]];
    for (const e of E) ev.push(e[0]-.5,e[1]-.5,e[2]-.5,0,0,0, e[3]-.5,e[4]-.5,e[5]-.5,0,0,0);
    this.edgeVB = gl.createBuffer(); gl.bindBuffer(gl.ARRAY_BUFFER, this.edgeVB); gl.bufferData(gl.ARRAY_BUFFER, new Float32Array(ev), gl.STATIC_DRAW);
    this.chunks = new Array(world.ccx * world.ccz).fill(null);
    this.mb = new MeshBuf(); this.mw = new MeshBuf();
    this.crackVB = gl.createBuffer(); this.crackN = 0; this.crackKey = '';
    this.buildRing();
    this.stats = {tris: 0, chunks: 0, meshed: 0};
    this.fogR = [60, 120]; this.renderDist = 8;
    this.resize();
  }
  prog(vs, fs, attrs) {
    const gl = this.gl, mk = (t, s) => { const sh = gl.createShader(t); gl.shaderSource(sh, s); gl.compileShader(sh); if (!gl.getShaderParameter(sh, gl.COMPILE_STATUS)) throw new Error('Shader: ' + gl.getShaderInfoLog(sh)); return sh; };
    const p = gl.createProgram(); gl.attachShader(p, mk(gl.VERTEX_SHADER, vs)); gl.attachShader(p, mk(gl.FRAGMENT_SHADER, fs)); attrs.forEach((a, i) => gl.bindAttribLocation(p, i, a)); gl.linkProgram(p);
    if (!gl.getProgramParameter(p, gl.LINK_STATUS)) throw new Error('Link: ' + gl.getProgramInfoLog(p));
    p.u = {}; const n = gl.getProgramParameter(p, gl.ACTIVE_UNIFORMS); for (let i = 0; i < n; i++) { const a = gl.getActiveUniform(p, i); p.u[a.name] = gl.getUniformLocation(p, a.name); }
    return p;
  }
  resize() {
    const dpr = Math.min(window.devicePixelRatio || 1, this.quality === 'low' ? 1 : 1.5);
    const w = Math.floor(this.canvas.clientWidth * dpr), h = Math.floor(this.canvas.clientHeight * dpr);
    if (this.canvas.width !== w || this.canvas.height !== h) { this.canvas.width = w; this.canvas.height = h; }
    this.gl.viewport(0, 0, this.canvas.width, this.canvas.height);
  }
  buildRing() { // endless ocean illusion: four big quads around the finite world at sea level
    const w = this.w, S = 900, y = 22.875, a = -S, b = w.nx + S, c = -S, d = w.nz + S, mk = new MeshBuf();
    const P = pack(255, 0, 255, 1), u = tileUV(T.water, 0.5), v = tileV(T.water, 0.5);
    const rect = (x0, z0, x1, z1) => mk.quad([[x0,y,z1],[x1,y,z1],[x1,y,z0],[x0,y,z0]], [u,u,u,u], [v,v,v,v], [P,P,P,P], false);
    rect(a, c, 0, d); rect(w.nx, c, b, d); rect(0, c, w.nx, 0); rect(0, w.nz, w.nx, d);
    this.ringN = mk.n; this.ringVB = this.gl.createBuffer(); this.gl.bindBuffer(this.gl.ARRAY_BUFFER, this.ringVB); this.gl.bufferData(this.gl.ARRAY_BUFFER, mk.take(), this.gl.STATIC_DRAW);
  }
  /* ---------------- chunk meshing ---------------- */
  meshChunk(cx, cz) {
    const w = this.w, {nx, ny, nz, blocks, sky, blk, meta} = w, mb = this.mb, mw = this.mw; mb.reset(); mw.reset();
    const x0 = cx * 16, z0 = cz * 16, NZY = nz * ny;
    const get = (x, y, z) => w.get(x, y, z);
    const L = (arr, x, y, z) => (y >= ny) ? (arr === sky ? 15 : 0) : (y < 0 || x < 0 || z < 0 || x >= nx || z >= nz) ? (arr === sky && y >= 0 ? 15 : 0) : arr[(x * nz + z) * ny + y];
    const AX = [[0,1,2],[1,0,2],[2,0,1]];
    const e = [[1,0,0],[0,1,0],[0,0,1]];
    const cubeFace = (buf, x, y, z, f, tile, hh, flag, fullbright, topWater) => {
      const F = FACES[f], n = F.n, ax = n[0] ? 0 : n[1] ? 1 : 2, t1 = ax === 0 ? 1 : 0, t2 = ax === 2 ? 1 : 2;
      const cx0 = x + n[0], cy0 = y + n[1], cz0 = z + n[2];
      const s0 = L(sky, cx0, cy0, cz0), b0 = L(blk, cx0, cy0, cz0);
      const P = [], U = [], V = [], Lp = [], ao = [];
      for (let k = 0; k < 4; k++) {
        const c = F.c[k], sg1 = c[t1] ? 1 : -1, sg2 = c[t2] ? 1 : -1;
        const p1x = cx0 + e[t1][0] * sg1, p1y = cy0 + e[t1][1] * sg1, p1z = cz0 + e[t1][2] * sg1;
        const p2x = cx0 + e[t2][0] * sg2, p2y = cy0 + e[t2][1] * sg2, p2z = cz0 + e[t2][2] * sg2;
        const pcx = p1x + e[t2][0] * sg2, pcy = p1y + e[t2][1] * sg2, pcz = p1z + e[t2][2] * sg2;
        const o1 = OPAQUE[get(p1x, p1y, p1z)], o2 = OPAQUE[get(p2x, p2y, p2z)], oc = OPAQUE[get(pcx, pcy, pcz)];
        const a = (o1 && o2) ? 0 : 3 - (o1 + o2 + oc);
        let ss = s0, bb = b0, cnt = 1;
        if (!o1) { ss += L(sky, p1x, p1y, p1z); bb += L(blk, p1x, p1y, p1z); cnt++; }
        if (!o2) { ss += L(sky, p2x, p2y, p2z); bb += L(blk, p2x, p2y, p2z); cnt++; }
        if (!(o1 && o2) && !oc) { ss += L(sky, pcx, pcy, pcz); bb += L(blk, pcx, pcy, pcz); cnt++; }
        ss /= cnt; bb /= cnt;
        ao.push(a);
        const yy = c[1] ? hh : 0;
        P.push([x + c[0], y + yy, z + c[2]]);
        U.push(tileUV(tile, FUV[k][0]));
        V.push(tileV(tile, (f >= 2 && f <= 3) ? FUV[k][1] : (FUV[k][1] === 0 ? 1 - hh : 1)));
        const shade = fullbright ? 255 : AOV[a] * F.sh * 255;
        Lp.push(pack(ss / 15 * 255, bb / 15 * 255, shade, flag && (topWater ? (c[1] ? 1 : 0) : flag)));
      }
      buf.quad(P, U, V, Lp, ao[0] + ao[2] < ao[1] + ao[3]);
    };
    for (let x = x0; x < x0 + 16; x++) for (let z = z0; z < z0 + 16; z++) {
      const base = (x * nz + z) * ny;
      for (let y = 0; y < ny; y++) {
        const id = blocks[base + y]; if (id === 0) continue;
        const sh = SHAPE[id], b = BL[id];
        if (sh === SH.CUBE || sh === SH.SLAB) {
          const hh = sh === SH.SLAB ? HH[id] : 1, lava = id === B.LAVA;
          for (let f = 0; f < 6; f++) {
            const n = FACES[f].n, nid = get(x + n[0], y + n[1], z + n[2]);
            if (OPAQUE[nid] && hh === 1) continue;
            if (hh < 1 && f !== 2 && OPAQUE[nid]) continue;
            if (nid === id && (TCUBE[id] || lava)) continue;
            if (TCUBE[id] && (id === B.LEAVES || id === B.PINE_LEAVES) && (nid === B.LEAVES || nid === B.PINE_LEAVES)) continue;
            let tile = b.t[f];
            if (b.front >= 0 && f !== 2 && f !== 3) { const m = meta[base + y], front = [4, 5, 0, 1][m & 3]; if (f === front) tile = b.front; }
            cubeFace(mb, x, y, z, f, tile, hh, lava ? 2 : 0, lava, false);
          }
        } else if (sh === SH.LIQ) {
          const m = meta[base + y], above = get(x, y + 1, z), wh = above !== 0 && isWater(above) ? 1 : w.waterHeight(id, m);
          for (let f = 0; f < 6; f++) {
            const n = FACES[f].n, nid = get(x + n[0], y + n[1], z + n[2]);
            if (isWater(nid) || OPAQUE[nid] || f === 3) continue;
            const top = f === 2;
            cubeFace(mw, x, y, z, f, T.water, wh, 1, false, true);
            if (top) { // underside of the surface, seen from below
              const sky0 = L(sky, x, y + 1, z) / 15 * 255, P = pack(sky0, 0, 255, 1), u0 = tileUV(T.water, 0), u1 = tileUV(T.water, 1), v0 = tileV(T.water, 0), v1 = tileV(T.water, 1), yy = y + wh;
              mw.quad([[x,yy,z],[x+1,yy,z],[x+1,yy,z+1],[x,yy,z+1]], [u0,u1,u1,u0], [v1,v1,v0,v0], [P,P,P,P], false);
            }
          }
        } else if (sh === SH.CROSS) {
          const s0 = L(sky, x, y, z) / 15 * 255, b0 = L(blk, x, y, z) / 15 * 255, t = b.t[0];
          const u0 = tileUV(t, 0), u1 = tileUV(t, 1), v0 = tileV(t, 0), v1 = tileV(t, 1);
          const Pb = pack(s0, b0, 235, 0), Pt = pack(s0, b0, 255, 3);
          const q = (ax, az, bx, bz) => { mb.quad([[x+ax,y,z+az],[x+bx,y,z+bz],[x+bx,y+1,z+bz],[x+ax,y+1,z+az]], [u0,u1,u1,u0], [v1,v1,v0,v0], [Pb,Pb,Pt,Pt], false); mb.quad([[x+bx,y,z+bz],[x+ax,y,z+az],[x+ax,y+1,z+az],[x+bx,y+1,z+bz]], [u0,u1,u1,u0], [v1,v1,v0,v0], [Pb,Pb,Pt,Pt], false); };
          q(0.12, 0.12, 0.88, 0.88); q(0.88, 0.12, 0.12, 0.88);
        } else if (sh === SH.TORCH) {
          const m = meta[base + y], ox = [0,-1,1,0,0][m], oz = [0,0,0,-1,1][m];
          const cxx = x + 0.5 + ox * 0.36, czz = z + 0.5 + oz * 0.36, yb = y + (m ? 0.18 : 0), hw = 1 / 16, hgt = 10 / 16;
          const s0 = L(sky, x, y, z) / 15 * 255, b0 = 255, t = b.t[0];
          const ua = tileUV(t, 7 / 16), ub = tileUV(t, 9 / 16), va = tileV(t, 6 / 16), vb = tileV(t, 1);
          const P1 = pack(s0, b0, 255, 0);
          const X0 = cxx - hw, X1 = cxx + hw, Z0 = czz - hw, Z1 = czz + hw, Y0 = yb, Y1 = yb + hgt;
          mb.quad([[X1,Y0,Z1],[X1,Y0,Z0],[X1,Y1,Z0],[X1,Y1,Z1]], [ua,ub,ub,ua], [vb,vb,va,va], [P1,P1,P1,P1], false);
          mb.quad([[X0,Y0,Z0],[X0,Y0,Z1],[X0,Y1,Z1],[X0,Y1,Z0]], [ua,ub,ub,ua], [vb,vb,va,va], [P1,P1,P1,P1], false);
          mb.quad([[X0,Y0,Z1],[X1,Y0,Z1],[X1,Y1,Z1],[X0,Y1,Z1]], [ua,ub,ub,ua], [vb,vb,va,va], [P1,P1,P1,P1], false);
          mb.quad([[X1,Y0,Z0],[X0,Y0,Z0],[X0,Y1,Z0],[X1,Y1,Z0]], [ua,ub,ub,ua], [vb,vb,va,va], [P1,P1,P1,P1], false);
          const ut = tileUV(t, 7 / 16), ut2 = tileUV(t, 9 / 16), vt = tileV(t, 6 / 16), vt2 = tileV(t, 8 / 16);
          mb.quad([[X0,Y1,Z1],[X1,Y1,Z1],[X1,Y1,Z0],[X0,Y1,Z0]], [ut,ut2,ut2,ut], [vt2,vt2,vt,vt], [P1,P1,P1,P1], false);
        }
      }
    }
    return {o: mb.take(), on: mb.n, wt: mw.take(), wn: mw.n};
  }
  buildChunk(cx, cz) {
    const gl = this.gl, k = cx * this.w.ccz + cz, m = this.meshChunk(cx, cz);
    let c = this.chunks[k];
    if (!c) c = this.chunks[k] = {vb: gl.createBuffer(), wb: gl.createBuffer(), n: 0, wn: 0, cx, cz};
    gl.bindBuffer(gl.ARRAY_BUFFER, c.vb); gl.bufferData(gl.ARRAY_BUFFER, m.o, gl.STATIC_DRAW); c.n = m.on;
    gl.bindBuffer(gl.ARRAY_BUFFER, c.wb); gl.bufferData(gl.ARRAY_BUFFER, m.wt, gl.STATIC_DRAW); c.wn = m.wn;
  }
  async buildAll(progress) {
    const w = this.w; let done = 0, total = w.ccx * w.ccz, t0 = performance.now();
    for (let cx = 0; cx < w.ccx; cx++) for (let cz = 0; cz < w.ccz; cz++) {
      this.buildChunk(cx, cz); done++;
      if (performance.now() - t0 > 30) { t0 = performance.now(); if (progress) progress(done / total); await new Promise(r => setTimeout(r, 0)); }
    }
    w.dirty.clear(); w.urgent.clear();
  }
  processDirty(budgetMs) {
    const w = this.w; if (!w.dirty.size) return;
    for (const k of w.urgent) { this.buildChunk((k / w.ccz) | 0, k % w.ccz); w.dirty.delete(k); } w.urgent.clear();
    const t0 = performance.now();
    for (const k of w.dirty) { this.buildChunk((k / w.ccz) | 0, k % w.ccz); w.dirty.delete(k); if (performance.now() - t0 > budgetMs) break; }
  }
  /* ---------------- sky colours ---------------- */
  skyParams(dayTime) {
    const a = dayTime / 24000 * Math.PI * 2, sx = Math.cos(a), sy = Math.sin(a);
    const sun = [sx, sy, 0.28], l = Math.hypot(...sun); sun[0] /= l; sun[1] /= l; sun[2] /= l;
    const dayF = Math.max(0, Math.min(1, (sun[1] + 0.12) / 0.4)), dusk = Math.max(0, 1 - Math.abs(sun[1]) / 0.3) * (sun[1] > -0.3 ? 1 : 0);
    const mixc = (a, b, t) => [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t];
    let zen = mixc([0.012, 0.018, 0.06], [0.26, 0.50, 0.93], dayF), hor = mixc([0.04, 0.06, 0.14], [0.72, 0.85, 1.0], dayF);
    hor = mixc(hor, [1.0, 0.62, 0.38], dusk * 0.75); zen = mixc(zen, [0.35, 0.38, 0.62], dusk * 0.35);
    const tint = mixc(mixc([0.50, 0.62, 1.0], [1, 1, 1], dayF), [1.0, 0.8, 0.68], dusk * 0.6);
    return {sun, moon: [-sun[0], -sun[1], -sun[2]], zen, hor, tint, dayF, dusk, night: 1 - dayF, light: 0.17 + 0.83 * dayF, cloudL: 0.25 + 0.75 * dayF};
  }
  /* ---------------- frame ---------------- */
  frustum(vp) {
    const p = []; const r = i => [vp[i], vp[4 + i], vp[8 + i], vp[12 + i]];
    const r0 = r(0), r1 = r(1), r2 = r(2), r3 = r(3);
    for (const [a, s] of [[r0, 1], [r0, -1], [r1, 1], [r1, -1], [r2, 1], [r2, -1]]) { const q = [r3[0] + s * a[0], r3[1] + s * a[1], r3[2] + s * a[2], r3[3] + s * a[3]]; const l = Math.hypot(q[0], q[1], q[2]); p.push(q.map(v => v / l)); }
    return p;
  }
  render(fr, drawEntities) {
    const gl = this.gl, w = this.w, cam = fr.cam; this.resize();
    const sp = this.skyParams(fr.dayTime); this.sp = sp;
    const aspect = this.canvas.width / this.canvas.height;
    const cyaw = Math.cos(cam.yaw), syaw = Math.sin(cam.yaw), cp = Math.cos(cam.pitch), spch = Math.sin(cam.pitch);
    const f = [-syaw * cp, spch, -cyaw * cp], r = [cyaw, 0, -syaw], u = [r[1] * f[2] - r[2] * f[1], r[2] * f[0] - r[0] * f[2], r[0] * f[1] - r[1] * f[0]];
    const eye = [cam.x, cam.y, cam.z];
    const proj = M4.persp(cam.fov, aspect, 0.06, 700), view = M4.view(eye, f, r, u), vp = M4.mul(proj, view); this.vp = vp;
    let fog = sp.hor, fogR = this.fogR, dayMul = sp.light;
    if (fr.under === 'water') { fog = [0.06 * sp.light + 0.02, 0.2 * sp.light + 0.03, 0.42 * sp.light + 0.05]; fogR = [1, 26]; }
    else if (fr.under === 'lava') { fog = [0.8, 0.28, 0.04]; fogR = [0.2, 3]; }
    gl.clearColor(fog[0], fog[1], fog[2], 1); gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT);
    // sky
    gl.disable(gl.DEPTH_TEST); gl.disable(gl.CULL_FACE); gl.disable(gl.BLEND);
    let p = this.pSky; gl.useProgram(p); const t = Math.tan(cam.fov / 2);
    gl.bindBuffer(gl.ARRAY_BUFFER, this.skyVB); gl.enableVertexAttribArray(0); gl.vertexAttribPointer(0, 2, gl.FLOAT, false, 0, 0);
    const U = p.u, v3 = (n, a) => gl.uniform3f(U[n], a[0], a[1], a[2]);
    v3('uF', f); gl.uniform3f(U.uR, r[0] * t * aspect, r[1] * t * aspect, r[2] * t * aspect); gl.uniform3f(U.uU, u[0] * t, u[1] * t, u[2] * t);
    v3('uSun', sp.sun); v3('uMoon', sp.moon); v3('uZen', fr.under ? fog : sp.zen); v3('uHor', fr.under ? fog : sp.hor); v3('uCam', eye);
    gl.uniform1f(U.uDusk, sp.dusk); gl.uniform1f(U.uNight, sp.night); gl.uniform1f(U.uStars, Math.max(0, sp.night - 0.25) * (fr.under ? 0 : 1)); gl.uniform1f(U.uTime, fr.time);
    gl.uniform1f(U.uCloudY, 70); gl.uniform1f(U.uCloudL, sp.cloudL); gl.uniform1f(U.uDayF, sp.dayF);
    gl.drawArrays(gl.TRIANGLES, 0, 3); gl.disableVertexAttribArray(0);
    // world
    gl.enable(gl.DEPTH_TEST); gl.enable(gl.CULL_FACE); gl.cullFace(gl.BACK); gl.depthFunc(gl.LEQUAL);
    p = this.pWorld; gl.useProgram(p); const W = p.u;
    gl.activeTexture(gl.TEXTURE0); gl.bindTexture(gl.TEXTURE_2D, this.tex); gl.uniform1i(W.uTex, 0);
    gl.uniformMatrix4fv(W.uVP, false, vp); gl.uniform1f(W.uTime, fr.time); gl.uniform3f(W.uCam, eye[0], eye[1], eye[2]);
    gl.uniform1f(W.uDay, dayMul); gl.uniform3f(W.uSkyTint, sp.tint[0], sp.tint[1], sp.tint[2]); gl.uniform3f(W.uFog, fog[0], fog[1], fog[2]); gl.uniform2f(W.uFogR, fogR[0], fogR[1]);
    gl.uniform1f(W.uPass, 0);
    for (let i = 0; i < 3; i++) gl.enableVertexAttribArray(i);
    const bindV = vb => { gl.bindBuffer(gl.ARRAY_BUFFER, vb); gl.vertexAttribPointer(0, 3, gl.FLOAT, false, 24, 0); gl.vertexAttribPointer(1, 2, gl.FLOAT, false, 24, 12); gl.vertexAttribPointer(2, 4, gl.UNSIGNED_BYTE, true, 24, 20); };
    const planes = this.frustum(vp), vis = [], maxD = this.renderDist * 16;
    for (const c of this.chunks) {
      if (!c || (c.n === 0 && c.wn === 0)) continue;
      const mx = c.cx * 16, mz = c.cz * 16; const dx = mx + 8 - eye[0], dz = mz + 8 - eye[2]; if (dx * dx + dz * dz > (maxD + 12) * (maxD + 12)) continue;
      let ok = true;
      for (const q of planes) { const px = q[0] > 0 ? mx + 16 : mx, py = q[1] > 0 ? w.ny : 0, pz = q[2] > 0 ? mz + 16 : mz; if (q[0] * px + q[1] * py + q[2] * pz + q[3] < 0) { ok = false; break; } }
      if (ok) { c.d = dx * dx + dz * dz; vis.push(c); }
    }
    let tris = 0;
    for (const c of vis) if (c.n) { bindV(c.vb); gl.drawArrays(gl.TRIANGLES, 0, c.n); tris += c.n / 3; }
    // crack overlay
    if (fr.crack) {
      const key = fr.crack.x + ',' + fr.crack.y + ',' + fr.crack.z + ',' + fr.crack.stage;
      if (key !== this.crackKey) { this.crackKey = key; const mb = new MeshBuf(), s = 0.003; const tile = T['crack' + fr.crack.stage]; const P = pack(255, 0, 255, 0);
        for (let ff = 0; ff < 6; ff++) { const F = FACES[ff]; const pp = F.c.map(c => [fr.crack.x - s + c[0] * (1 + 2 * s), fr.crack.y - s + c[1] * (1 + 2 * s), fr.crack.z - s + c[2] * (1 + 2 * s)]); mb.quad(pp, FUV.map(a => tileUV(tile, a[0])), FUV.map(a => tileV(tile, a[1])), [P,P,P,P], false); }
        gl.bindBuffer(gl.ARRAY_BUFFER, this.crackVB); gl.bufferData(gl.ARRAY_BUFFER, mb.take(), gl.DYNAMIC_DRAW); this.crackN = mb.n; }
      bindV(this.crackVB); gl.drawArrays(gl.TRIANGLES, 0, this.crackN);
    }
    for (let i = 0; i < 3; i++) gl.disableVertexAttribArray(i);
    // entities + outline
    p = this.pEnt; gl.useProgram(p); this.ent = p; const E = p.u;
    gl.uniformMatrix4fv(E.uVP, false, vp); gl.uniform3f(E.uCam, eye[0], eye[1], eye[2]); gl.uniform3f(E.uFog, fog[0], fog[1], fog[2]); gl.uniform2f(E.uFogR, fogR[0], fogR[1]);
    gl.enableVertexAttribArray(0); gl.enableVertexAttribArray(1);
    gl.bindBuffer(gl.ARRAY_BUFFER, this.cubeVB); gl.vertexAttribPointer(0, 3, gl.FLOAT, false, 24, 0); gl.vertexAttribPointer(1, 3, gl.FLOAT, false, 24, 12);
    gl.uniform1f(E.uFlat, 0); gl.uniform1f(E.uAlpha, 1); gl.uniform4f(E.uFlash, 0, 0, 0, 0);
    this.lightMul = dayMul; this.skyTint = sp.tint;
    if (drawEntities) drawEntities(this);
    if (fr.sel) {
      gl.disable(gl.CULL_FACE); gl.uniform1f(E.uFlat, 1); gl.uniform3f(E.uColor, 0, 0, 0); gl.uniform3f(E.uLight, 1, 1, 1); gl.uniform1f(E.uAlpha, 0.85);
      gl.bindBuffer(gl.ARRAY_BUFFER, this.edgeVB); gl.vertexAttribPointer(0, 3, gl.FLOAT, false, 24, 0); gl.vertexAttribPointer(1, 3, gl.FLOAT, false, 24, 12);
      gl.uniformMatrix4fv(E.uM, false, M4.mul(M4.trans(fr.sel.x + 0.5, fr.sel.y + fr.sel.h / 2, fr.sel.z + 0.5), M4.scale(1.004, fr.sel.h * 1.004, 1.004)));
      gl.drawArrays(gl.LINES, 0, 24); gl.enable(gl.CULL_FACE);
    }
    gl.disableVertexAttribArray(1); gl.disableVertexAttribArray(0);
    // water (back to front)
    gl.enable(gl.BLEND); gl.blendFunc(gl.SRC_ALPHA, gl.ONE_MINUS_SRC_ALPHA); gl.depthMask(false);
    p = this.pWorld; gl.useProgram(p); gl.uniform1f(p.u.uPass, 1);
    for (let i = 0; i < 3; i++) gl.enableVertexAttribArray(i);
    vis.sort((a, b) => b.d - a.d);
    if (fr.under === 'water') gl.disable(gl.CULL_FACE);
    bindV(this.ringVB); gl.drawArrays(gl.TRIANGLES, 0, this.ringN);
    for (const c of vis) if (c.wn) { bindV(c.wb); gl.drawArrays(gl.TRIANGLES, 0, c.wn); tris += c.wn / 3; }
    gl.depthMask(true); gl.disable(gl.BLEND); gl.enable(gl.CULL_FACE);
    for (let i = 0; i < 3; i++) gl.disableVertexAttribArray(i);
    this.stats.tris = tris | 0; this.stats.chunks = vis.length;
  }
  /* draw one box with the entity program. colour rgb 0..1, light rgb multiplier */
  box(model, color, light, flash, alpha) {
    const gl = this.gl, E = this.ent.u;
    gl.uniformMatrix4fv(E.uM, false, model); gl.uniform3f(E.uColor, color[0], color[1], color[2]); gl.uniform3f(E.uLight, light[0], light[1], light[2]);
    gl.uniform4f(E.uFlash, flash ? flash[0] : 0, flash ? flash[1] : 0, flash ? flash[2] : 0, flash ? flash[3] : 0); gl.uniform1f(E.uAlpha, alpha === undefined ? 1 : alpha);
    gl.drawArrays(gl.TRIANGLES, 0, 36);
  }
  /* brightness an entity should have at a world position */
  lightAt(x, y, z) {
    const w = this.w, ix = Math.floor(x), iy = Math.floor(y + 0.5), iz = Math.floor(z);
    const s = Math.pow(w.skyAt(ix, iy, iz) / 15, 1.55) * this.lightMul, b = Math.pow(w.blkAt(ix, iy, iz) / 15, 1.9), t = this.skyTint;
    return [Math.max(t[0] * s, 1.18 * b) + 0.03, Math.max(t[1] * s, 0.9 * b) + 0.03, Math.max(t[2] * s, 0.62 * b) + 0.03];
  }
}

/* ---- 06_entities.js ---- */
'use strict';
/* ================= MineKaggle :: inventory, player, mobs, drops, TNT, particles ================= */
const maxStack = id => (toolInfo(id) ? 1 : 64);
class Inventory {
  constructor() { this.slots = new Array(36).fill(null); this.sel = 0; }
  held() { const s = this.slots[this.sel]; return s ? s.id : 0; }
  heldStack() { return this.slots[this.sel]; }
  add(id, n, d) { // returns leftover count
    const ms = maxStack(id);
    if (ms > 1) for (const s of this.slots) if (s && s.id === id && s.n < ms && n > 0) { const t = Math.min(ms - s.n, n); s.n += t; n -= t; }
    for (let i = 0; i < 36 && n > 0; i++) if (!this.slots[i]) { const t = Math.min(ms, n); this.slots[i] = {id, n: t, d: d !== undefined ? d : (toolInfo(id) ? toolInfo(id).dur : 0)}; n -= t; }
    return n;
  }
  count(id) { let c = 0; for (const s of this.slots) if (s && s.id === id) c += s.n; return c; }
  remove(id, n) { for (let i = 35; i >= 0 && n > 0; i--) { const s = this.slots[i]; if (s && s.id === id) { const t = Math.min(s.n, n); s.n -= t; n -= t; if (!s.n) this.slots[i] = null; } } return n === 0; }
  useSelected(n) { const s = this.slots[this.sel]; if (!s) return; s.n -= n || 1; if (s.n <= 0) this.slots[this.sel] = null; }
  damageTool(amount) { const s = this.slots[this.sel]; if (!s || !toolInfo(s.id)) return false; s.d -= amount || 1; if (s.d <= 0) { this.slots[this.sel] = null; return true; } return false; }
  toJSON() { return this.slots.map(s => s ? [s.id, s.n, s.d] : 0); }
  load(a) { this.slots = a.map(s => s ? {id: s[0], n: s[1], d: s[2]} : null); while (this.slots.length < 36) this.slots.push(null); }
}

function stepBody(e, dt, w) {
  e.onGround = false; e.hitX = false; e.hitZ = false;
  const steps = Math.max(1, Math.ceil(Math.max(Math.abs(e.vx), Math.abs(e.vy), Math.abs(e.vz)) * dt / 0.35)), sd = dt / steps;
  for (let s = 0; s < steps; s++) {
    if (w.collideAxis(e, 'x', e.vx * sd)) { e.vx = 0; e.hitX = true; }
    if (w.collideAxis(e, 'z', e.vz * sd)) { e.vz = 0; e.hitZ = true; }
    if (w.collideAxis(e, 'y', e.vy * sd)) e.vy = 0;
  }
}

class Player {
  constructor(w) {
    this.w = w; this.x = 0; this.y = 0; this.z = 0; this.vx = 0; this.vy = 0; this.vz = 0; this.yaw = 0; this.pitch = 0;
    this.hw = 0.3; this.h = 1.8; this.onGround = false; this.flying = false; this.creative = false; this.sneak = false; this.sprint = false;
    this.health = 20; this.food = 20; this.sat = 5; this.exh = 0; this.air = 15; this.fall = 0; this.dead = false; this.hurtT = 0; this.invuln = 0; this.regen = 0; this.starve = 0;
    this.spawn = [0, 0, 0]; this.walkT = 0; this.bob = 0; this.drownT = 0; this.lavaT = 0; this.stepT = 0;
  }
  eye() { return this.y + (this.sneak ? 1.27 : 1.62); }
  teleport(p) { this.x = p[0]; this.y = p[1]; this.z = p[2]; this.vx = this.vy = this.vz = 0; this.fall = 0; }
  supported(x, z) { const r = this.hw * 0.9; for (const dx of [-r, r]) for (const dz of [-r, r]) if (this.w.solid(Math.floor(x + dx), Math.floor(this.y - 0.05), Math.floor(z + dz))) return true; return false; }
  update(dt, k) {
    const w = this.w; if (this.dead) return;
    this.hurtT = Math.max(0, this.hurtT - dt); this.invuln = Math.max(0, this.invuln - dt);
    const inWater = w.inLiquid(this, 'water'), inLava = w.inLiquid(this, 'lava'); this.inWater = inWater;
    this.sneak = !!k.sneak && !this.flying;
    const fwd = (k.f ? 1 : 0) - (k.b ? 1 : 0), side = (k.r ? 1 : 0) - (k.l ? 1 : 0);
    this.sprint = !!k.sprint && fwd > 0 && (this.food > 6 || this.creative) && !this.sneak;
    let speed = this.sneak ? 1.35 : this.sprint ? 5.9 : 4.3;
    if (this.flying) speed = this.sprint ? 21 : 10.5;
    else if (inWater) speed *= 0.55; else if (inLava) speed *= 0.35;
    let wx = -Math.sin(this.yaw) * fwd + Math.cos(this.yaw) * side, wz = -Math.cos(this.yaw) * fwd - Math.sin(this.yaw) * side;
    const wl = Math.hypot(wx, wz); if (wl > 0) { wx /= wl; wz /= wl; }
    const acc = this.flying ? 18 : this.onGround ? 14 : 4.5, a = Math.min(1, acc * dt);
    this.vx += (wx * speed - this.vx) * a; this.vz += (wz * speed - this.vz) * a;
    if (this.flying) { const ty = (k.jump ? 1 : 0) - (k.sneak ? 1 : 0); this.vy += (ty * (this.sprint ? 14 : 8.5) - this.vy) * Math.min(1, 10 * dt); }
    else if (inWater || inLava) { this.vy -= (inLava ? 6 : 9) * dt; this.vy *= (1 - Math.min(1, 3.2 * dt)); if (k.jump) this.vy += (inLava ? 14 : 20) * dt; this.vy = Math.max(-5, Math.min(this.vy, inLava ? 2.5 : 3.5)); this.fall = 0; }
    else { this.vy -= 28 * dt; if (this.vy < -55) this.vy = -55; if (k.jump && this.onGround) { this.vy = 8.4; this.exhaust(this.sprint ? 0.2 : 0.05); G.sfx && G.sfx('jump', 0.3); } }
    const ox = this.x, oz = this.z, wasGround = this.onGround;
    stepBody(this, dt, w);
    if (this.sneak && wasGround && !this.supported(this.x, this.z)) { if (!this.supported(this.x, oz)) { this.x = ox; this.vx = 0; } if (!this.supported(this.x, this.z)) { this.z = oz; this.vz = 0; } }
    // fall damage
    if (!this.onGround && this.vy < 0 && !this.flying) this.fall += -this.vy * dt;
    if (this.onGround) { if (this.fall > 3.2 && !this.creative && !inWater) { const d = Math.floor(this.fall - 3); this.hurt(d, null, 'fall'); G.sfx && G.sfx('hurt', 0.5); } this.fall = 0; }
    if (this.flying && this.onGround && !k.jump) this.flying = false;
    // walking bob + footsteps
    const sp = Math.hypot(this.vx, this.vz);
    if (this.onGround && sp > 0.5) { this.walkT += sp * dt * 1.55; this.stepT += sp * dt; if (this.stepT > 2.1) { this.stepT = 0; const id = w.get(Math.floor(this.x), Math.floor(this.y - 0.2), Math.floor(this.z)); G.sfx && G.sfx('step_' + (BL[id] ? BL[id].snd : 'stone'), 0.18); } if (!this.creative) this.exhaust(sp * dt * (this.sprint ? 0.1 : 0.0)); }
    this.bob += ((this.onGround && sp > 0.5 ? 1 : 0) - this.bob) * Math.min(1, 6 * dt);
    if (this.creative) { this.health = 20; this.food = 20; this.air = 15; return; }
    // lava
    if (inLava) { this.lavaT += dt; if (this.lavaT > 0.5) { this.lavaT = 0; this.hurt(4, null, 'lava'); } }
    // drowning
    const head = w.get(Math.floor(this.x), Math.floor(this.eye()), Math.floor(this.z));
    if (isWater(head)) { this.air -= dt; if (this.air <= 0) { this.drownT += dt; if (this.drownT > 1) { this.drownT = 0; this.hurt(2, null, 'drown'); } } } else { this.air = Math.min(15, this.air + dt * 6); this.drownT = 0; }
    // cactus
    const cx = Math.floor(this.x), cz = Math.floor(this.z), cy = Math.floor(this.y + 0.5);
    for (const [dx, dz] of [[0,0],[1,0],[-1,0],[0,1],[0,-1]]) if (w.get(cx + dx, cy, cz + dz) === B.CACTUS && Math.abs(this.x - (cx + dx + 0.5)) < 0.9 && Math.abs(this.z - (cz + dz + 0.5)) < 0.9) { if (this.invuln <= 0) this.hurt(1, null, 'cactus'); }
    // hunger
    if (this.exh >= 4) { this.exh -= 4; if (this.sat > 0) this.sat = Math.max(0, this.sat - 1); else this.food = Math.max(0, this.food - 1); }
    if (this.food >= 18 && this.health < 20) { this.regen += dt; if (this.regen >= 3.5) { this.regen = 0; this.health = Math.min(20, this.health + 1); this.exhaust(0.6); } }
    else if (this.food <= 0) { this.starve += dt; if (this.starve >= 4) { this.starve = 0; if (this.health > 1) this.hurt(1, null, 'hunger'); } } else this.regen = 0;
  }
  exhaust(v) { if (!this.creative) this.exh += v; }
  hurt(dmg, from, why) {
    if (this.creative || this.dead || dmg <= 0) return;
    if (this.invuln > 0 && why !== 'fall') return;
    this.health -= dmg; this.hurtT = 0.45; this.invuln = 0.5; G.sfx && G.sfx('hurt', 0.6);
    if (from) { const dx = this.x - from[0], dz = this.z - from[2], l = Math.hypot(dx, dz) || 1; this.vx += dx / l * 6; this.vz += dz / l * 6; this.vy = Math.max(this.vy, 4.5); }
    if (this.health <= 0) { this.health = 0; this.dead = true; G.onDeath && G.onDeath(why); }
  }
  eat(food) { this.food = Math.min(20, this.food + food); this.sat = Math.min(this.food, this.sat + food * 0.6); }
}

/* ---------------- mobs ---------------- */
const MOB = {
  zombie: {hw: 0.3, h: 1.8, hp: 20, speed: 2.5, hostile: true, name: '僵尸'},
  creeper: {hw: 0.3, h: 1.7, hp: 20, speed: 2.4, hostile: true, name: '苦力怕'},
  pig: {hw: 0.42, h: 0.9, hp: 10, speed: 1.7, hostile: false, name: '猪'}
};
const C3 = (r, g, b) => [r / 255, g / 255, b / 255];
const MOB_PARTS = {
  zombie: [
    {p: [0, 1.5, 0], s: [.5, .5, .5], o: [0, .25, 0], c: C3(96, 148, 80), a: 'head'},
    {p: [-.13, 1.58, .252], s: [.1, .07, .02], o: [0, 0, 0], c: C3(20, 20, 40), a: 'head'}, {p: [.13, 1.58, .252], s: [.1, .07, .02], o: [0, 0, 0], c: C3(20, 20, 40), a: 'head'},
    {p: [0, 1.125, 0], s: [.5, .75, .26], o: [0, 0, 0], c: C3(52, 96, 160), a: ''},
    {p: [-.375, 1.45, 0], s: [.25, .75, .25], o: [0, -.33, 0], c: C3(96, 148, 80), a: 'armFwd'}, {p: [.375, 1.45, 0], s: [.25, .75, .25], o: [0, -.33, 0], c: C3(96, 148, 80), a: 'armFwd'},
    {p: [-.125, .75, 0], s: [.25, .75, .25], o: [0, -.375, 0], c: C3(62, 56, 130), a: 'legA'}, {p: [.125, .75, 0], s: [.25, .75, .25], o: [0, -.375, 0], c: C3(62, 56, 130), a: 'legB'}
  ],
  creeper: [
    {p: [0, 1.125, 0], s: [.5, .5, .5], o: [0, .25, 0], c: C3(88, 190, 76), a: 'head'},
    {p: [-.13, 1.42, .252], s: [.12, .12, .02], o: [0, 0, 0], c: C3(10, 20, 10), a: 'head'}, {p: [.13, 1.42, .252], s: [.12, .12, .02], o: [0, 0, 0], c: C3(10, 20, 10), a: 'head'},
    {p: [0, 1.28, .252], s: [.1, .2, .02], o: [0, -.1, 0], c: C3(10, 20, 10), a: 'head'},
    {p: [0, .75, 0], s: [.5, .75, .28], o: [0, 0, 0], c: C3(70, 160, 62), a: ''},
    {p: [-.15, .375, .2], s: [.24, .375, .24], o: [0, -.19, 0], c: C3(60, 140, 56), a: 'legA'}, {p: [.15, .375, .2], s: [.24, .375, .24], o: [0, -.19, 0], c: C3(60, 140, 56), a: 'legB'},
    {p: [-.15, .375, -.2], s: [.24, .375, .24], o: [0, -.19, 0], c: C3(60, 140, 56), a: 'legB'}, {p: [.15, .375, -.2], s: [.24, .375, .24], o: [0, -.19, 0], c: C3(60, 140, 56), a: 'legA'}
  ],
  pig: [
    {p: [0, .62, .5], s: [.45, .42, .42], o: [0, 0, 0], c: C3(240, 160, 168), a: 'head'},
    {p: [0, .55, .73], s: [.22, .17, .08], o: [0, 0, 0], c: C3(220, 120, 130), a: 'head'},
    {p: [-.1, .66, .711], s: [.05, .05, .02], o: [0, 0, 0], c: C3(30, 20, 30), a: 'head'}, {p: [.1, .66, .711], s: [.05, .05, .02], o: [0, 0, 0], c: C3(30, 20, 30), a: 'head'},
    {p: [0, .55, 0], s: [.56, .48, .9], o: [0, 0, 0], c: C3(236, 150, 158), a: ''},
    {p: [-.19, .3, .3], s: [.2, .3, .2], o: [0, -.15, 0], c: C3(226, 140, 148), a: 'legA'}, {p: [.19, .3, .3], s: [.2, .3, .2], o: [0, -.15, 0], c: C3(226, 140, 148), a: 'legB'},
    {p: [-.19, .3, -.3], s: [.2, .3, .2], o: [0, -.15, 0], c: C3(226, 140, 148), a: 'legB'}, {p: [.19, .3, -.3], s: [.2, .3, .2], o: [0, -.15, 0], c: C3(226, 140, 148), a: 'legA'}
  ]
};

class Mob {
  constructor(type, x, y, z) {
    const d = MOB[type]; this.type = type; this.d = d; this.x = x; this.y = y; this.z = z; this.vx = this.vy = this.vz = 0; this.yaw = Math.random() * 6.28;
    this.hw = d.hw; this.h = d.h; this.hp = d.hp; this.onGround = false; this.t = Math.random() * 10; this.flash = 0; this.atk = 0; this.fuse = -1; this.walk = 0; this.wanderT = 0; this.wdx = 0; this.wdz = 0; this.dead = false; this.deadT = 0; this.age = 0; this.panic = 0; this.burnT = 0; this.stuck = 0;
  }
  hurt(dmg, from, kb) {
    if (this.dead) return; this.hp -= dmg; this.flash = 0.35; this.panic = 4;
    if (from) { const dx = this.x - from[0], dz = this.z - from[2], l = Math.hypot(dx, dz) || 1; this.vx += dx / l * (kb || 7); this.vz += dz / l * (kb || 7); this.vy = 5; }
    G.sfx && G.sfx(this.type === 'pig' ? 'pig' : 'mobhurt', 0.5);
    if (this.hp <= 0) this.die();
  }
  die() {
    this.dead = true; this.deadT = 0.5;
    const ctx = G, rnd = Math.random;
    if (this.type === 'zombie') { if (rnd() < 0.7) G.dropItem(this.x, this.y + 0.5, this.z, I.ROTTEN, 1 + (rnd() * 2 | 0)); }
    else if (this.type === 'creeper') { if (rnd() < 0.8) G.dropItem(this.x, this.y + 0.5, this.z, I.GUNPOWDER, 1 + (rnd() * 2 | 0)); }
    else G.dropItem(this.x, this.y + 0.5, this.z, I.RAW_PORK, 1 + (rnd() * 3 | 0));
    for (let i = 0; i < 10; i++) G.particle(this.x, this.y + 0.8, this.z, this.type === 'pig' ? [0.9, 0.55, 0.6] : [0.5, 0.7, 0.4], 0.6);
  }
  update(dt) {
    const w = G.world, p = G.player; this.t += dt; this.age += dt; this.flash = Math.max(0, this.flash - dt); this.atk = Math.max(0, this.atk - dt);
    if (this.dead) { this.deadT -= dt; return; }
    const dx = p.x - this.x, dz = p.z - this.z, dist = Math.hypot(dx, dz), dy = p.y - this.y;
    let hx = 0, hz = 0, speed = this.d.speed;
    const inW = w.inLiquid(this, 'water');
    if (this.d.hostile) {
      const chase = !p.creative && !p.dead && dist < 28 && Math.abs(dy) < 14;
      if (chase) { hx = dx / (dist || 1); hz = dz / (dist || 1); this.yaw = Math.atan2(hx, hz); }
      else { this.wanderT -= dt; if (this.wanderT <= 0) { this.wanderT = 2 + Math.random() * 3; const a = Math.random() * 6.28, m = Math.random() < 0.4; this.wdx = m ? Math.cos(a) : 0; this.wdz = m ? Math.sin(a) : 0; } hx = this.wdx * 0.5; hz = this.wdz * 0.5; if (hx || hz) this.yaw = Math.atan2(hx, hz); }
      if (this.type === 'zombie') {
        if (chase && dist < 1.1 && Math.abs(dy) < 1.6 && this.atk <= 0) { this.atk = 1.0; p.hurt(3, [this.x, this.y, this.z]); }
        const day = G.dayF > 0.6 && w.skyAt(Math.floor(this.x), Math.floor(this.y + 1), Math.floor(this.z)) >= 15;
        if (day && !inW) { this.burnT += dt; if (this.burnT > 1) { this.burnT = 0; this.hurt(2, null); G.particle(this.x, this.y + 1.5, this.z, [1, 0.5, 0.1], 0.5); } }
      } else {
        if (chase && dist < 3.0 && this.fuse < 0) { this.fuse = 1.5; G.sfx && G.sfx('fuse', 0.6); }
        if (this.fuse >= 0) { hx = hz = 0; this.fuse -= dt; if (dist > 6.5) this.fuse = -1; else if (this.fuse <= 0) { this.dead = true; this.deadT = 0; G.explode(this.x, this.y + 0.8, this.z, 3.2, true); return; } }
      }
    } else {
      this.panic = Math.max(0, this.panic - dt); this.wanderT -= dt;
      if (this.wanderT <= 0) { this.wanderT = 2 + Math.random() * 4; const a = Math.random() * 6.28, m = Math.random() < 0.6; this.wdx = m ? Math.cos(a) : 0; this.wdz = m ? Math.sin(a) : 0; }
      hx = this.wdx; hz = this.wdz; if (this.panic > 0) { hx = -dx / (dist || 1); hz = -dz / (dist || 1); speed *= 1.8; }
      if (hx || hz) this.yaw = Math.atan2(hx, hz);
    }
    const a = Math.min(1, 9 * dt); this.vx += (hx * speed - this.vx) * a; this.vz += (hz * speed - this.vz) * a;
    if (inW) { this.vy += (2.5 - this.vy) * Math.min(1, 4 * dt); } else { this.vy -= 28 * dt; if (this.vy < -50) this.vy = -50; }
    stepBody(this, dt, w);
    if ((this.hitX || this.hitZ) && this.onGround && (hx || hz)) this.vy = 8.0;
    if (this.onGround && (hx || hz)) {
      // do not walk off high cliffs: look ahead
      const ax = Math.floor(this.x + hx * 0.9), az = Math.floor(this.z + hz * 0.9); let drop = 0;
      while (drop < 4 && !w.solid(ax, Math.floor(this.y) - 1 - drop, az) && !isLiquid(w.get(ax, Math.floor(this.y) - 1 - drop, az))) drop++;
      if (drop >= 4 && !this.d.hostile) { this.wdx = -this.wdx; this.wdz = -this.wdz; this.vx *= -0.2; this.vz *= -0.2; }
    }
    this.walk += Math.hypot(this.vx, this.vz) * dt * 3.2;
    if (w.inLiquid(this, 'lava')) { this.burnT += dt * 2; if (this.burnT > 1) { this.burnT = 0; this.hurt(4, null); } }
    if (this.y < -5) this.hp = 0, this.die();
  }
  draw(r) {
    const parts = MOB_PARTS[this.type], lt = r.lightAt(this.x, this.y + 0.5, this.z);
    const sw = Math.sin(this.walk) * Math.min(1, Math.hypot(this.vx, this.vz) / 2) * 0.9;
    let flash = this.flash > 0 ? [1, 0.1, 0.1, 0.55] : null;
    if (this.fuse >= 0) { const f = Math.sin(this.fuse * 28) > 0 ? 0.65 : 0; flash = [1, 1, 1, f]; }
    const base = M4.mul(M4.trans(this.x, this.y, this.z), M4.mul(M4.rotY(this.yaw), this.dead ? M4.mul(M4.trans(0, 0, 0), M4.rotZ(Math.min(1.57, (0.5 - this.deadT) * 3.14))) : M4.id()));
    const swell = this.fuse >= 0 ? 1 + (1.5 - this.fuse) * 0.12 : 1;
    for (const q of parts) {
      let ang = 0;
      if (q.a === 'legA') ang = sw; else if (q.a === 'legB') ang = -sw; else if (q.a === 'armFwd') ang = -1.45 + Math.sin(this.t * 2) * 0.05 + sw * 0.2;
      let m = M4.mul(base, M4.trans(q.p[0], q.p[1], q.p[2]));
      if (q.a === 'head') m = M4.mul(m, M4.mul(M4.rotY(Math.sin(this.t * 0.9) * 0.25 * (Math.hypot(this.vx, this.vz) < 0.3 ? 1 : 0)), M4.id()));
      if (ang) m = M4.mul(m, M4.rotX(ang));
      m = M4.mul(m, M4.trans(q.o[0], q.o[1], q.o[2])); m = M4.mul(m, M4.scale(q.s[0] * swell, q.s[1], q.s[2] * swell));
      r.box(m, q.c, lt, flash);
    }
  }
}

/* ---------------- dropped items, tnt, particles ---------------- */
const ITEMCOL = {};
function itemColor(id) {
  if (ITEMCOL[id]) return ITEMCOL[id];
  let c;
  if (id < 256) { const b = BL[id]; c = tileAvgColor(b.t[2]); }
  else { const cv = itemCanvas(id), d = cv.getContext('2d').getImageData(0, 0, 16, 16).data; let r = 0, g = 0, b = 0, n = 0; for (let i = 0; i < d.length; i += 4) if (d[i + 3] > 100) { r += d[i]; g += d[i + 1]; b += d[i + 2]; n++; } c = n ? [r / n / 255, g / n / 255, b / n / 255] : [0.6, 0.6, 0.6]; }
  return ITEMCOL[id] = c;
}
class Drop {
  constructor(x, y, z, id, n, d) { this.x = x; this.y = y; this.z = z; this.hw = 0.13; this.h = 0.26; this.id = id; this.n = n; this.d = d; this.vx = (Math.random() - 0.5) * 3; this.vy = 4; this.vz = (Math.random() - 0.5) * 3; this.age = 0; this.delay = 0.5; this.dead = false; this.t = Math.random() * 6; }
  update(dt) {
    const w = G.world, p = G.player; this.age += dt; this.delay -= dt; this.t += dt;
    if (this.age > 300 || this.y < -5) { this.dead = true; return; }
    this.vy -= 24 * dt; if (w.inLiquid(this, 'water')) { this.vy = Math.min(this.vy + 40 * dt, 1.5); this.vx *= 0.9; this.vz *= 0.9; }
    if (w.inLiquid(this, 'lava')) { this.dead = true; return; }
    stepBody(this, dt, w); if (this.onGround) { this.vx *= 0.8; this.vz *= 0.8; }
    if (this.delay <= 0 && !p.dead) {
      const dx = p.x - this.x, dz = p.z - this.z, dy = p.y + 0.9 - this.y, d2 = dx * dx + dz * dz + dy * dy;
      if (d2 < 9) { const d = Math.sqrt(d2) || 1; if (d2 < 2.5) { this.vx += dx / d * 18 * dt; this.vz += dz / d * 18 * dt; this.vy += dy / d * 14 * dt; } }
      if (d2 < 0.9) { const left = G.inv.add(this.id, this.n, this.d); if (left < this.n) { G.sfx && G.sfx('pop', 0.3); G.invChanged && G.invChanged(); } this.n = left; if (left <= 0) this.dead = true; }
    }
  }
  draw(r) {
    const c = itemColor(this.id), lt = r.lightAt(this.x, this.y, this.z), bob = Math.sin(this.t * 2.5) * 0.05 + 0.18, s = this.id < 256 ? 0.3 : 0.26;
    const m = M4.mul(M4.trans(this.x, this.y + bob, this.z), M4.mul(M4.rotY(this.t * 1.6), M4.scale(s, s, this.id < 256 ? s : 0.07)));
    r.box(m, c, lt);
  }
}
class PrimedTNT {
  constructor(x, y, z, fuse) { this.x = x; this.y = y; this.z = z; this.hw = 0.49; this.h = 0.98; this.vx = (Math.random() - 0.5) * 1.5; this.vy = 4; this.vz = (Math.random() - 0.5) * 1.5; this.fuse = fuse || 3; this.dead = false; }
  update(dt) {
    this.fuse -= dt; this.vy -= 26 * dt; stepBody(this, dt, G.world); if (this.onGround) { this.vx *= 0.7; this.vz *= 0.7; }
    if (this.fuse <= 0) { this.dead = true; G.explode(this.x, this.y + 0.5, this.z, 4.2, false); }
  }
  draw(r) {
    const lt = r.lightAt(this.x, this.y, this.z), on = Math.floor(this.fuse * 5) % 2 === 0, k = 1 + Math.max(0, (0.5 - this.fuse)) * 0.3;
    r.box(M4.mul(M4.trans(this.x, this.y + 0.49, this.z), M4.scale(0.98 * k, 0.98 * k, 0.98 * k)), [0.82, 0.2, 0.16], lt, on ? [1, 1, 1, 0.8] : null);
  }
}
class Particle {
  constructor(x, y, z, c, size, life) { this.x = x; this.y = y; this.z = z; this.vx = (Math.random() - 0.5) * 3; this.vy = Math.random() * 3 + 1; this.vz = (Math.random() - 0.5) * 3; this.c = c; this.s = size; this.life = life; this.dead = false; }
  update(dt) {
    this.life -= dt; if (this.life <= 0) { this.dead = true; return; } this.vy -= 18 * dt;
    const nx = this.x + this.vx * dt, ny = this.y + this.vy * dt, nz = this.z + this.vz * dt, w = G.world;
    if (w.solid(Math.floor(nx), Math.floor(this.y), Math.floor(this.z))) this.vx *= -0.3; else this.x = nx;
    if (w.solid(Math.floor(this.x), Math.floor(this.y), Math.floor(nz))) this.vz *= -0.3; else this.z = nz;
    if (w.solid(Math.floor(this.x), Math.floor(ny), Math.floor(this.z))) { this.vy = 0; this.vx *= 0.7; this.vz *= 0.7; } else this.y = ny;
  }
  draw(r) { const lt = r.lightAt(this.x, this.y, this.z); r.box(M4.mul(M4.trans(this.x, this.y, this.z), M4.scale(this.s, this.s, this.s)), this.c, lt); }
}

/* ---- 07_hud.js ---- */
'use strict';
/* ================= MineKaggle :: audio + HUD + minimap ================= */
const $ = id => document.getElementById(id);
const el = (tag, cls, html) => { const e = document.createElement(tag); if (cls) e.className = cls; if (html !== undefined) e.innerHTML = html; return e; };

const AUDIO = {ctx: null, vol: 0.6, noiseBuf: null};
function audioInit() {
  if (AUDIO.ctx) { if (AUDIO.ctx.state === 'suspended') AUDIO.ctx.resume(); return; }
  try {
    const C = window.AudioContext || window.webkitAudioContext; AUDIO.ctx = new C();
    const b = AUDIO.ctx.createBuffer(1, AUDIO.ctx.sampleRate * 1.5, AUDIO.ctx.sampleRate), d = b.getChannelData(0);
    for (let i = 0; i < d.length; i++) d[i] = Math.random() * 2 - 1; AUDIO.noiseBuf = b;
  } catch (e) { AUDIO.ctx = null; }
}
function noise(dur, f0, f1, vol, type, q) {
  const a = AUDIO.ctx; if (!a) return; const s = a.createBufferSource(); s.buffer = AUDIO.noiseBuf; s.playbackRate.value = 0.8 + Math.random() * 0.5;
  const fl = a.createBiquadFilter(); fl.type = type || 'lowpass'; fl.frequency.setValueAtTime(f0, a.currentTime); fl.frequency.exponentialRampToValueAtTime(Math.max(30, f1), a.currentTime + dur); fl.Q.value = q || 1;
  const g = a.createGain(); g.gain.setValueAtTime(vol * AUDIO.vol, a.currentTime); g.gain.exponentialRampToValueAtTime(0.0001, a.currentTime + dur);
  s.connect(fl); fl.connect(g); g.connect(a.destination); s.start(a.currentTime, Math.random() * 0.5, dur + 0.05);
}
function tone(f0, f1, dur, vol, type) {
  const a = AUDIO.ctx; if (!a) return; const o = a.createOscillator(); o.type = type || 'square'; o.frequency.setValueAtTime(f0, a.currentTime); o.frequency.exponentialRampToValueAtTime(Math.max(20, f1), a.currentTime + dur);
  const g = a.createGain(); g.gain.setValueAtTime(vol * AUDIO.vol, a.currentTime); g.gain.exponentialRampToValueAtTime(0.0001, a.currentTime + dur); o.connect(g); g.connect(a.destination); o.start(); o.stop(a.currentTime + dur + 0.02);
}
const SFXMAP = {
  stone: () => noise(0.14, 1800, 300, 0.5, 'lowpass', 2), grass: () => noise(0.12, 1200, 400, 0.4, 'lowpass'), sand: () => noise(0.16, 3200, 900, 0.3, 'bandpass', 0.8),
  wood: () => { noise(0.1, 900, 200, 0.5, 'lowpass', 3); tone(160, 90, 0.08, 0.15, 'triangle'); }, glass: () => { noise(0.2, 6000, 2000, 0.4, 'highpass'); tone(2400, 1800, 0.1, 0.06, 'sine'); }
};
G_sfx_init: {
  window.__sfx = function (name, vol) {
    if (!AUDIO.ctx || AUDIO.ctx.state === 'suspended') return; vol = vol === undefined ? 0.5 : vol; const sc = vol / 0.5;
    const [kind, sub] = name.split('_');
    if (kind === 'dig' || kind === 'step') { const f = SFXMAP[sub] || SFXMAP.stone; if (kind === 'step') noise(0.06, 900, 250, vol * 0.7, 'lowpass'); else f(); return; }
    switch (name) {
      case 'place': noise(0.08, 1400, 500, 0.5 * sc, 'lowpass'); tone(220, 120, 0.06, 0.1, 'triangle'); break;
      case 'pop': tone(500, 1200, 0.08, 0.15 * sc, 'sine'); break;
      case 'hurt': tone(260, 90, 0.22, 0.28 * sc, 'sawtooth'); break;
      case 'jump': noise(0.05, 800, 400, 0.15, 'lowpass'); break;
      case 'splash': noise(0.35, 2600, 500, 0.5, 'bandpass', 0.7); break;
      case 'explode': noise(1.1, 900, 60, 1.0, 'lowpass', 0.7); tone(90, 25, 0.7, 0.5, 'sawtooth'); break;
      case 'fuse': noise(1.4, 6000, 2500, 0.25, 'highpass'); break;
      case 'pig': tone(320, 180, 0.2, 0.2 * sc, 'sawtooth'); break;
      case 'mobhurt': tone(150, 70, 0.25, 0.3 * sc, 'sawtooth'); noise(0.12, 600, 200, 0.3, 'lowpass'); break;
      case 'eat': for (let i = 0; i < 4; i++) setTimeout(() => noise(0.07, 1500, 500, 0.4, 'lowpass'), i * 110); break;
      case 'click': tone(700, 500, 0.04, 0.08, 'square'); break;
      case 'break': SFXMAP.stone(); break;
      case 'levelup': tone(520, 780, 0.15, 0.2, 'sine'); setTimeout(() => tone(780, 1040, 0.2, 0.2, 'sine'), 120); break;
    }
  };
}

/* ---------------- HUD ---------------- */
const HUD = {
  msgT: 0, mapMode: 1, mapAcc: 0, lastHealth: 20,
  init() {
    const hb = $('hotbar'); hb.innerHTML = '';
    for (let i = 0; i < 9; i++) { const s = el('div', 'hslot'); s.dataset.i = i; hb.appendChild(s); }
    this.hearts = $('hearts'); this.food = $('food'); this.air = $('airbar');
    for (let i = 0; i < 10; i++) { this.hearts.appendChild(el('span', 'ht', '❤')); this.food.appendChild(el('span', 'fd', '🍗')); this.air.appendChild(el('span', 'bb', '●')); }
    this.mini = $('mini'); this.mg = this.mini.getContext('2d'); this.mimg = this.mg.createImageData(128, 128);
    this.hand = $('hand'); this.hg = this.hand.getContext('2d'); this.hg.imageSmoothingEnabled = false;
    this.mapcol = {};
    for (const b of BL) if (b) { const c = tileAvgColor(b.t[2]); this.mapcol[b.id] = [c[0] * 255, c[1] * 255, c[2] * 255]; }
    this.mapcol[B.WATER] = this.mapcol[B.FLOW] = [40, 90, 200]; this.mapcol[B.LEAVES] = [40, 110, 30]; this.mapcol[B.PINE_LEAVES] = [24, 80, 40]; this.mapcol[B.LAVA] = [240, 110, 20];
    this.handItem = -1;
  },
  toast(t, ms) { const m = $('msg'); m.textContent = t; m.classList.add('show'); this.msgT = (ms || 2200) / 1000; },
  refreshHotbar() {
    const hb = $('hotbar').children, inv = G.inv;
    for (let i = 0; i < 9; i++) {
      const s = inv.slots[i], d = hb[i]; d.classList.toggle('sel', i === inv.sel);
      d.innerHTML = s ? `<img src="${iconURL(s.id)}">${s.n > 1 ? `<b>${s.n}</b>` : ''}${toolInfo(s.id) && s.d < TIER_DUR[toolInfo(s.id).tier] ? `<i style="width:${Math.max(2, s.d / TIER_DUR[toolInfo(s.id).tier] * 100)}%;background:hsl(${s.d / TIER_DUR[toolInfo(s.id).tier] * 120},80%,50%)"></i>` : ''}` : '';
      d.title = s ? itemName(s.id) : '';
    }
    this.drawHand();
  },
  drawHand() {
    const s = G.inv.heldStack(), id = s ? s.id : 0; if (id === this.handItem) return; this.handItem = id;
    const g = this.hg; g.clearRect(0, 0, 48, 48);
    if (!id) { g.fillStyle = '#c68f6a'; g.fillRect(24, 12, 16, 40); g.fillStyle = '#b07c58'; g.fillRect(24, 12, 4, 40); g.fillStyle = '#4a73b8'; g.fillRect(24, 34, 16, 14); return; }
    const img = new Image(); img.onload = () => { if (this.handItem === id) { g.clearRect(0, 0, 48, 48); g.drawImage(img, 0, 0, 32, 32, 6, 6, 40, 40); } }; img.src = iconURL(id);
  },
  swing() { const h = this.hand; h.classList.remove('swing'); void h.offsetWidth; h.classList.add('swing'); },
  update(dt, p, dayTime) {
    if (this.msgT > 0) { this.msgT -= dt; if (this.msgT <= 0) $('msg').classList.remove('show'); }
    const hs = this.hearts.children, fs = this.food.children, as = this.air.children, creative = p.creative;
    $('vitals').style.display = creative ? 'none' : 'flex';
    if (!creative) {
      for (let i = 0; i < 10; i++) { const v = p.health - i * 2; hs[i].className = 'ht ' + (v >= 2 ? 'full' : v >= 1 ? 'half' : 'empty') + (p.health <= 6 && !p.dead ? ' shake' : ''); const f = p.food - i * 2; fs[i].className = 'fd ' + (f >= 2 ? 'full' : f >= 1 ? 'half' : 'empty'); }
      const showAir = p.air < 15; this.air.style.visibility = showAir ? 'visible' : 'hidden';
      for (let i = 0; i < 10; i++) as[i].style.opacity = p.air > i * 1.5 ? 1 : 0.15;
    }
    const v = $('vig'), hurt = p.hurtT > 0;
    let bg = 'transparent';
    if (hurt) bg = `rgba(200,0,0,${Math.min(0.5, p.hurtT)})`; else if (p.headIn === 'water') bg = 'rgba(20,70,180,0.38)'; else if (p.headIn === 'lava') bg = 'rgba(230,80,10,0.8)';
    v.style.background = bg;
    const h = (6 + dayTime / 1000) % 24, hh = Math.floor(h), mm = Math.floor((h - hh) * 60);
    $('clock').textContent = (G.dayF > 0.3 ? '☀ ' : '☾ ') + String(hh).padStart(2, '0') + ':' + String(mm).padStart(2, '0') + (creative ? '  创造' : '  生存');
    // hand bob
    const hand = this.hand, bx = Math.sin(p.walkT) * 6 * p.bob, by = Math.abs(Math.cos(p.walkT)) * 5 * p.bob;
    hand.style.transform = `translate(${-bx}px,${by}px)`;
  },
  drawMinimap(p, w) {
    if (this.mapMode === 0) { this.mini.style.display = 'none'; return; }
    const big = this.mapMode === 2; this.mini.style.display = 'block'; this.mini.classList.toggle('big', big);
    const S = 128, d = this.mimg.data, px = Math.floor(p.x) - 64, pz = Math.floor(p.z) - 64, ny = w.ny;
    const topY = (x, z) => { if (x < 0 || z < 0 || x >= w.nx || z >= w.nz) return -1; const base = (x * w.nz + z) * ny; for (let y = ny - 1; y >= 0; y--) { const id = w.blocks[base + y]; if (id && !isPlant(id) && id !== B.TORCH) return y; } return 0; };
    for (let j = 0; j < S; j++) for (let i = 0; i < S; i++) {
      const x = px + i, z = pz + j, o = (j * S + i) * 4, y = topY(x, z);
      if (y < 0) { d[o] = 8; d[o + 1] = 10; d[o + 2] = 20; d[o + 3] = 255; continue; }
      const id = w.blocks[(x * w.nz + z) * ny + y], c = this.mapcol[id] || [128, 128, 128], yw = topY(x - 1, z), sh = 1 + Math.max(-0.35, Math.min(0.35, (y - (yw < 0 ? y : yw)) * 0.07));
      d[o] = c[0] * sh; d[o + 1] = c[1] * sh; d[o + 2] = c[2] * sh; d[o + 3] = 255;
    }
    this.mg.putImageData(this.mimg, 0, 0);
    const g = this.mg; g.save(); g.translate(64 + (p.x - Math.floor(p.x)), 64 + (p.z - Math.floor(p.z))); g.rotate(-p.yaw + Math.PI); g.fillStyle = '#fff'; g.strokeStyle = '#000'; g.lineWidth = 1.5;
    g.beginPath(); g.moveTo(0, -5); g.lineTo(4, 4); g.lineTo(0, 2); g.lineTo(-4, 4); g.closePath(); g.stroke(); g.fill(); g.restore();
    g.strokeStyle = 'rgba(0,0,0,.6)'; g.strokeRect(0.5, 0.5, 127, 127);
  },
  debug(G) {
    const p = G.player, w = G.world, r = G.renderer;
    const bio = ['海洋', '海滩', '平原', '森林', '沙漠', '苔原', '山地', '针叶林'][w.biomes ? w.biomes[Math.floor(p.x) * w.nz + Math.floor(p.z)] || 0 : 2];
    const px = Math.floor(p.x), py = Math.floor(p.y), pz = Math.floor(p.z);
    return `MineKaggle  ${G.fps | 0} FPS\nXYZ ${p.x.toFixed(2)} ${p.y.toFixed(2)} ${p.z.toFixed(2)}\n区块 ${px >> 4},${pz >> 4}  群系 ${bio}\n光照 天空${w.skyAt(px, py, pz)} 方块${w.blkAt(px, py, pz)}\n三角形 ${r.stats.tris}  区块 ${r.stats.chunks}\n生物 ${G.mobs.length}  掉落物 ${G.drops.length}  粒子 ${G.parts.length}\n流体计划 ${w.ticks.size}  编辑 ${w.edits.size}\n管线 ${G.meta.pipeline || 'JS'}`;
  }
};

/* ---- 08_screens.js ---- */
'use strict';
/* ================= MineKaggle :: inventory / crafting / furnace / creative / menus ================= */
function stackHTML(st) {
  if (!st) return '';
  const ti = toolInfo(st.id);
  const dur = ti && st.d < TIER_DUR[ti.tier] ? `<i style="width:${Math.max(2, st.d / TIER_DUR[ti.tier] * 100)}%;background:hsl(${st.d / TIER_DUR[ti.tier] * 120},80%,50%)"></i>` : '';
  return `<img src="${iconURL(st.id)}">${st.n > 1 ? `<b>${st.n}</b>` : ''}${dur}`;
}
function slotClick(arr, i, btn, shift, kind) {
  const inv = G.inv; let s = arr[i], c = G.cursor; const ms = id => maxStack(id);
  if (kind === 'result') {
    if (!s) return;
    if (shift) { SCR.takeResult(true); return; }
    if (c && (c.id !== s.id || c.n + s.n > ms(s.id))) return;
    SCR.takeResult(false); return;
  }
  if (kind === 'out') { // furnace output
    if (!s) return;
    if (shift) { const left = inv.add(s.id, s.n, s.d); if (left > 0) s.n = left; else arr[i] = null; G.invChanged(); return; }
    if (c && (c.id !== s.id || c.n + s.n > ms(s.id))) return;
    G.cursor = c ? {id: c.id, n: c.n + s.n, d: c.d} : s; arr[i] = null; return;
  }
  const accept = id => kind === 'in' ? SMELT[id] !== undefined : kind === 'fuel' ? fuelOf(id) > 0 : true;
  if (shift && s) { // quick move
    let moved = false;
    if (arr === inv.slots) {
      if (SCR.type === 'furnace') { const f = SCR.furnace; const tgt = SMELT[s.id] !== undefined ? 0 : fuelOf(s.id) > 0 ? 1 : -1; if (tgt >= 0) { const d = f.slots[tgt]; if (!d || d.id === s.id) { const t = Math.min(s.n, ms(s.id) - (d ? d.n : 0)); if (t > 0) { f.slots[tgt] = d ? {id: d.id, n: d.n + t, d: d.d} : {id: s.id, n: t, d: s.d}; s.n -= t; if (!s.n) arr[i] = null; moved = true; } } } }
      if (!moved) { const range = i < 9 ? [9, 36] : [0, 9]; for (let k = range[0]; k < range[1] && s && s.n > 0; k++) { const d = inv.slots[k]; if (!d) { inv.slots[k] = s; arr[i] = null; s = null; break; } else if (d.id === s.id && d.n < ms(s.id)) { const t = Math.min(s.n, ms(s.id) - d.n); d.n += t; s.n -= t; if (!s.n) { arr[i] = null; s = null; } } } }
    } else { const left = inv.add(s.id, s.n, s.d); if (left > 0) s.n = left; else arr[i] = null; }
    G.invChanged(); return;
  }
  if (btn === 0) {
    if (!c) { if (s) { G.cursor = s; arr[i] = null; } }
    else if (!accept(c.id)) return;
    else if (!s) { arr[i] = c; G.cursor = null; }
    else if (s.id === c.id && ms(c.id) > 1) { const t = Math.min(c.n, ms(c.id) - s.n); s.n += t; c.n -= t; if (c.n <= 0) G.cursor = null; }
    else { arr[i] = c; G.cursor = s; }
  } else if (btn === 2 || btn === 1 || btn === 'right') {
    if (!c) { if (s) { const h = Math.ceil(s.n / 2); G.cursor = {id: s.id, n: h, d: s.d}; s.n -= h; if (s.n <= 0) arr[i] = null; } }
    else if (!accept(c.id)) return;
    else if (!s) { arr[i] = {id: c.id, n: 1, d: c.d}; c.n--; if (c.n <= 0) G.cursor = null; }
    else if (s.id === c.id && s.n < ms(c.id)) { s.n++; c.n--; if (c.n <= 0) G.cursor = null; }
    else { arr[i] = c; G.cursor = s; }
  }
  G.invChanged();
}

const SCR = {
  type: null, craft: null, furnace: null, tab: 'inv', acc: 0,
  init() {
    document.addEventListener('mousemove', e => { const c = $('cursor'); c.style.left = e.clientX + 'px'; c.style.top = e.clientY + 'px'; });
    $('screen').addEventListener('contextmenu', e => e.preventDefault());
  },
  open(type, f) {
    if (document.pointerLockElement) { G.expectUnlock = true; document.exitPointerLock(); }
    this.type = type; this.furnace = f || null; this.tab = 'inv';
    const n = type === 'craft' ? 3 : 2; this.craft = {gw: n, gh: n, grid: new Array(n * n).fill(null), recipe: null};
    G.screenOpen = true; $('screen').style.display = 'flex'; this.recalc(); this.render(); audioInit();
  },
  close() {
    if (!G.screenOpen) return;
    const inv = G.inv, p = G.player;
    if (this.craft) for (const s of this.craft.grid) if (s) { const left = inv.add(s.id, s.n, s.d); if (left > 0) G.dropItem(p.x, p.y + 1, p.z, s.id, left); }
    if (G.cursor) { const s = G.cursor, left = inv.add(s.id, s.n, s.d); if (left > 0) G.dropItem(p.x, p.y + 1, p.z, s.id, left); G.cursor = null; }
    this.craft = null; this.type = null; this.furnace = null; G.screenOpen = false; $('screen').style.display = 'none'; $('cursor').innerHTML = '';
    G.invChanged(); G.requestLock && G.requestLock();
  },
  recalc() { const c = this.craft; if (!c) return; c.recipe = matchRecipe(c.grid.map(s => s ? s.id : 0), c.gw, c.gh); },
  takeResult(shift) {
    const c = this.craft, inv = G.inv;
    for (let t = 0; t < (shift ? 64 : 1); t++) {
      const r = matchRecipe(c.grid.map(s => s ? s.id : 0), c.gw, c.gh); if (!r) break;
      const dur = toolInfo(r.out) ? toolInfo(r.out).dur : 0;
      if (shift) { const left = inv.add(r.out, r.n, dur); if (left > 0) G.dropItem(G.player.x, G.player.y + 1, G.player.z, r.out, left); }
      else { const cu = G.cursor; if (cu && (cu.id !== r.out || cu.n + r.n > maxStack(r.out))) break; G.cursor = cu ? {id: cu.id, n: cu.n + r.n, d: cu.d} : {id: r.out, n: r.n, d: dur}; }
      for (let i = 0; i < c.grid.length; i++) if (c.grid[i]) { c.grid[i].n--; if (c.grid[i].n <= 0) c.grid[i] = null; }
    }
    G.sfx('click', 0.3); G.invChanged();
  },
  fillRecipe(r) {
    const c = this.craft, inv = G.inv;
    for (let i = 0; i < c.grid.length; i++) if (c.grid[i]) { const s = c.grid[i]; const left = inv.add(s.id, s.n, s.d); if (left > 0) return; c.grid[i] = null; }
    const take = id => { for (let k = 0; k < 36; k++) { const s = inv.slots[k]; if (s && s.id === id) { s.n--; if (s.n <= 0) inv.slots[k] = null; return {id, n: 1, d: s.d}; } } return null; };
    if (r.list) { r.list.forEach((id, i) => { const s = take(id); if (s) c.grid[i] = s; }); }
    else for (let y = 0; y < r.h; y++) for (let x = 0; x < r.w; x++) { const id = r.cells[y * r.w + x]; if (id) { const s = take(id); if (s) c.grid[y * c.gw + x] = s; } }
    G.sfx('click', 0.3); G.invChanged();
  },
  have(id) { let n = G.inv.count(id); if (this.craft) for (const s of this.craft.grid) if (s && s.id === id) n += s.n; return n; },
  slot(arr, i, kind) {
    const d = el('div', 'slot' + (kind ? ' ' + kind : '')); const st = arr[i]; d.innerHTML = stackHTML(st); if (st) d.title = itemName(st.id);
    d.onmousedown = e => { e.preventDefault(); slotClick(arr, i, e.button, e.shiftKey, kind); }; return d;
  },
  render() {
    if (!G.screenOpen) return;
    const root = $('screen'); root.innerHTML = ''; const inv = G.inv, cr = this.craft; this.recalc();
    const panel = el('div', 'panel');
    const title = this.type === 'craft' ? '工作台' : this.type === 'furnace' ? '熔炉' : (G.player.creative && this.tab === 'creative' ? '创造模式物品栏' : '背包');
    const head = el('div', 'ptitle', `<span>${title}</span>`);
    if (G.player.creative && this.type === 'inv') { const t1 = el('button', 'tab' + (this.tab === 'inv' ? ' on' : ''), '背包合成'), t2 = el('button', 'tab' + (this.tab === 'creative' ? ' on' : ''), '全部物品'); t1.onclick = () => { this.tab = 'inv'; this.render(); }; t2.onclick = () => { this.tab = 'creative'; this.render(); }; head.append(t1, t2); }
    panel.appendChild(head);
    if (this.tab === 'creative' && G.player.creative) {
      const pal = el('div', 'palette'); const ids = [];
      for (const b of BL) if (b && b.id !== B.BEDROCK && b.id !== B.FLOW && b.id !== B.FURNACE_ON) ids.push(b.id);
      for (let id = 256; id < 300; id++) if (ITEMS[id]) ids.push(id);
      for (const id of ids) { const d = el('div', 'slot'); d.innerHTML = `<img src="${iconURL(id)}">`; d.title = itemName(id); d.onmousedown = e => { e.preventDefault(); const n = (e.button === 2 || maxStack(id) === 1) ? 1 : 64; const left = inv.add(id, n); if (left === n) G.sfx('click'); G.invChanged(); }; pal.appendChild(d); }
      panel.appendChild(pal);
      const trash = el('div', 'trash', '🗑 点击丢弃手中物品'); trash.onclick = () => { G.cursor = null; G.invChanged(); }; panel.appendChild(trash);
    } else if (this.type === 'furnace') {
      const f = this.furnace, row = el('div', 'frow');
      const col1 = el('div', 'fcol'); col1.appendChild(this.slot(f.slots, 0, 'in')); col1.appendChild(el('div', 'flame' + (f.burn > 0 ? ' on' : ''), '🔥')); col1.appendChild(this.slot(f.slots, 1, 'fuel'));
      const prog = el('div', 'fprog'); prog.innerHTML = `<div style="width:${Math.min(100, f.cook / 10 * 100)}%"></div>`;
      const out = this.slot(f.slots, 2, 'out'); out.classList.add('big');
      row.append(col1, prog, out); panel.appendChild(row);
    } else {
      const row = el('div', 'crow'); const grid = el('div', 'cgrid g' + cr.gw);
      for (let i = 0; i < cr.grid.length; i++) grid.appendChild(this.slot(cr.grid, i, 'g'));
      const arrow = el('div', 'arrow', '➜');
      const res = el('div', 'slot big result'); const rs = cr.recipe ? {id: cr.recipe.out, n: cr.recipe.n, d: toolInfo(cr.recipe.out) ? toolInfo(cr.recipe.out).dur : 0} : null;
      res.innerHTML = stackHTML(rs); if (rs) res.title = itemName(rs.id);
      res.onmousedown = e => { e.preventDefault(); if (rs) slotClick([rs], 0, e.button, e.shiftKey, 'result'); };
      row.append(grid, arrow, res); panel.appendChild(row);
    }
    const invg = el('div', 'igrid'); for (let i = 9; i < 36; i++) invg.appendChild(this.slot(inv.slots, i));
    const hot = el('div', 'igrid hot'); for (let i = 0; i < 9; i++) hot.appendChild(this.slot(inv.slots, i));
    panel.append(invg, hot);
    root.appendChild(panel);
    if (cr && !(this.tab === 'creative' && G.player.creative) && this.type !== 'furnace') {
      const side = el('div', 'rbook'); side.innerHTML = '<div class="rtitle">📖 配方书 <small>(点击自动摆放)</small></div>';
      const list = el('div', 'rlist');
      const rs = RECIPES.filter(r => r.list ? r.list.length <= cr.gw * cr.gh : (r.w <= cr.gw && r.h <= cr.gh));
      const scored = rs.map(r => { const need = recipeNeeds(r); let ok = true; for (const id in need) if (this.have(+id) < need[id]) ok = false; return {r, ok}; }).sort((a, b) => b.ok - a.ok);
      for (const {r, ok} of scored) {
        const d = el('div', 'rec' + (ok ? ' ok' : '')); d.innerHTML = `<img src="${iconURL(r.out)}">${r.n > 1 ? `<b>${r.n}</b>` : ''}`;
        const need = recipeNeeds(r); d.title = itemName(r.out) + ' ← ' + Object.keys(need).map(id => itemName(+id) + '×' + need[id]).join('、');
        d.onclick = () => { if (ok) this.fillRecipe(r); else HUD.toast('材料不足：' + d.title, 1800); };
        list.appendChild(d);
      }
      side.appendChild(list); root.appendChild(side);
    }
    this.renderCursor();
  },
  renderCursor() { const c = $('cursor'); c.innerHTML = G.cursor ? stackHTML(G.cursor) : ''; },
  tick(dt) { if (this.type === 'furnace') { this.acc += dt; if (this.acc > 0.25) { this.acc = 0; this.render(); } } }
};

/* ---------------- furnaces ---------------- */
function getFurnace(x, y, z) {
  const k = G.world.idx(x, y, z); let f = G.world.furnaces.get(k);
  if (!f) { f = {slots: [null, null, null], burn: 0, burnMax: 0, cook: 0, x, y, z}; G.world.furnaces.set(k, f); }
  return f;
}
function updateFurnaces(dt) {
  const w = G.world;
  for (const [k, f] of w.furnaces) {
    const inp = f.slots[0], fuel = f.slots[1], out = f.slots[2];
    const res = inp ? SMELT[inp.id] : undefined;
    const can = res !== undefined && (!out || (out.id === res && out.n < 64));
    if (f.burn > 0) f.burn -= dt;
    if (f.burn <= 0 && can && fuel && fuelOf(fuel.id) > 0) { f.burnMax = f.burn = fuelOf(fuel.id); fuel.n--; if (fuel.n <= 0) f.slots[1] = null; }
    if (f.burn > 0 && can) { f.cook += dt; if (f.cook >= 10) { f.cook = 0; f.slots[2] = out ? {id: out.id, n: out.n + 1, d: 0} : {id: res, n: 1, d: 0}; inp.n--; if (inp.n <= 0) f.slots[0] = null; } }
    else if (!can) f.cook = 0;
    const id = w.get(f.x, f.y, f.z);
    if (id === B.FURNACE || id === B.FURNACE_ON) { const want = f.burn > 0 ? B.FURNACE_ON : B.FURNACE; if (want !== id) { const rec = w.record; w.set(f.x, f.y, f.z, want, w.getMeta(f.x, f.y, f.z)); } }
    else if (!f.slots.some(Boolean)) w.furnaces.delete(k);
  }
}

/* ---------------- menus ---------------- */
const MENU = {
  show(html, cls) { const m = $('menu'); m.className = cls || ''; m.innerHTML = html; m.style.display = 'flex'; },
  hide() { $('menu').style.display = 'none'; $('menu').innerHTML = ''; },
  settingsHTML() {
    const s = G.settings;
    return `<div class="set"><label>视距 <b id="v_rd">${s.rd}</b> 区块<input type="range" min="3" max="12" value="${s.rd}" data-k="rd"></label>
    <label>视野 FOV <b id="v_fov">${s.fov}</b><input type="range" min="55" max="105" value="${s.fov}" data-k="fov"></label>
    <label>鼠标灵敏度 <b id="v_sens">${s.sens}</b><input type="range" min="0.3" max="2.5" step="0.1" value="${s.sens}" data-k="sens"></label>
    <label>音量 <b id="v_vol">${s.vol}</b><input type="range" min="0" max="1" step="0.05" value="${s.vol}" data-k="vol"></label>
    <label class="chk"><input type="checkbox" ${s.keepInv ? 'checked' : ''} data-k="keepInv"> 死亡不掉落物品</label>
    <label class="chk"><input type="checkbox" ${s.peaceful ? 'checked' : ''} data-k="peaceful"> 和平模式 (无敌对生物)</label></div>`;
  },
  bindSettings(root) {
    root.querySelectorAll('[data-k]').forEach(inp => inp.oninput = () => {
      const k = inp.dataset.k, v = inp.type === 'checkbox' ? inp.checked : parseFloat(inp.value); G.settings[k] = v;
      const lab = root.querySelector('#v_' + k); if (lab) lab.textContent = v; G.applySettings(); G.saveSettings();
    });
  },
  title() {
    const m = G.meta, hasSave = !!G.hasSave();
    const stages = (m.stages || []).map(s => `<tr class="${s.ok ? 'ok' : 'bad'}"><td>${s.ok ? '✔' : '✖'}</td><td><b>${s.lang}</b></td><td>${s.name}</td><td>${s.ms} ms</td><td>${s.note || ''}</td></tr>`).join('');
    const st = m.stats || {};
    this.show(`<div class="title"><div class="logo">MINE<span>KAGGLE</span></div><div class="sub">多语言协同体素沙盒 · C × Rust × Python × JavaScript</div>
    <div class="tcols"><div class="tleft">
      <button class="big" id="b_surv">⛏ 生存模式</button><button class="big" id="b_crea">✨ 创造模式</button>${hasSave ? '<button class="big alt" id="b_cont">💾 继续上次存档</button>' : ''}
      <div class="mini-help">WASD 移动 · 空格 跳跃 · Shift 潜行 · Ctrl/双击W 疾跑<br>左键 挖掘/攻击 · 右键 放置/使用 · E 背包 · 1-9/滚轮 切换<br>F 飞行(创造) · M 地图 · F3 调试 · T 快进时间(创造) · Esc 暂停<br>点击画面锁定鼠标；若被沙箱阻止，可按住左键拖动视角，或用方向键转头</div>
      <details class="setd"><summary>⚙ 设置</summary>${this.settingsHTML()}</details>
    </div><div class="tright">
      <div class="prev">${m.preview ? `<img src="data:image/png;base64,${m.preview}"><div class="cap">Python 生成的世界群系图 (${m.size || ''}) · 种子 ${m.seed}</div>` : '<div class="cap">世界将在浏览器中生成 (JS 回退管线)</div>'}</div>
      <div class="rep"><div class="rt">构建管线报告 · ${m.pipeline || ''}</div><table>${stages}</table>
      <div class="stat">${st.ores ? `矿脉: 煤 ${st.ores.coal} · 铁 ${st.ores.iron} · 金 ${st.ores.gold} · 钻 ${st.ores.diamond} · 熔岩 ${st.ores.lava}<br>` : ''}${st.decor ? `地物: 橡树 ${st.decor.oaks} · 松树 ${st.decor.pines} · 仙人掌 ${st.decor.cacti} · 小屋 ${st.decor.cabins} · 废塔 ${st.decor.towers} · 洞穴蠕虫 ${st.decor.worms}` : ''}</div></div>
    </div></div></div>`, 'titlemenu');
    const root = $('menu'); this.bindSettings(root);
    $('b_surv').onclick = () => G.startGame('survival', false); $('b_crea').onclick = () => G.startGame('creative', false);
    if (hasSave) $('b_cont').onclick = () => G.startGame(null, true);
  },
  pause() {
    this.show(`<div class="pause"><h2>游戏已暂停</h2><button class="big" id="p_res">▶ 继续游戏</button><button class="big" id="p_save">💾 保存到浏览器</button>
    <button class="big" id="p_exp">⬇ 导出存档文件</button><button class="big" id="p_imp">⬆ 导入存档文件</button><input type="file" id="p_file" accept=".json" style="display:none">
    <button class="big" id="p_full">⛶ 全屏</button><button class="big alt" id="p_home">⌂ 返回标题</button>
    <details class="setd" open><summary>⚙ 设置</summary>${this.settingsHTML()}</details></div>`, 'pausemenu');
    const root = $('menu'); this.bindSettings(root);
    $('p_res').onclick = () => G.resume(); $('p_save').onclick = () => { G.save(true); };
    $('p_exp').onclick = () => G.exportSave(); $('p_imp').onclick = () => $('p_file').click(); $('p_file').onchange = e => G.importSave(e.target.files[0]);
    $('p_full').onclick = () => { const a = $('app'); (a.requestFullscreen || a.webkitRequestFullscreen || (() => {})).call(a); };
    $('p_home').onclick = () => { G.save(true); location.reload(); };
  },
  death(why) {
    const t = {fall: '摔死了', lava: '被岩浆烧死', drown: '淹死了', cactus: '被仙人掌扎死', hunger: '饿死了', mob: '被怪物杀死', boom: '被炸飞了'}[why] || '你死了';
    this.show(`<div class="pause dead"><h2>你${t}！</h2><p>坐标 ${G.player.x | 0}, ${G.player.y | 0}, ${G.player.z | 0}</p><button class="big" id="d_re">↻ 重生</button></div>`, 'deathmenu');
    $('d_re').onclick = () => G.respawn();
  }
};

/* ---- 09_main.js ---- */
'use strict';
/* ================= MineKaggle :: game core, input, main loop, boot ================= */
const MK = window.__MK || null;
const G = {
  world: null, renderer: null, player: null, inv: new Inventory(), mobs: [], drops: [], tnts: [], parts: [], cursor: null, screenOpen: false, paused: false, playing: false,
  dayTime: 1500, dayF: 1, fps: 60, keys: {}, mouseDown: [false, false, false], target: null, mine: null, noLock: false, debug: false, meta: {stages: [], pipeline: 'JS'},
  settings: {rd: 8, fov: 75, sens: 1, vol: 0.6, keepInv: false, peaceful: false}, spawnT: 0, saveT: 0, atkCd: 0, placeCd: 0, mineSnd: 0, mouseX: 0.5, mouseY: 0.5, time: 0
};
G.sfx = (n, v) => window.__sfx(n, v);
G.invChanged = () => { HUD.refreshHotbar(); if (G.screenOpen) { SCR.render(); } };
G.dropItem = (x, y, z, id, n, d) => { if (G.drops.length > 250) G.drops.shift(); G.drops.push(new Drop(x, y, z, id, n, d !== undefined ? d : (toolInfo(id) ? toolInfo(id).dur : 0))); };
G.particle = (x, y, z, c, life) => { if (G.parts.length > 400) return; G.parts.push(new Particle(x, y, z, c, 0.08 + Math.random() * 0.08, life || 0.7)); };
G.applySettings = () => { const s = G.settings; AUDIO.vol = s.vol; if (G.renderer) { G.renderer.renderDist = s.rd; G.renderer.fogR = [Math.max(16, s.rd * 16 * 0.55), s.rd * 16 + 6]; } };
G.saveSettings = () => { try { localStorage.setItem('minekaggle.settings', JSON.stringify(G.settings)); } catch (e) {} };
G.loadSettings = () => { try { const s = JSON.parse(localStorage.getItem('minekaggle.settings')); if (s) Object.assign(G.settings, s); } catch (e) {} };
G.saveKey = () => 'minekaggle.save.' + G.meta.seed + '.' + G.world.nx;

/* ---------------- boot ---------------- */
function loadStatus(t, p) { $('lt').textContent = t; if (p !== undefined) $('lbar').style.width = Math.round(p * 100) + '%'; }
async function inflateB64(b64) {
  const bin = atob(b64), u8 = new Uint8Array(bin.length); for (let i = 0; i < bin.length; i++) u8[i] = bin.charCodeAt(i);
  const ds = new DecompressionStream('deflate'); const buf = await new Response(new Blob([u8]).stream().pipeThrough(ds)).arrayBuffer(); return new Uint8Array(buf);
}
async function boot() {
  const stages = [], mk = (lang, name, ms, ok, note) => stages.push({lang, name, ms: Math.round(ms), ok, note});
  try {
    G.loadSettings(); loadStatus('生成程序化纹理…', 0.02); await new Promise(r => setTimeout(r, 20));
    let t0 = performance.now(); buildAtlas(); HUD.init(); SCR.init(); mk('JS', '程序化纹理图集 + 物品图标', performance.now() - t0, true, TILE_NAMES.length + ' 个贴图');
    const meta = MK && MK.meta ? MK.meta : {}; G.meta = Object.assign({stages: [], pipeline: 'JS (浏览器回退)', seed: 20240607}, meta);
    const NX = MK && MK.nx || 192, NY = MK && MK.ny || 64, NZ = MK && MK.nz || 192, seed = G.meta.seed;
    let blocks = null, biomes = null; const flags = MK && MK.flags || {};
    if (MK && MK.world) {
      t0 = performance.now(); loadStatus('解压 Python/C/Rust 生成的世界数据…', 0.1);
      try { blocks = await inflateB64(MK.world); biomes = await inflateB64(MK.biomes); if (blocks.length !== NX * NY * NZ) throw new Error('size'); mk('JS', '解压世界 (zlib → DecompressionStream)', performance.now() - t0, true, (blocks.length / 1048576).toFixed(2) + ' MB'); }
      catch (e) { blocks = null; mk('JS', '解压世界', performance.now() - t0, false, '失败, 使用 JS 回退: ' + e.message); }
    }
    if (!blocks) {
      t0 = performance.now(); loadStatus('JS 回退管线: 生成地形…', 0.1);
      const g = await JSGEN.terrain(seed, NX, NY, NZ, p => loadStatus('JS 回退管线: 生成地形…', 0.1 + p * 0.3)); blocks = g.blocks; biomes = g.biomes;
      mk('JS', '地形/群系/洞穴/矿脉 (C 阶段的回退)', performance.now() - t0, true, 'terrain.c 不可用'); flags.decor = false;
    }
    if (!flags.decor) {
      t0 = performance.now(); loadStatus('JS 回退管线: 洞穴蠕虫、树木、小屋、废塔…', 0.42);
      await JSGEN.decor(blocks, biomes, NX, NY, NZ, seed, p => loadStatus('JS 回退管线: 装饰世界…', 0.42 + p * 0.2));
      mk('JS', '洞穴蠕虫/植被/结构 (Rust 阶段的回退)', performance.now() - t0, true, 'decor.rs 不可用');
    }
    G.meta.stages = (G.meta.stages || []).concat(stages.splice(0)); stages.length = 0;
    t0 = performance.now(); loadStatus('计算天空光与方块光 (洪水填充)…', 0.64); await new Promise(r => setTimeout(r, 20));
    const world = new World(NX, NY, NZ, blocks, biomes); G.world = world; world.fullRelight();
    G.meta.stages.push({lang: 'JS', name: '全世界光照洪水填充', ms: Math.round(performance.now() - t0), ok: true, note: (NX * NY * NZ / 1e6).toFixed(1) + 'M 体素'});
    world.onBreakNatural = (x, y, z, id) => { for (const [i, n] of dropsOf(id, 0, Math.random)) G.dropItem(x + 0.5, y + 0.5, z + 0.5, i, n); };
    loadStatus('创建 WebGL 渲染器…', 0.7);
    const r = new Renderer($('gl'), world); G.renderer = r; G.applySettings();
    t0 = performance.now(); await r.buildAll(p => loadStatus('构建区块网格 (平滑光照 + AO)…', 0.72 + p * 0.27));
    G.meta.stages.push({lang: 'JS', name: '区块网格化 (AO + 平滑光照)', ms: Math.round(performance.now() - t0), ok: true, note: world.ccx * world.ccz + ' 区块'});
    G.player = new Player(world); G.spawn = world.findSpawn(); G.player.teleport(G.spawn); G.player.spawn = G.spawn.slice();
    loadStatus('完成!', 1); await new Promise(r => setTimeout(r, 150));
    $('loading').style.display = 'none'; G.booted = true; initInput(); requestAnimationFrame(loop); MENU.title();
  } catch (e) {
    console.error(e); $('lt').innerHTML = '<span style="color:#ff6b6b">启动失败: ' + (e && e.message || e) + '<br>请确认浏览器支持 WebGL。</span>';
  }
}

/* ---------------- starting / saving ---------------- */
G.hasSave = () => { try { return !!localStorage.getItem(G.saveKey()); } catch (e) { return false; } };
G.startGame = (mode, load) => {
  audioInit(); const p = G.player; let data = null;
  if (load) { try { data = JSON.parse(localStorage.getItem(G.saveKey())); } catch (e) { data = null; } }
  G.inv = new Inventory(); G.mobs = []; G.drops = []; G.tnts = []; G.parts = [];
  if (data) G.applySave(data); else {
    p.creative = mode === 'creative'; p.flying = false; G.dayTime = 1500;
    if (p.creative) [B.STONE, B.COBBLE, B.PLANKS, B.GLASS, B.TORCH, B.TNT, B.DIRT, B.SAND].forEach(id => G.inv.add(id, 64));
    G.spawnInitialMobs();
    HUD.toast(p.creative ? '创造模式：双击空格飞行 · E 打开全部物品' : '生存模式：对准树木按住左键砍树 → 按 E 合成木板、工作台和工具', 6000);
  }
  G.playing = true; G.paused = false; MENU.hide(); HUD.refreshHotbar(); G.applySettings(); G.requestLock(); $('hud').style.display = 'block'; G.saveT = 0;
};
G.save = (toast) => {
  if (!G.playing) return; const p = G.player, w = G.world;
  const data = {v: 1, seed: G.meta.seed, creative: p.creative, dayTime: G.dayTime, inv: G.inv.toJSON(), sel: G.inv.sel, edits: w.serializeEdits(),
    player: {x: p.x, y: p.y, z: p.z, yaw: p.yaw, pitch: p.pitch, health: p.health, food: p.food, sat: p.sat, spawn: p.spawn, flying: p.flying},
    furnaces: [...w.furnaces.entries()].map(([k, f]) => [k, f.slots, f.burn, f.burnMax, f.cook, f.x, f.y, f.z])};
  G.lastSave = data;
  try { localStorage.setItem(G.saveKey(), JSON.stringify(data)); if (toast) HUD.toast('已保存到浏览器存储 (' + w.edits.size + ' 处方块修改)'); }
  catch (e) { if (toast) HUD.toast('浏览器存储不可用，请用“导出存档文件”'); }
};
G.applySave = (d) => {
  const w = G.world, p = G.player; w.applyEdits(d.edits || []); w.fullRelight(); w.dirty.clear(); G.renderer.buildAll();
  p.creative = !!d.creative; Object.assign(p, {x: d.player.x, y: d.player.y, z: d.player.z, yaw: d.player.yaw, pitch: d.player.pitch, health: d.player.health, food: d.player.food, sat: d.player.sat, spawn: d.player.spawn, flying: d.player.flying}); p.dead = false;
  G.inv.load(d.inv); G.inv.sel = d.sel || 0; G.dayTime = d.dayTime || 1500;
  for (const f of d.furnaces || []) w.furnaces.set(f[0], {slots: f[1], burn: f[2], burnMax: f[3], cook: f[4], x: f[5], y: f[6], z: f[7]});
};
G.exportSave = () => { G.save(false); const blob = new Blob([JSON.stringify(G.lastSave)], {type: 'application/json'}), a = document.createElement('a'); a.href = URL.createObjectURL(blob); a.download = 'minekaggle-save.json'; a.click(); };
G.importSave = (file) => { if (!file) return; const rd = new FileReader(); rd.onload = () => { try { const d = JSON.parse(rd.result); localStorage.setItem(G.saveKey(), JSON.stringify(d)); } catch (e) { HUD.toast('存档文件无效'); return; } location.reload(); }; rd.readAsText(file); };
G.spawnInitialMobs = () => { const p = G.player; let n = 0; for (let i = 0; i < 80 && n < 9; i++) { const a = Math.random() * 6.28, d = 10 + Math.random() * 40, x = Math.floor(p.x + Math.cos(a) * d), z = Math.floor(p.z + Math.sin(a) * d); if (G.trySpawnAt(x, z, 'pig')) n++; } };
G.pause = () => { if (!G.playing || G.paused || G.player.dead) return; G.paused = true; G.save(false); MENU.pause(); };
G.resume = () => { G.paused = false; MENU.hide(); G.requestLock(); };
G.requestLock = () => { if (G.noLock) return; try { const p = $('gl').requestPointerLock(); if (p && p.catch) p.catch(() => { G.noLock = true; }); } catch (e) { G.noLock = true; } };
G.onDeath = (why) => {
  const p = G.player; if (!G.settings.keepInv) { G.inv.slots.forEach(s => { if (s) G.dropItem(p.x, p.y + 0.5, p.z, s.id, s.n, s.d); }); G.inv.slots.fill(null); }
  if (G.screenOpen) SCR.close(); document.exitPointerLock && document.exitPointerLock(); MENU.death(why); HUD.refreshHotbar();
};
G.respawn = () => { const p = G.player; p.dead = false; p.health = 20; p.food = 20; p.sat = 5; p.air = 15; p.fall = 0; p.invuln = 2; p.teleport(p.spawn); MENU.hide(); G.mobs = G.mobs.filter(m => !m.d.hostile); G.requestLock(); };

/* ---------------- interaction ---------------- */
function rayAABB(o, d, min, max) { let t0 = 0, t1 = 1e9; for (let i = 0; i < 3; i++) { if (Math.abs(d[i]) < 1e-9) { if (o[i] < min[i] || o[i] > max[i]) return -1; } else { let a = (min[i] - o[i]) / d[i], b = (max[i] - o[i]) / d[i]; if (a > b) { const t = a; a = b; b = t; } t0 = Math.max(t0, a); t1 = Math.min(t1, b); if (t0 > t1) return -1; } } return t0; }
function lookDir(p) { return [-Math.sin(p.yaw) * Math.cos(p.pitch), Math.sin(p.pitch), -Math.cos(p.yaw) * Math.cos(p.pitch)]; }
function updateTarget() {
  const p = G.player, w = G.world, e = [p.x, p.eye(), p.z], d = lookDir(p), reach = p.creative ? 6 : 4.8;
  let hit = w.raycast(e[0], e[1], e[2], d[0], d[1], d[2], reach), ent = null, best = hit ? hit.t : reach;
  for (const m of G.mobs) { if (m.dead) continue; const t = rayAABB(e, d, [m.x - m.hw, m.y, m.z - m.hw], [m.x + m.hw, m.y + m.h, m.z + m.hw]); if (t >= 0 && t < best && t < 3.6) { best = t; ent = m; } }
  G.target = hit; G.targetEnt = ent; if (ent) G.target = null;
  const tip = $('tip'); tip.textContent = ent ? `${ent.d.name}  ${Math.ceil(ent.hp)}/${ent.d.hp}` : (G.target ? BL[G.target.id].name : '');
}
function attack(m) {
  const p = G.player, held = G.inv.held(), ti = toolInfo(held);
  let dmg = ti ? (ti.type === 'sword' ? SWORD_DMG[ti.tier] : ti.type === 'axe' ? 3 + ti.tier * 0.5 : 2 + ti.tier * 0.3) : 1;
  if (!p.onGround && p.vy < -1 && !p.flying) dmg *= 1.5;
  m.hurt(dmg, [p.x, p.y, p.z], 6 + (p.sprint ? 3 : 0)); HUD.swing(); p.exhaust(0.1);
  if (ti && !p.creative && G.inv.damageTool(1)) { HUD.toast('工具损坏了！'); G.sfx('break'); } HUD.refreshHotbar();
}
G.breakBlock = (x, y, z) => {
  const w = G.world, id = w.get(x, y, z), p = G.player, held = G.inv.held(), b = BL[id]; if (!b) return;
  if (id === B.FURNACE || id === B.FURNACE_ON) { const k = w.idx(x, y, z), f = w.furnaces.get(k); if (f) { f.slots.forEach(s => { if (s) G.dropItem(x + 0.5, y + 0.5, z + 0.5, s.id, s.n, s.d); }); w.furnaces.delete(k); } }
  const col = tileAvgColor(b.t[2]); for (let i = 0; i < 10; i++) G.particle(x + Math.random(), y + Math.random(), z + Math.random(), col, 0.6);
  G.sfx('dig_' + b.snd, 0.5);
  if (!p.creative) for (const [i, n] of dropsOf(id, held, Math.random)) G.dropItem(x + 0.5, y + 0.4, z + 0.5, i, n);
  w.set(x, y, z, 0);
  if (!p.creative) { p.exhaust(0.025); if (b.hd > 0 && toolInfo(held) && G.inv.damageTool(1)) { HUD.toast('工具损坏了！'); G.sfx('break'); } HUD.refreshHotbar(); }
};
function playerOverlaps(x, y, z, hh) { const p = G.player; return p.x + p.hw > x && p.x - p.hw < x + 1 && p.y + p.h > y && p.y < y + (hh || 1) && p.z + p.hw > z && p.z - p.hw < z + 1; }
function tryPlace() {
  const t = G.target, w = G.world, p = G.player, held = G.inv.held(); if (!t || !held || held >= 256) return false;
  let x = t.x + t.nx, y = t.y + t.ny, z = t.z + t.nz; if (REPL[t.id] && !isLiquid(t.id) || (REPL[t.id] && p.creative)) { x = t.x; y = t.y; z = t.z; }
  if (!w.inb(x, y, z) || !REPL[w.get(x, y, z)]) return false;
  if (!isLiquid(held) && SOLID[held] && playerOverlaps(x, y, z, HH[held])) return false;
  let meta = 0;
  if (held === B.TORCH) {
    const nxn = x - t.x, nyn = y - t.y, nzn = z - t.z; if (x === t.x && y === t.y && z === t.z) { if (!w.solid(x, y - 1, z)) return false; }
    else if (t.ny > 0) { if (!w.solid(x, y - 1, z)) return false; } else if (t.ny < 0) return false;
    else meta = t.nx > 0 ? 1 : t.nx < 0 ? 2 : t.nz > 0 ? 3 : 4;
    if (meta && !w.solid(x + [0, -1, 1, 0, 0][meta], y, z + [0, 0, 0, -1, 1][meta])) return false;
  } else if (held === B.FLOWER_R || held === B.FLOWER_Y) { const b = w.get(x, y - 1, z); if (b !== B.GRASS && b !== B.DIRT) return false; }
  else if (held === B.DEADBUSH) { const b = w.get(x, y - 1, z); if (b !== B.SAND && b !== B.DIRT && b !== B.SANDSTONE) return false; }
  else if (held === B.CACTUS) { const b = w.get(x, y - 1, z); if ((b !== B.SAND && b !== B.CACTUS) || w.solid(x + 1, y, z) || w.solid(x - 1, y, z) || w.solid(x, y, z + 1) || w.solid(x, y, z - 1)) return false; }
  else if (held === B.FURNACE || held === B.CRAFTING) { const dx = p.x - (x + 0.5), dz = p.z - (z + 0.5); meta = Math.abs(dx) > Math.abs(dz) ? (dx > 0 ? 2 : 3) : (dz > 0 ? 0 : 1); }
  w.set(x, y, z, held, meta); G.sfx('place', 0.5); HUD.swing();
  if (!p.creative) { G.inv.useSelected(1); HUD.refreshHotbar(); }
  return true;
}
function useItemOrPlace() {
  const p = G.player, w = G.world, t = G.target, held = G.inv.held();
  if (t && !p.sneak) {
    if (t.id === B.CRAFTING) { SCR.open('craft'); return; }
    if (t.id === B.FURNACE || t.id === B.FURNACE_ON) { SCR.open('furnace', getFurnace(t.x, t.y, t.z)); return; }
    if (t.id === B.BED) { const night = G.dayF < 0.35; p.spawn = [t.x + 0.5, t.y + 0.6, t.z + 0.5]; if (night) { G.dayTime = 0; HUD.toast('你睡了一觉，天亮了。重生点已设置。'); G.sfx('levelup'); } else HUD.toast('重生点已设置 (只能在夜晚入睡)'); return; }
    if (t.id === B.TNT) { w.set(t.x, t.y, t.z, 0); G.tnts.push(new PrimedTNT(t.x + 0.5, t.y, t.z + 0.5, 3)); G.sfx('fuse', 0.6); return; }
  }
  const it = ITEMS[held];
  if (it && it.food && p.food < 20) { p.eat(it.food); G.inv.useSelected(1); G.sfx('eat', 0.6); HUD.refreshHotbar(); HUD.swing(); return; }
  tryPlace();
}
G.explode = (cx, cy, cz, r, cre) => {
  const w = G.world, p = G.player, list = [], R = Math.ceil(r), fx = Math.floor(cx), fy = Math.floor(cy), fz = Math.floor(cz);
  G.sfx('explode', 1);
  for (let i = 0; i < 40; i++) { const c = Math.random() < 0.5 ? [0.25, 0.25, 0.25] : [1, 0.55, 0.1]; G.particle(cx + (Math.random() - 0.5) * r, cy + (Math.random() - 0.5) * r, cz + (Math.random() - 0.5) * r, c, 0.9); }
  for (let dx = -R; dx <= R; dx++) for (let dy = -R; dy <= R; dy++) for (let dz = -R; dz <= R; dz++) {
    const d2 = dx * dx + dy * dy + dz * dz; if (d2 > r * r) continue;
    const x = fx + dx, y = fy + dy, z = fz + dz, id = w.get(x, y, z); if (!id || isLiquid(id) || id === B.BEDROCK || id === B.OBSIDIAN || !w.inb(x, y, z)) continue;
    const resist = Math.min(1, BL[id].hd / 12);
    if (Math.random() < 1.2 - Math.sqrt(d2) / (r + 0.6) - resist * 0.5) {
      list.push([x, y, z, 0, 0]);
      if (id === B.TNT) G.tnts.push(new PrimedTNT(x + 0.5, y, z + 0.5, 0.3 + Math.random() * 0.8));
      else if (Math.random() < 0.3) for (const [i, n] of dropsOf(id, 1000, Math.random)) G.dropItem(x + 0.5, y + 0.5, z + 0.5, i, n);
    }
  }
  w.batch(list);
  for (const m of G.mobs) { const d = Math.hypot(m.x - cx, m.y + 0.8 - cy, m.z - cz); if (d < r * 2 && !m.dead) m.hurt((1 - d / (r * 2)) * r * 5, [cx, cy, cz], 10); }
  const d = Math.hypot(p.x - cx, p.y + 0.9 - cy, p.z - cz);
  if (d < r * 2) { const k = (1 - d / (r * 2)); p.hurt(Math.round(k * r * 5), [cx, cy, cz], 'boom'); const l = d || 1; p.vx += (p.x - cx) / l * k * 14; p.vz += (p.z - cz) / l * k * 14; p.vy += k * 9; }
};

/* ---------------- mob spawning ---------------- */
G.trySpawnAt = (x, z, type, anyY) => {
  const w = G.world; if (x < 4 || z < 4 || x >= w.nx - 4 || z >= w.nz - 4) return false;
  let y = w.hmap[x * w.nz + z]; if (y <= 22) return false;
  const g = w.get(x, y - 1, z); if (type === 'pig' && g !== B.GRASS) return false; if (!SOLID[g]) return false;
  if (w.get(x, y, z) !== 0 || w.get(x, y + 1, z) !== 0) return false;
  G.mobs.push(new Mob(type, x + 0.5, y, z + 0.5)); return true;
};
function spawnTick() {
  const p = G.player, w = G.world, hostile = G.mobs.filter(m => m.d.hostile).length, passive = G.mobs.length - hostile;
  if (hostile < 12 && !G.settings.peaceful && !p.creative) {
    for (let k = 0; k < 10; k++) {
      const a = Math.random() * 6.28, d = 16 + Math.random() * 18, x = Math.floor(p.x + Math.cos(a) * d), z = Math.floor(p.z + Math.sin(a) * d); if (x < 3 || z < 3 || x >= w.nx - 3 || z >= w.nz - 3) continue;
      let y = Math.floor(p.y + (Math.random() * 16 - 8)); y = Math.max(3, Math.min(w.ny - 3, y)); while (y > 2 && !w.solid(x, y - 1, z)) y--;
      if (w.get(x, y, z) !== 0 || w.get(x, y + 1, z) !== 0 || !SOLID[w.get(x, y - 1, z)] || isLiquid(w.get(x, y - 1, z))) continue;
      const light = Math.max(w.blkAt(x, y, z), Math.floor(w.skyAt(x, y, z) * G.dayF)); if (light > 7) continue;
      G.mobs.push(new Mob(Math.random() < 0.62 ? 'zombie' : 'creeper', x + 0.5, y, z + 0.5)); break;
    }
  }
  if (passive < 9 && G.dayF > 0.5) { const a = Math.random() * 6.28, d = 20 + Math.random() * 25; G.trySpawnAt(Math.floor(p.x + Math.cos(a) * d), Math.floor(p.z + Math.sin(a) * d), 'pig'); }
}

/* ---------------- input ---------------- */
function initInput() {
  const cv = $('gl'), k = G.keys;
  const down = e => {
    if (!G.playing) return; if (e.repeat && e.code !== 'Space') { e.preventDefault(); return; }
    const c = e.code; if (['Space', 'ArrowUp', 'ArrowDown', 'ArrowLeft', 'ArrowRight', 'Tab'].includes(c)) e.preventDefault();
    if (c === 'Escape') { if (G.screenOpen) SCR.close(); else if (G.paused) G.resume(); else if (G.noLock || !document.pointerLockElement) G.pause(); return; }
    if (G.paused || G.player.dead) return;
    if (c === 'KeyE') { if (G.screenOpen) SCR.close(); else SCR.open('inv'); return; }
    if (G.screenOpen) return;
    k[c] = true;
    if (c === 'KeyW') { const now = performance.now(); if (now - (G.lastW || 0) < 280) G.dblW = true; G.lastW = now; }
    if (c === 'Space') { const now = performance.now(); if (G.player.creative && now - (G.lastSpace || 0) < 300) { G.player.flying = !G.player.flying; G.player.vy = 0; HUD.toast(G.player.flying ? '飞行：开' : '飞行：关', 900); } G.lastSpace = now; }
    if (c === 'KeyF' && G.player.creative) { G.player.flying = !G.player.flying; }
    if (c === 'F3') { e.preventDefault(); G.debug = !G.debug; $('dbg').style.display = G.debug ? 'block' : 'none'; }
    if (c === 'KeyM') HUD.mapMode = (HUD.mapMode + 1) % 3;
    if (c === 'KeyT' && G.player.creative) { G.dayTime = (G.dayTime + 3000) % 24000; HUD.toast('时间已快进', 800); }
    if (c === 'KeyQ') { const s = G.inv.heldStack(); if (s) { const p = G.player, d = lookDir(p); G.dropItem(p.x + d[0] * 0.6, p.eye() - 0.3, p.z + d[2] * 0.6, s.id, 1, s.d); const dr = G.drops[G.drops.length - 1]; dr.vx = d[0] * 5; dr.vz = d[2] * 5; dr.vy = 2; dr.delay = 1.2; G.inv.useSelected(1); HUD.refreshHotbar(); } }
    if (c.startsWith('Digit')) { const n = parseInt(c.slice(5)) - 1; if (n >= 0 && n < 9) { G.inv.sel = n; HUD.refreshHotbar(); } }
  };
  const up = e => { k[e.code] = false; if (e.code === 'KeyW') G.dblW = false; };
  document.addEventListener('keydown', down); document.addEventListener('keyup', up);
  window.addEventListener('blur', () => { for (const c in k) k[c] = false; G.mouseDown = [false, false, false]; });
  document.addEventListener('pointerlockchange', () => { if (G.expectUnlock) { G.expectUnlock = false; return; } if (!document.pointerLockElement && G.playing && !G.screenOpen && !G.paused && !G.player.dead) G.pause(); });
  document.addEventListener('pointerlockerror', () => { G.noLock = true; HUD.toast('此环境禁用了鼠标锁定：移动鼠标到屏幕边缘转头，或用方向键', 4500); });
  cv.addEventListener('mousedown', e => {
    audioInit(); if (!G.playing || G.paused || G.screenOpen || G.player.dead) return;
    if (!document.pointerLockElement && !G.noLock) { G.requestLock(); }
    G.mouseDown[e.button] = true;
    if (e.button === 0) { G.leftPress = true; } if (e.button === 2) { G.rightPress = true; G.placeCd = 0; }
    e.preventDefault();
  });
  window.addEventListener('mouseup', e => { G.mouseDown[e.button] = false; if (e.button === 0) G.mine = null; });
  cv.addEventListener('contextmenu', e => e.preventDefault());
  document.addEventListener('mousemove', e => {
    G.mouseX = e.clientX / window.innerWidth; G.mouseY = e.clientY / window.innerHeight;
    if (!G.playing || G.paused || G.screenOpen || G.player.dead) return;
    if (document.pointerLockElement) { const s = 0.0022 * G.settings.sens, p = G.player; p.yaw -= e.movementX * s; p.pitch -= e.movementY * s; p.pitch = Math.max(-1.55, Math.min(1.55, p.pitch)); }
  });
  cv.addEventListener('wheel', e => { if (!G.playing || G.screenOpen || G.paused) return; G.inv.sel = (G.inv.sel + (e.deltaY > 0 ? 1 : 8)) % 9; HUD.refreshHotbar(); e.preventDefault(); }, {passive: false});
  $('hotbar').addEventListener('mousedown', e => { const s = e.target.closest('.hslot'); if (s && !G.screenOpen) { G.inv.sel = +s.dataset.i; HUD.refreshHotbar(); e.stopPropagation(); } });
  window.addEventListener('resize', () => G.renderer.resize());
  document.addEventListener('contextmenu', e => e.preventDefault());
}

/* ---------------- main loop ---------------- */
let lastT = performance.now(), fpsAcc = 0, fpsN = 0;
function loop(now) {
  requestAnimationFrame(loop);
  let dt = Math.min(0.05, (now - lastT) / 1000); lastT = now; G.time += dt;
  fpsAcc += dt; fpsN++; if (fpsAcc > 0.5) { G.fps = fpsN / fpsAcc; fpsAcc = 0; fpsN = 0; }
  const w = G.world, p = G.player, r = G.renderer, k = G.keys;
  const active = G.playing && !G.paused && !p.dead;
  if (active && !G.screenOpen) {
    if (G.noLock) { const sx = 2.2 * G.settings.sens * dt, ex = G.mouseX < 0.1 ? 1 : G.mouseX > 0.9 ? -1 : 0, ey = G.mouseY < 0.08 ? 1 : G.mouseY > 0.92 ? -1 : 0; p.yaw += ex * sx; p.pitch = Math.max(-1.55, Math.min(1.55, p.pitch + ey * sx * 0.6)); }
    const lk = 1.8 * dt * G.settings.sens; if (k.ArrowLeft) p.yaw += lk; if (k.ArrowRight) p.yaw -= lk; if (k.ArrowUp) p.pitch = Math.min(1.55, p.pitch + lk); if (k.ArrowDown) p.pitch = Math.max(-1.55, p.pitch - lk);
  }
  if (active) {
    const input = G.screenOpen ? {} : {f: k.KeyW, b: k.KeyS, l: k.KeyA, r: k.KeyD, jump: k.Space, sneak: k.ShiftLeft || k.ShiftRight, sprint: k.ControlLeft || k.ControlRight || G.dblW};
    p.update(dt, input);
    p.headIn = w.get(Math.floor(p.x), Math.floor(p.eye()), Math.floor(p.z)); p.headIn = isWater(p.headIn) ? 'water' : p.headIn === B.LAVA ? 'lava' : null;
    if (p.inWater !== G.wasWater) { if (p.inWater && p.vy < -1) G.sfx('splash', 0.5); G.wasWater = p.inWater; }
    G.dayTime = (G.dayTime + dt * 20) % 24000;
    if (!G.screenOpen) interact(dt);
    w.update(dt); updateFurnaces(dt);
    G.spawnT += dt; if (G.spawnT > 1.6) { G.spawnT = 0; spawnTick(); }
    for (const m of G.mobs) m.update(dt);
    G.mobs = G.mobs.filter(m => !(m.dead && m.deadT <= 0) && Math.hypot(m.x - p.x, m.z - p.z) < 90);
    for (const d of G.drops) d.update(dt); G.drops = G.drops.filter(d => !d.dead);
    for (const t of G.tnts) t.update(dt); G.tnts = G.tnts.filter(t => !t.dead);
    for (const q of G.parts) q.update(dt); G.parts = G.parts.filter(q => !q.dead);
    SCR.tick(dt);
    G.saveT += dt; if (G.saveT > 60) { G.saveT = 0; G.save(false); }
    HUD.mapAcc += dt; if (HUD.mapAcc > 0.35) { HUD.mapAcc = 0; HUD.drawMinimap(p, w); }
    if (G.debug) $('dbg').textContent = HUD.debug(G);
    G.targetEnt && 0;
  }
  // camera
  let cam;
  if (G.playing) {
    const baseFov = G.settings.fov * Math.PI / 180; G.fovCur = (G.fovCur || baseFov) + ((baseFov * (p.sprint ? 1.1 : 1) * (p.flying && p.sprint ? 1.15 : 1)) - (G.fovCur || baseFov)) * Math.min(1, 8 * dt);
    const bobY = Math.abs(Math.sin(p.walkT)) * 0.045 * p.bob;
    cam = {x: p.x, y: p.eye() + bobY, z: p.z, yaw: p.yaw, pitch: p.pitch, fov: G.fovCur};
  } else { const a = G.time * 0.05, c = G.spawn || [w.nx / 2, 30, w.nz / 2]; cam = {x: c[0] + Math.cos(a) * 46, y: 52, z: c[2] + Math.sin(a) * 46, yaw: -a - Math.PI / 2 + 0.0, pitch: -0.42, fov: 1.1}; cam.yaw = Math.atan2(-(c[0] - cam.x), -(c[2] - cam.z)); }
  r.processDirty(5);
  const fr = {cam, dayTime: G.dayTime, time: G.time, under: G.playing ? p.headIn : null, sel: null, crack: null};
  if (G.playing && G.target && !G.screenOpen && !p.dead) { const t = G.target; fr.sel = {x: t.x, y: t.y, z: t.z, h: SHAPE[t.id] === SH.SLAB ? HH[t.id] : 1}; }
  if (G.mine && G.mine.progress > 0.02) fr.crack = {x: G.mine.x, y: G.mine.y, z: G.mine.z, stage: Math.min(9, Math.floor(G.mine.progress * 10))};
  r.render(fr, rr => { for (const m of G.mobs) m.draw(rr); for (const d of G.drops) d.draw(rr); for (const t of G.tnts) t.draw(rr); for (const q of G.parts) q.draw(rr); });
  G.dayF = r.sp ? r.sp.dayF : 1;
  if (G.playing && !p.dead) HUD.update(dt, p, G.dayTime);
}
function interact(dt) {
  const p = G.player, w = G.world, md = G.mouseDown;
  updateTarget(); G.atkCd -= dt; G.placeCd -= dt;
  const t = G.target, ent = G.targetEnt;
  if (md[0] && !G.screenOpen) {
    if (ent) { if (G.atkCd <= 0) { attack(ent); G.atkCd = 0.45; } G.mine = null; }
    else if (t && TARGET[t.id]) {
      if (!G.mine || G.mine.x !== t.x || G.mine.y !== t.y || G.mine.z !== t.z) G.mine = {x: t.x, y: t.y, z: t.z, progress: 0, id: t.id, cd: 0};
      const mt = p.creative ? 0 : mineTime(t.id, G.inv.held());
      if (!isFinite(mt)) { G.mine.progress = 0; }
      else if (mt === 0) { if (G.leftPress || G.atkCd <= 0) { G.breakBlock(t.x, t.y, t.z); G.mine = null; G.atkCd = p.creative ? 0.2 : 0.12; HUD.swing(); } }
      else { G.mine.progress += dt / mt; G.mineSnd -= dt; if (G.mineSnd <= 0) { G.mineSnd = 0.24; G.sfx('dig_' + BL[t.id].snd, 0.3); HUD.swing(); const c = tileAvgColor(BL[t.id].t[2]); G.particle(t.x + 0.5 + t.nx * 0.5, t.y + 0.5 + t.ny * 0.5, t.z + 0.5 + t.nz * 0.5, c, 0.5); if (!p.creative) p.exhaust(0.005); }
        if (G.mine.progress >= 1) { G.breakBlock(t.x, t.y, t.z); G.mine = null; } }
    } else G.mine = null;
    if (G.leftPress && !ent && !t) HUD.swing();
  } else G.mine = null;
  G.leftPress = false;
  if (md[2] && !G.screenOpen) { if (G.rightPress || G.placeCd <= 0) { const wasPress = G.rightPress; useItemOrPlace(); G.placeCd = 0.22; if (wasPress && ent == null) {} } }
  G.rightPress = false;
}

boot();

</script>
</body>
</html>
'''

# =====================================================================================
#                                    PIPELINE
# =====================================================================================
NY = 64
BIOME_COLORS = [(36, 78, 160), (222, 208, 140), (120, 180, 70), (46, 124, 50), (232, 200, 110), (232, 240, 245), (130, 130, 135), (40, 100, 80)]
BIOME_NAMES = ["ocean", "beach", "plains", "forest", "desert", "tundra", "mountain", "taiga"]


class Log:
    def __init__(self):
        self.t0 = time.time()
        self.stages = []

    def say(self, msg):
        print("[%6.2fs] %s" % (time.time() - self.t0, msg))
        sys.stdout.flush()

    def stage(self, lang, name, ms, ok, note=""):
        self.stages.append({"lang": lang, "name": name, "ms": int(ms), "ok": bool(ok), "note": note})
        self.say("%-6s %-44s %s  %s" % (lang, name, "OK  " if ok else "SKIP", note))


def out_dir():
    for d in ("/kaggle/working", os.getcwd(), "/tmp"):
        try:
            if os.path.isdir(d) and os.access(d, os.W_OK):
                return d
        except Exception:
            pass
    return "."


def run(cmd, timeout=240, cwd=None):
    return subprocess.run(cmd, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, timeout=timeout, cwd=cwd, universal_newlines=True)


def find_tool(names, extra=()):
    for n in names:
        p = shutil.which(n)
        if p:
            return p
    for p in extra:
        p = os.path.expanduser(p)
        if os.path.isfile(p) and os.access(p, os.X_OK):
            return p
    return None


# ------------------------------------------------------------------------------ stage 1: C
def stage_c(log, work, seed, nx, nz):
    t0 = time.time()
    cc = find_tool(["gcc", "cc", "clang"])
    if not cc:
        log.stage("C", "terrain.c  (no C compiler found)", 0, False, "-> JS fallback")
        return None
    try:
        import ctypes
        src = os.path.join(work, "terrain.c")
        lib = os.path.join(work, "libterrain.so")
        with open(src, "w") as f:
            f.write(C_SOURCE)
        r = run([cc, "-O2", "-shared", "-fPIC", "-o", lib, src, "-lm"], 120)
        if r.returncode != 0:
            log.say(r.stdout[-1500:])
            raise RuntimeError("compile failed")
        dll = ctypes.CDLL(lib)
        dll.abi_version.restype = ctypes.c_int
        assert dll.abi_version() == 3, "ABI mismatch"
        n = nx * NY * nz
        blocks = (ctypes.c_uint8 * n)()
        biomes = (ctypes.c_uint8 * (nx * nz))()
        heights = (ctypes.c_uint8 * (nx * nz))()
        dll.gen_world.argtypes = [ctypes.c_uint32, ctypes.c_int, ctypes.c_int, ctypes.c_int, ctypes.c_void_p, ctypes.c_void_p, ctypes.c_void_p]
        dll.gen_world.restype = None
        tg = time.time()
        dll.gen_world(seed & 0xFFFFFFFF, nx, NY, nz, ctypes.addressof(blocks), ctypes.addressof(biomes), ctypes.addressof(heights))
        tg = (time.time() - tg) * 1000
        b, bi, h = bytes(blocks), bytes(biomes), bytes(heights)
        # sanity checks (Python verifies the native output)
        assert len(b) == n and b[0] == 6, "bedrock row missing"
        assert 0 < b.count(b"\x01") < n, "no stone?"
        log.stage("C", "terrain.c  %s -O2 -> ctypes" % os.path.basename(cc), (time.time() - t0) * 1000, True, "gen_world %.0f ms for %.1fM voxels" % (tg, n / 1e6))
        return b, bi, h
    except Exception as e:
        log.stage("C", "terrain.c", (time.time() - t0) * 1000, False, "%s -> JS fallback" % e)
        return None


# ---------------------------------------------------------------------------- stage 2: Rust
def stage_rust(log, work, seed, nx, nz, blocks, biomes):
    t0 = time.time()
    rc = find_tool(["rustc"], ["~/.cargo/bin/rustc", "/usr/local/cargo/bin/rustc", "/opt/rust/bin/rustc"])
    if not rc and CONFIG["TRY_INSTALL_RUST"]:
        try:
            log.say("rustc not found, trying rustup (needs internet) ...")
            r = run(["bash", "-c", "curl -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal"], 400)
            rc = find_tool(["rustc"], ["~/.cargo/bin/rustc"])
        except Exception as e:
            log.say("rustup failed: %s" % e)
    if not rc:
        log.stage("Rust", "decor.rs  (rustc not found)", 0, False, "-> JS fallback")
        return None
    try:
        src, exe = os.path.join(work, "decor.rs"), os.path.join(work, "decor_bin")
        with open(src, "w") as f:
            f.write(RUST_SOURCE)
        tc = time.time()
        r = run([rc, "-O", "--edition", "2021", "-o", exe, src], 300)
        if r.returncode != 0:
            log.say(r.stdout[-2000:])
            raise RuntimeError("rustc failed")
        tc = (time.time() - tc) * 1000
        win, bin_, wout = [os.path.join(work, n) for n in ("w_in.bin", "b_in.bin", "w_out.bin")]
        with open(win, "wb") as f:
            f.write(blocks)
        with open(bin_, "wb") as f:
            f.write(biomes)
        tr = time.time()
        r = run([exe, str(seed), str(nx), str(NY), str(nz), win, bin_, wout], 120)
        if r.returncode != 0:
            log.say(r.stdout[-1000:])
            raise RuntimeError("decor exited with %d" % r.returncode)
        tr = (time.time() - tr) * 1000
        stats = json.loads(r.stdout.strip().splitlines()[-1])
        with open(wout, "rb") as f:
            out = f.read()
        assert len(out) == len(blocks), "size mismatch"
        log.stage("Rust", "decor.rs  rustc -O -> native process", (time.time() - t0) * 1000, True, "compile %.0f ms, run %.0f ms" % (tc, tr))
        return out, stats
    except Exception as e:
        log.stage("Rust", "decor.rs", (time.time() - t0) * 1000, False, "%s -> JS fallback" % e)
        return None


# ------------------------------------------------------------------------ analytics (Python)
def png_bytes(w, h, rgb_rows):
    def chunk(tag, data):
        c = struct.pack(">I", len(data)) + tag + data
        return c + struct.pack(">I", zlib.crc32(tag + data) & 0xFFFFFFFF)
    raw = b"".join(b"\x00" + bytes(r) for r in rgb_rows)
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 2, 0, 0, 0)) + chunk(b"IDAT", zlib.compress(raw, 9)) + chunk(b"IEND", b"")


def biome_preview(biomes, heights, nx, nz):
    rows = []
    for z in range(nz):
        row = bytearray()
        for x in range(nx):
            b = biomes[x * nz + z]
            c = BIOME_COLORS[b if b < 8 else 0]
            h = heights[x * nz + z]
            k = 0.72 + 0.5 * min(1.0, max(0.0, (h - 10) / 40.0)) if b != 0 else 0.7 + 0.3 * (h / 24.0)
            row += bytes((min(255, int(c[0] * k)), min(255, int(c[1] * k)), min(255, int(c[2] * k))))
        rows.append(row)
    return png_bytes(nx, nz, rows)


def analyse(blocks, biomes):
    cnt = lambda i: blocks.count(bytes([i]))
    n = len(blocks)
    ores = {"coal": cnt(13), "iron": cnt(14), "gold": cnt(15), "diamond": cnt(16), "lava": cnt(25)}
    tot = float(len(biomes))
    bio = {BIOME_NAMES[i]: round(100.0 * biomes.count(bytes([i])) / tot, 1) for i in range(8)}
    return {"ores": ores, "biomes": bio, "voxels": n, "solid_pct": round(100.0 * (n - cnt(0) - cnt(7)) / n, 1)}


# ----------------------------------------------------------------------------------- page
def build_page(meta, world_b64, biomes_b64, nx, nz, flags):
    data = {"meta": meta, "world": world_b64, "biomes": biomes_b64, "nx": nx, "ny": NY, "nz": nz, "flags": flags}
    payload = json.dumps(data, separators=(",", ":")).replace("</", "<\\/")
    return GAME_TEMPLATE.replace("/*__MK_DATA__*/null", payload)


def show(page, info_html, height):
    from IPython.display import display, HTML
    srcdoc = _html.escape(page, quote=True)
    frame = (
        '<div style="font:13px/1.5 system-ui,sans-serif;color:#cfe;background:#10151c;border-radius:10px 10px 0 0;padding:8px 14px">%s</div>'
        '<iframe srcdoc="%s" style="width:100%%;height:%dpx;border:0;border-radius:0 0 10px 10px;background:#000;display:block" '
        'allow="fullscreen; autoplay; pointer-lock; clipboard-write" allowfullscreen '
        'sandbox="allow-scripts allow-same-origin allow-pointer-lock allow-modals allow-downloads allow-popups"></iframe>'
    ) % (info_html, srcdoc, height)
    display(HTML(frame))


def main():
    log = Log()
    seed = int(CONFIG["SEED"]) & 0xFFFFFFFF
    chunks = max(8, min(16, int(CONFIG["CHUNKS"])))
    nx = nz = chunks * 16
    log.say("MineKaggle  |  Python %s  |  %s  |  world %dx%dx%d  seed %d" % (platform.python_version(), platform.system(), nx, NY, nz, seed))
    out = out_dir()
    work = os.path.join(out, "minekaggle_build")
    try:
        os.makedirs(work, exist_ok=True)
    except Exception:
        work = out

    blocks = biomes = heights = None
    flags = {"terrain": False, "decor": False}
    decor_stats = None
    res = stage_c(log, work, seed, nx, nz)
    if res:
        blocks, biomes, heights = res
        flags["terrain"] = True
        rr = stage_rust(log, work, seed, nx, nz, blocks, biomes)
        if rr:
            blocks, decor_stats = rr
            flags["decor"] = True
    else:
        log.stage("Rust", "decor.rs  (needs the C terrain first)", 0, False, "-> JS fallback")

    meta = {"seed": seed, "size": "%dx%d" % (nx, nz), "stages": [], "stats": {}}
    page_info = ""
    world_b64 = biomes_b64 = None
    if blocks is not None:
        t0 = time.time()
        st = analyse(blocks, biomes)
        png = biome_preview(biomes, heights, nx, nz)
        meta["preview"] = base64.b64encode(png).decode()
        meta["stats"] = {"ores": st["ores"]}
        if decor_stats:
            meta["stats"]["decor"] = decor_stats
        log.stage("Python", "analysis + biome preview PNG (pure Python)", (time.time() - t0) * 1000, True,
                  "ores %s | biomes %s" % (st["ores"], st["biomes"]))
        t0 = time.time()
        zb = zlib.compress(blocks, 9)
        zi = zlib.compress(biomes, 9)
        world_b64 = base64.b64encode(zb).decode()
        biomes_b64 = base64.b64encode(zi).decode()
        log.stage("Python", "zlib level 9 + base64 packing", (time.time() - t0) * 1000, True,
                  "%.2f MB -> %.0f KB" % (len(blocks) / 1048576.0, len(zb) / 1024.0))
    langs = ["Python"] + (["C"] if flags["terrain"] else []) + (["Rust"] if flags["decor"] else []) + ["JS"]
    meta["pipeline"] = " + ".join(langs) + ("" if flags["terrain"] else "  (native stages unavailable -> pure-JS fallback)")
    meta["stages"] = log.stages

    t0 = time.time()
    page = build_page(meta, world_b64, biomes_b64, nx, nz, flags)
    path = os.path.join(out, "minekaggle.html")
    try:
        with open(path, "w", encoding="utf-8") as f:
            f.write(page)
        log.say("standalone page written: %s (%.0f KB)  -> download it and open in any browser for fullscreen" % (path, len(page) / 1024.0))
    except Exception as e:
        log.say("could not write html: %s" % e)
    log.say("pipeline: %s" % meta["pipeline"])
    info = ("<b style='color:#7CFC9A'>MineKaggle</b> &nbsp;·&nbsp; pipeline: <b>%s</b> &nbsp;·&nbsp; seed %d &nbsp;·&nbsp; %dx%d blocks"
            " &nbsp;·&nbsp; <span style='opacity:.75'>click the game to capture the mouse &nbsp;|&nbsp; file: minekaggle.html</span>") % (meta["pipeline"], seed, nx, nz)
    if CONFIG["SHOW"]:
        try:
            show(page, info, int(CONFIG["IFRAME_HEIGHT"]))
        except Exception as e:
            log.say("IPython display unavailable (%s). Open %s in a browser." % (e, path))
    return path


GAME_PATH = main()
