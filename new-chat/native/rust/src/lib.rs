//! PairLink protocol core.
//!
//! Wire frame (all integers big-endian):
//!   0..2   magic "PL"
//!   2      version (1)
//!   3      type
//!   4..6   flags (u16)
//!   6..10  seq   (u32)
//!   10..14 payload length (u32)
//!   14..   payload
//!   last 4 CRC-32 (IEEE) over header + payload
//!
//! The same contract is implemented independently in C (native/c) and
//! Python (tools/) and in a TypeScript fallback; `tools/crosscheck.mjs`
//! runs all of them differentially against each other.

pub const HEADER: usize = 14;
pub const TRAILER: usize = 4;
pub const MAX_PAYLOAD: usize = 1 << 20;
const MAGIC: [u8; 2] = *b"PL";
const VERSION: u8 = 1;

pub const ERR_SHORT: i32 = -1;
pub const ERR_MAGIC: i32 = -2;
pub const ERR_VERSION: i32 = -3;
pub const ERR_LENGTH: i32 = -4;
pub const ERR_CRC: i32 = -5;
pub const ERR_TOO_LARGE: i32 = -6;

// ───────────────────────── CRC-32 (IEEE 802.3) ─────────────────────────

const fn make_table() -> [u32; 256] {
    let mut t = [0u32; 256];
    let mut i = 0;
    while i < 256 {
        let mut c = i as u32;
        let mut k = 0;
        while k < 8 {
            c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
            k += 1;
        }
        t[i] = c;
        i += 1;
    }
    t
}

static CRC_TABLE: [u32; 256] = make_table();

fn crc32_update(mut c: u32, data: &[u8]) -> u32 {
    for &b in data {
        c = CRC_TABLE[((c ^ b as u32) & 0xff) as usize] ^ (c >> 8);
    }
    c
}

pub fn crc32(data: &[u8]) -> u32 {
    !crc32_update(!0, data)
}

// ───────────────────────────── SHA-256 ─────────────────────────────────

const K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

pub struct Sha256 {
    h: [u32; 8],
    buf: [u8; 64],
    n: usize,
    len: u64,
}

fn compress(h: &mut [u32; 8], block: &[u8]) {
    let mut w = [0u32; 64];
    for i in 0..16 {
        w[i] = u32::from_be_bytes([block[4 * i], block[4 * i + 1], block[4 * i + 2], block[4 * i + 3]]);
    }
    for i in 16..64 {
        let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
        let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
        w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
    }
    let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = *h;
    for i in 0..64 {
        let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
        let ch = (e & f) ^ (!e & g);
        let t1 = hh.wrapping_add(s1).wrapping_add(ch).wrapping_add(K[i]).wrapping_add(w[i]);
        let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
        let maj = (a & b) ^ (a & c) ^ (b & c);
        let t2 = s0.wrapping_add(maj);
        hh = g;
        g = f;
        f = e;
        e = d.wrapping_add(t1);
        d = c;
        c = b;
        b = a;
        a = t1.wrapping_add(t2);
    }
    for (slot, v) in h.iter_mut().zip([a, b, c, d, e, f, g, hh]) {
        *slot = slot.wrapping_add(v);
    }
}

impl Sha256 {
    pub fn new() -> Self {
        Sha256 {
            h: [
                0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
            ],
            buf: [0; 64],
            n: 0,
            len: 0,
        }
    }

    pub fn update(&mut self, mut data: &[u8]) {
        self.len = self.len.wrapping_add(data.len() as u64);
        if self.n > 0 {
            let take = (64 - self.n).min(data.len());
            self.buf[self.n..self.n + take].copy_from_slice(&data[..take]);
            self.n += take;
            data = &data[take..];
            if self.n == 64 {
                let block = self.buf;
                compress(&mut self.h, &block);
                self.n = 0;
            }
        }
        while data.len() >= 64 {
            compress(&mut self.h, &data[..64]);
            data = &data[64..];
        }
        if !data.is_empty() {
            self.buf[..data.len()].copy_from_slice(data);
            self.n = data.len();
        }
    }

    pub fn finish(mut self) -> [u8; 32] {
        let bit_len = self.len.wrapping_mul(8);
        let mut pad = [0u8; 72];
        pad[0] = 0x80;
        let pad_len = if self.n < 56 { 56 - self.n } else { 120 - self.n };
        pad[pad_len..pad_len + 8].copy_from_slice(&bit_len.to_be_bytes());
        let total = self.len;
        self.update(&pad[..pad_len + 8]);
        self.len = total;
        debug_assert_eq!(self.n, 0);
        let mut out = [0u8; 32];
        for (i, v) in self.h.iter().enumerate() {
            out[4 * i..4 * i + 4].copy_from_slice(&v.to_be_bytes());
        }
        out
    }
}

