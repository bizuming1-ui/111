// ======================================================================================================================
//  MineKaggle v15 "Helios II"  -  forge15.rs   (Rust, std only).  Independent twin of forge15.c: INTEGER-ONLY maths, so for the
//  same input and pass count both write the same atlas bytes (forge15.js, the browser twin, too).  The Kaggle cell compares the
//  FNV-1a of `selftest` and of a real re-bake before the C result is trusted.
//    forge15_rs selftest
//    forge15_rs bake cols= out= w= pad= size= threads= passes=        (no state file / daemon: that is forge15.c's job)
//  Build:  rustc -O --edition 2021 forge15.rs -o forge15_rs
// ======================================================================================================================
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

const NSUN: usize = 12;
const NDIR: usize = 1024;
const AODIRS: usize = 8;
const WDIRS: usize = 4;
const RADIUS: i32 = 144;
const AO_R: i32 = 64;
const SEA: i32 = 22;
const MAXSTEP: usize = 96;
const SLOPE_LO: i32 = -512;
const SLOPE_HI: i32 = 4096;
const ROT_C: i64 = 1073721611;
const ROT_S: i64 = 6588356;
const M_SUN: u8 = 0;
const M_AO: u8 = 1;
const M_WIDE: u8 = 2;

struct Tabs { dx: Vec<i32>, dz: Vec<i32>, dist: Vec<i32>, rq: Vec<i32>, falln: Vec<i32>, fallw: Vec<i32>, sin256: Vec<u16>, nao: usize }

fn isqrt64(mut v: u64) -> u32 {
    let mut r: u64 = 0;
    let mut b: u64 = 1u64 << 62;
    while b > v { b >>= 2; }
    while b != 0 {
        if v >= r + b { v -= r + b; r = (r >> 1) + b; } else { r >>= 1; }
        b >>= 2;
    }
    r as u32
}

fn init_tables() -> Tabs {
    let (mut x, mut z) = (1i64 << 30, 0i64);
    let (mut dx, mut dz) = (Vec::with_capacity(NDIR), Vec::with_capacity(NDIR));
    for _ in 0..NDIR {
        dx.push(((x + 8192) >> 14) as i32);
        dz.push(((z + 8192) >> 14) as i32);
        let nx = (x * ROT_C - z * ROT_S) >> 30;
        let nz = (x * ROT_S + z * ROT_C) >> 30;
        x = nx; z = nz;
    }
    let (mut dist, mut rq, mut falln, mut fallw) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    let mut nao = 0usize;
    let mut d: i32 = 1;
    while d <= RADIUS && dist.len() < MAXSTEP {
        dist.push(d);
        rq.push((1 << 20) / d);
        falln.push(if d < AO_R { 4096 - d * d } else { 0 });
        fallw.push(((RADIUS * RADIUS - d * d) * 4096) / (RADIUS * RADIUS));
        if d < AO_R { nao = dist.len(); }
        let nd = d * 17 / 16;
        d = if nd > d { nd } else { d + 1 };
    }
    let mut sin256 = Vec::with_capacity(8193);
    for s in 0..=8192u64 {
        let s2 = s * s;
        sin256.push(isqrt64((s2 << 16) / (1048576u64 + s2)) as u16);
    }
    Tabs { dx, dz, dist, rq, falln, fallw, sin256, nao }
}

#[inline]
fn hmix(p: u32, x: u32, z: u32) -> u32 {
    let mut h = p.wrapping_mul(0x9E3779B1) ^ x.wrapping_mul(0x85EBCA6B) ^ z.wrapping_mul(0xC2B2AE35);
    h ^= h >> 15; h = h.wrapping_mul(0x2C1B3C6D); h ^= h >> 12; h = h.wrapping_mul(0x297A2D39); h ^= h >> 15;
    h
}

fn fnv1a(b: &[u8]) -> u32 {
    let mut h: u32 = 0x811C9DC5;
    for &c in b { h ^= c as u32; h = h.wrapping_mul(16777619); }
    h
}