impl Default for Sha256 {
    fn default() -> Self {
        Self::new()
    }
}

pub fn sha256(data: &[u8]) -> [u8; 32] {
    let mut s = Sha256::new();
    s.update(data);
    s.finish()
}

// ───────────────────────────── Framing ─────────────────────────────────

pub fn encode_frame(ty: u8, flags: u16, seq: u32, payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(HEADER + payload.len() + TRAILER);
    out.extend_from_slice(&MAGIC);
    out.push(VERSION);
    out.push(ty);
    out.extend_from_slice(&flags.to_be_bytes());
    out.extend_from_slice(&seq.to_be_bytes());
    out.extend_from_slice(&(payload.len() as u32).to_be_bytes());
    out.extend_from_slice(payload);
    let crc = crc32(&out);
    out.extend_from_slice(&crc.to_be_bytes());
    out
}

#[derive(Debug, PartialEq, Eq)]
pub struct Header {
    pub ty: u8,
    pub flags: u16,
    pub seq: u32,
    pub payload_len: u32,
}

/// Validation order is part of the protocol contract (tested across languages):
/// short → magic → version → too large → length mismatch → crc.
pub fn decode_frame(buf: &[u8]) -> Result<Header, i32> {
    if buf.len() < HEADER + TRAILER {
        return Err(ERR_SHORT);
    }
    if buf[0..2] != MAGIC {
        return Err(ERR_MAGIC);
    }
    if buf[2] != VERSION {
        return Err(ERR_VERSION);
    }
    let plen = u32::from_be_bytes([buf[10], buf[11], buf[12], buf[13]]) as u64;
    if plen > MAX_PAYLOAD as u64 {
        return Err(ERR_TOO_LARGE);
    }
    if buf.len() as u64 != HEADER as u64 + plen + TRAILER as u64 {
        return Err(ERR_LENGTH);
    }
    let body = buf.len() - TRAILER;
    let want = u32::from_be_bytes([buf[body], buf[body + 1], buf[body + 2], buf[body + 3]]);
    if crc32(&buf[..body]) != want {
        return Err(ERR_CRC);
    }
    Ok(Header {
        ty: buf[3],
        flags: u16::from_be_bytes([buf[4], buf[5]]),
        seq: u32::from_be_bytes([buf[6], buf[7], buf[8], buf[9]]),
        payload_len: plen as u32,
    })
}

// ───────────────────── Short Authentication String ─────────────────────

/// digest = SHA-256("pairlink-sas-v1\0" || u16be|host| || host || u16be|guest| || guest || secret)
/// out[0..4] = (u32be(digest[0..4]) % 1_000_000) as u32be, out[4..8] = digest[4..8] % 64
pub fn sas(host: &[u8], guest: &[u8], secret: &[u8]) -> [u8; 8] {
    let mut s = Sha256::new();
    s.update(b"pairlink-sas-v1\0");
    s.update(&(host.len() as u16).to_be_bytes());
    s.update(host);
    s.update(&(guest.len() as u16).to_be_bytes());
    s.update(guest);
    s.update(secret);
    let d = s.finish();
    let code = u32::from_be_bytes([d[0], d[1], d[2], d[3]]) % 1_000_000;
    let mut out = [0u8; 8];
    out[0..4].copy_from_slice(&code.to_be_bytes());
    for i in 0..4 {
        out[4 + i] = d[4 + i] % 64;
    }
    out
}

// ───────────────────────────── C ABI (WASM) ────────────────────────────

unsafe fn input<'a>(ptr: *const u8, len: usize) -> &'a [u8] {
    if len == 0 {
        &[]
    } else {
        std::slice::from_raw_parts(ptr, len)
    }
}

#[no_mangle]
pub extern "C" fn pl_alloc(len: usize) -> *mut u8 {
    let mut v: Vec<u8> = Vec::with_capacity(len.max(1));
    let p = v.as_mut_ptr();
    std::mem::forget(v);
    p
}

/// # Safety
/// `ptr`/`len` must come from `pl_alloc(len)`.
#[no_mangle]
pub unsafe extern "C" fn pl_free(ptr: *mut u8, len: usize) {
    drop(Vec::from_raw_parts(ptr, 0, len.max(1)));
}

/// # Safety
/// Pointers must be valid for the given lengths.
#[no_mangle]
pub unsafe extern "C" fn pl_crc32(ptr: *const u8, len: usize) -> u32 {
    crc32(input(ptr, len))
}

/// # Safety
/// `out` must have room for 32 bytes.
#[no_mangle]
pub unsafe extern "C" fn pl_sha256(ptr: *const u8, len: usize, out: *mut u8) {
    let d = sha256(input(ptr, len));
    std::ptr::copy_nonoverlapping(d.as_ptr(), out, 32);
}

#[no_mangle]
pub extern "C" fn pl_sha256_new() -> *mut Sha256 {
    Box::into_raw(Box::new(Sha256::new()))
}

/// # Safety
/// `ctx` must come from `pl_sha256_new` and not be finalized.
#[no_mangle]
pub unsafe extern "C" fn pl_sha256_update(ctx: *mut Sha256, ptr: *const u8, len: usize) {
    (*ctx).update(input(ptr, len));
}

/// Consumes and frees `ctx`.
///
/// # Safety
/// `ctx` must come from `pl_sha256_new`; `out` needs 32 bytes.
#[no_mangle]
pub unsafe extern "C" fn pl_sha256_final(ctx: *mut Sha256, out: *mut u8) {
    let d = Box::from_raw(ctx).finish();
    std::ptr::copy_nonoverlapping(d.as_ptr(), out, 32);
}

/// Returns the encoded length. `out` must have `HEADER + len + TRAILER` bytes.
///
/// # Safety
/// Pointers must be valid for the given lengths.
#[no_mangle]
pub unsafe extern "C" fn pl_frame_encode(ty: u32, flags: u32, seq: u32, ptr: *const u8, len: usize, out: *mut u8) -> usize {
    let f = encode_frame(ty as u8, flags as u16, seq, input(ptr, len));
    std::ptr::copy_nonoverlapping(f.as_ptr(), out, f.len());
    f.len()
}

/// Returns 0 on success or a negative error code. On success `out` receives
/// four little-endian u32: type, flags, seq, payload_len (payload starts at HEADER).
///
/// # Safety
/// `out` needs 16 bytes.
#[no_mangle]
pub unsafe extern "C" fn pl_frame_decode(ptr: *const u8, len: usize, out: *mut u32) -> i32 {
    match decode_frame(input(ptr, len)) {
        Ok(h) => {
            *out = h.ty as u32;
            *out.add(1) = h.flags as u32;
            *out.add(2) = h.seq;
            *out.add(3) = h.payload_len;
            0
        }
        Err(code) => code,
    }
}

/// # Safety
/// `out` needs 8 bytes.
#[no_mangle]
pub unsafe extern "C" fn pl_sas(hp: *const u8, hl: usize, gp: *const u8, gl: usize, sp: *const u8, sl: usize, out: *mut u8) {
    let r = sas(input(hp, hl), input(gp, gl), input(sp, sl));
    std::ptr::copy_nonoverlapping(r.as_ptr(), out, 8);
}

#[no_mangle]
pub extern "C" fn pl_version() -> u32 {
    1
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(b: &[u8]) -> String {
        b.iter().map(|x| format!("{:02x}", x)).collect()
    }

    #[test]
    fn crc_vector() {
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
        assert_eq!(crc32(b""), 0);
    }

    #[test]
    fn sha_vectors() {
        assert_eq!(hex(&sha256(b"")), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
        assert_eq!(hex(&sha256(b"abc")), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        let big = vec![b'a'; 1_000_000];
        assert_eq!(hex(&sha256(&big)), "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0");
    }

    #[test]
    fn sha_streaming_matches() {
        let data: Vec<u8> = (0..1000u32).map(|i| (i * 7 + 3) as u8).collect();
        let mut s = Sha256::new();
        for c in data.chunks(37) {
            s.update(c);
        }
        assert_eq!(s.finish(), sha256(&data));
    }

    #[test]
    fn frame_roundtrip_and_errors() {
        let f = encode_frame(2, 0x0102, 77, b"hello");
        assert_eq!(decode_frame(&f), Ok(Header { ty: 2, flags: 0x0102, seq: 77, payload_len: 5 }));
        let mut bad = f.clone();
        bad[HEADER] ^= 1;
        assert_eq!(decode_frame(&bad), Err(ERR_CRC));
        assert_eq!(decode_frame(&f[..10]), Err(ERR_SHORT));
        let mut m = f.clone();
        m[0] = b'X';
        assert_eq!(decode_frame(&m), Err(ERR_MAGIC));
        let mut v = f.clone();
        v[2] = 9;
        assert_eq!(decode_frame(&v), Err(ERR_VERSION));
        assert_eq!(decode_frame(&f[..f.len() - 1]), Err(ERR_LENGTH));
    }
}