// one ray direction for a whole texel row (see forge15.c): best[tz] = running horizon
fn march(t: &Tabs, hs: &[u8], w: usize, pad: usize, size: usize, px: usize, dir: usize, nsteps: usize, mode: u8, best: &mut [i32]) {
    let (dx, dz) = (t.dx[dir] as i64, t.dz[dir] as i64);
    let h0p = &hs[px * w + pad..px * w + pad + size];
    let init = if mode == M_SUN { SLOPE_LO } else { 0 };
    for b in best[..size].iter_mut() { *b = init; }
    for k in 0..nsteps {
        let d = t.dist[k] as i64;
        let ox = ((dx * d) >> 16) as i32;
        let oz = ((dz * d) >> 16) as i32;
        let sx = px as i32 + ox;
        if sx < 0 || sx >= w as i32 { break; }
        let lo = (-(pad as i32) - oz).max(0);
        let hi = (w as i32 - pad as i32 - oz).min(size as i32);
        if lo >= hi { break; }
        let base = sx as usize * w + (pad as i32 + oz + lo) as usize;
        let n = (hi - lo) as usize;
        let src = &hs[base..base + n];
        let h0 = &h0p[lo as usize..lo as usize + n];
        let b = &mut best[lo as usize..lo as usize + n];
        let rq = t.rq[k];
        if mode == M_SUN {
            for ((b, &s), &h) in b.iter_mut().zip(src).zip(h0) {
                let v = ((s as i32 - h as i32) * rq) >> 10;
                if v > *b { *b = v; }
            }
        } else {
            let fall = if mode == M_AO { t.falln[k] } else { t.fallw[k] };
            for ((b, &s), &h) in b.iter_mut().zip(src).zip(h0) {
                let mut v = ((s as i32 - h as i32) * rq) >> 10;
                v = (v * fall) >> 12;
                if v > *b { *b = v; }
            }
        }
    }
}

struct Out { sun: Vec<u8>, h0: Vec<u8>, cav: Vec<u8>, acc: Vec<u32>, accw: Vec<u32> }

fn parallel_rows<F: Fn(usize) + Sync>(size: usize, threads: usize, f: F) {
    let next = AtomicUsize::new(0);
    let work = || loop {
        let r0 = next.fetch_add(2, Ordering::SeqCst);
        if r0 >= size { break; }
        for r in r0..(r0 + 2).min(size) { f(r); }
    };
    std::thread::scope(|s| {
        for _ in 1..threads.max(1) { s.spawn(&work); }
        work();
    });
}

fn ao_byte(acc: u32, passes: u32, dirs: u64) -> u8 {
    if passes == 0 { return 255; }
    let v = acc as u64 * 255 / (256 * dirs * passes as u64);
    if v > 255 { 255 } else { v as u8 }
}

fn bake(cols: &[u8], w: usize, pad: usize, size: usize, threads: usize, passes: u32) -> Vec<u8> {
    let t = init_tables();
    let hs: Vec<u8> = (0..w * w).map(|i| { let h = cols[i * 3] as i32; (if h < SEA { SEA } else { h }) as u8 }).collect();
    let n = size * size;
    let o = Mutex::new(Out { sun: vec![0; n * NSUN], h0: vec![0; n], cav: vec![0; n], acc: vec![0; n], accw: vec![0; n] });
    parallel_rows(size, threads, |tx| {
        let px = tx + pad;
        let mut best = vec![0i32; size];
        let (mut sun, mut h0v, mut cav) = (vec![0u8; size * NSUN], vec![0u8; size], vec![0u8; size]);
        for tz in 0..size {
            let pz = tz + pad;
            let h0 = hs[px * w + pz] as i32;
            h0v[tz] = if h0 * 4 > 255 { 255 } else { (h0 * 4) as u8 };
            let nb = hs[(px + 1) * w + pz] as i32 + hs[(px - 1) * w + pz] as i32 + hs[px * w + pz + 1] as i32 + hs[px * w + pz - 1] as i32;
            let c = 128 + (4 * h0 - nb) * 24;
            cav[tz] = if c < 0 { 0 } else if c > 255 { 255 } else { c as u8 };
        }
        for k in 0..NSUN {
            march(&t, &hs, w, pad, size, px, (k * NDIR) / NSUN, t.dist.len(), M_SUN, &mut best);
            for tz in 0..size {
                let mut s = best[tz];
                if s > SLOPE_HI { s = SLOPE_HI; }
                sun[tz * NSUN + k] = (((s - SLOPE_LO) * 255) / (SLOPE_HI - SLOPE_LO)) as u8;
            }
        }
        let mut g = o.lock().unwrap();
        g.sun[tx * size * NSUN..(tx + 1) * size * NSUN].copy_from_slice(&sun);
        g.h0[tx * size..(tx + 1) * size].copy_from_slice(&h0v);
        g.cav[tx * size..(tx + 1) * size].copy_from_slice(&cav);
    });
    for pass in 0..passes {
        parallel_rows(size, threads, |tx| {
            let px = tx + pad;
            let mut best = vec![0i32; size];
            let (mut a, mut aw) = (vec![0u32; size], vec![0u32; size]);
            let base = hmix(pass, tx as u32, 0x51) & (NDIR as u32 - 1);
            for j in 0..AODIRS {
                let dir = ((base + (j * (NDIR / AODIRS)) as u32) & (NDIR as u32 - 1)) as usize;
                march(&t, &hs, w, pad, size, px, dir, t.nao, M_AO, &mut best);
                for tz in 0..size { let s = best[tz].min(8192); let sn = t.sin256[s as usize] as u32; a[tz] += 256 - ((sn * sn) >> 8); }
            }
            let basew = hmix(pass, tx as u32, 0x77) & (NDIR as u32 - 1);
            for j in 0..WDIRS {
                let dir = ((basew + (j * (NDIR / WDIRS)) as u32) & (NDIR as u32 - 1)) as usize;
                march(&t, &hs, w, pad, size, px, dir, t.dist.len(), M_WIDE, &mut best);
                for tz in 0..size { let s = best[tz].min(8192); let sn = t.sin256[s as usize] as u32; aw[tz] += 256 - ((sn * sn) >> 8); }
            }
            let mut g = o.lock().unwrap();
            for tz in 0..size { g.acc[tx * size + tz] += a[tz]; g.accw[tx * size + tz] += aw[tz]; }
        });
    }
    let g = o.into_inner().unwrap();
    let a = 2 * size;
    let mut img = vec![0u8; a * a * 4];
    for tx in 0..size {
        for tz in 0..size {
            let ti = tx * size + tz;
            for q in 0..3 {
                let p = ((q >> 1) * size + tz) * a * 4 + ((q & 1) * size + tx) * 4;
                for c in 0..4 { img[p + c] = g.sun[ti * NSUN + q * 4 + c]; }
            }
            let p = (size + tz) * a * 4 + (size + tx) * 4;
            img[p] = g.h0[ti]; img[p + 1] = ao_byte(g.acc[ti], passes, AODIRS as u64); img[p + 2] = g.cav[ti]; img[p + 3] = ao_byte(g.accw[ti], passes, WDIRS as u64);
        }
    }
    img
}

fn fixture(w: usize) -> Vec<u8> {
    let mut c = vec![0u8; w * w * 3];
    for x in 0..w {
        for z in 0..w {
            let a = hmix(7, (x >> 3) as u32, (z >> 3) as u32) & 31;
            let b = hmix(9, (x >> 4) as u32, (z >> 4) as u32) & 31;
            let h = 14 + ((a + b) >> 1) as i32 + (((x * 5 + z * 3) >> 2) & 7) as i32 + if x > 20 && x < 26 { 22 } else { 0 };
            c[(x * w + z) * 3] = if h > 63 { 63 } else { h as u8 };
        }
    }
    c
}

fn arg(args: &[String], k: &str) -> Option<String> {
    let p = format!("{}=", k);
    args.iter().skip(2).find(|a| a.starts_with(&p)).map(|a| a[p.len()..].to_string())
}

fn delta_code(img: &mut [u8], a: usize) {
    for r in 0..a {
        let row = &mut img[r * a * 4..(r + 1) * a * 4];
        for i in (4..a * 4).rev() { row[i] = row[i].wrapping_sub(row[i - 4]); }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 2 { eprintln!("usage: forge15_rs selftest | bake cols= out= w= pad= size= threads= passes="); std::process::exit(2); }
    if args[1] == "selftest" {
        let img = bake(&fixture(76), 76, 18, 40, 2, 3);
        println!("fnv={:08x} passes=3 size=40", fnv1a(&img));
        return;
    }
    let num = |k: &str, d: usize| arg(&args, k).and_then(|v| v.parse::<usize>().ok()).unwrap_or(d);
    let (w, pad, size, threads, passes) = (num("w", 0), num("pad", 0), num("size", 0), num("threads", 1), num("passes", 4) as u32);
    let cols = std::fs::read(arg(&args, "cols").unwrap_or_default()).unwrap_or_default();
    if w == 0 || size == 0 || size > 1024 || pad < 1 || w < size + 2 * pad || cols.len() < w * w * 3 { eprintln!("forge15_rs: bad input"); std::process::exit(3); }
    let mut img = bake(&cols, w, pad, size, threads, passes);
    println!("fnv={:08x} passes={} size={}", fnv1a(&img), passes, size);
    if let Some(o) = arg(&args, "out") { delta_code(&mut img, 2 * size); std::fs::write(o, &img).expect("write"); }
}
