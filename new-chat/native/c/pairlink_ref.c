/*
 * PairLink protocol reference implementation (C99, no dependencies).
 *
 * Independent re-implementation of native/rust/src/lib.rs used for
 * differential testing. It speaks a line-based CLI on stdin/stdout:
 *
 *   crc32   HEX                       -> 8 hex digits
 *   sha256  HEX                       -> 64 hex digits
 *   sha256s CHUNK HEX                 -> 64 hex digits (streamed in CHUNK-byte pieces)
 *   frame   TYPE FLAGS SEQ HEX        -> hex of the encoded frame
 *   decode  HEX                       -> "ok TYPE FLAGS SEQ PAYLOADHEX" | "err CODE"
 *   sas     HOSTHEX GUESTHEX SECRETHEX-> 16 hex digits (code u32be + 4 icon bytes)
 *
 * "-" stands for empty bytes.
 */
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#define HEADER 14u
#define TRAILER 4u
#define MAX_PAYLOAD (1u << 20)

enum { ERR_SHORT = -1, ERR_MAGIC = -2, ERR_VERSION = -3, ERR_LENGTH = -4, ERR_CRC = -5, ERR_TOO_LARGE = -6 };

/* ---------------- CRC-32 ---------------- */
static uint32_t crc_table[256];
static void crc_init(void) {
    for (uint32_t i = 0; i < 256; i++) {
        uint32_t c = i;
        for (int k = 0; k < 8; k++) c = (c & 1) ? 0xEDB88320u ^ (c >> 1) : c >> 1;
        crc_table[i] = c;
    }
}
static uint32_t crc32_ref(const uint8_t *d, size_t n) {
    uint32_t c = 0xFFFFFFFFu;
    for (size_t i = 0; i < n; i++) c = crc_table[(c ^ d[i]) & 0xff] ^ (c >> 8);
    return ~c;
}

/* ---------------- SHA-256 ---------------- */
typedef struct {
    uint32_t h[8];
    uint8_t buf[64];
    size_t n;
    uint64_t len;
} sha_t;

static const uint32_t K[64] = {
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2};

#define ROR(x, n) (((x) >> (n)) | ((x) << (32 - (n))))

static void sha_block(uint32_t *h, const uint8_t *p) {
    uint32_t w[64];
    for (int i = 0; i < 16; i++)
        w[i] = (uint32_t)p[4 * i] << 24 | (uint32_t)p[4 * i + 1] << 16 | (uint32_t)p[4 * i + 2] << 8 | p[4 * i + 3];
    for (int i = 16; i < 64; i++) {
        uint32_t s0 = ROR(w[i - 15], 7) ^ ROR(w[i - 15], 18) ^ (w[i - 15] >> 3);
        uint32_t s1 = ROR(w[i - 2], 17) ^ ROR(w[i - 2], 19) ^ (w[i - 2] >> 10);
        w[i] = w[i - 16] + s0 + w[i - 7] + s1;
    }
    uint32_t a = h[0], b = h[1], c = h[2], d = h[3], e = h[4], f = h[5], g = h[6], hh = h[7];
    for (int i = 0; i < 64; i++) {
        uint32_t S1 = ROR(e, 6) ^ ROR(e, 11) ^ ROR(e, 25);
        uint32_t ch = (e & f) ^ (~e & g);
        uint32_t t1 = hh + S1 + ch + K[i] + w[i];
        uint32_t S0 = ROR(a, 2) ^ ROR(a, 13) ^ ROR(a, 22);
        uint32_t mj = (a & b) ^ (a & c) ^ (b & c);
        uint32_t t2 = S0 + mj;
        hh = g; g = f; f = e; e = d + t1; d = c; c = b; b = a; a = t1 + t2;
    }
    h[0] += a; h[1] += b; h[2] += c; h[3] += d; h[4] += e; h[5] += f; h[6] += g; h[7] += hh;
}

static void sha_init(sha_t *s) {
    static const uint32_t iv[8] = {0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a,
                                   0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19};
    memcpy(s->h, iv, sizeof iv);
    s->n = 0;
    s->len = 0;
}

static void sha_update(sha_t *s, const uint8_t *d, size_t n) {
    s->len += n;
    while (n > 0) {
        size_t take = 64 - s->n;
        if (take > n) take = n;
        memcpy(s->buf + s->n, d, take);
        s->n += take; d += take; n -= take;
        if (s->n == 64) { sha_block(s->h, s->buf); s->n = 0; }
    }
}

static void sha_final(sha_t *s, uint8_t out[32]) {
    uint64_t bits = s->len * 8;
    uint8_t one = 0x80, zero = 0;
    uint64_t saved = s->len;
    sha_update(s, &one, 1);
    while (s->n != 56) sha_update(s, &zero, 1);
    uint8_t lb[8];
    for (int i = 0; i < 8; i++) lb[i] = (uint8_t)(bits >> (56 - 8 * i));
    sha_update(s, lb, 8);
    s->len = saved;
    for (int i = 0; i < 8; i++) {
        out[4 * i] = (uint8_t)(s->h[i] >> 24); out[4 * i + 1] = (uint8_t)(s->h[i] >> 16);
        out[4 * i + 2] = (uint8_t)(s->h[i] >> 8); out[4 * i + 3] = (uint8_t)s->h[i];
    }
}

/* ---------------- framing ---------------- */
static size_t frame_encode(unsigned type, unsigned flags, uint32_t seq, const uint8_t *p, size_t n, uint8_t *out) {
    out[0] = 'P'; out[1] = 'L'; out[2] = 1; out[3] = (uint8_t)type;
    out[4] = (uint8_t)(flags >> 8); out[5] = (uint8_t)flags;
    out[6] = (uint8_t)(seq >> 24); out[7] = (uint8_t)(seq >> 16); out[8] = (uint8_t)(seq >> 8); out[9] = (uint8_t)seq;
    out[10] = (uint8_t)(n >> 24); out[11] = (uint8_t)(n >> 16); out[12] = (uint8_t)(n >> 8); out[13] = (uint8_t)n;
    if (n) memcpy(out + HEADER, p, n);
    uint32_t crc = crc32_ref(out, HEADER + n);
    out[HEADER + n] = (uint8_t)(crc >> 24); out[HEADER + n + 1] = (uint8_t)(crc >> 16);
    out[HEADER + n + 2] = (uint8_t)(crc >> 8); out[HEADER + n + 3] = (uint8_t)crc;
    return HEADER + n + TRAILER;
}

static int frame_decode(const uint8_t *b, size_t n, unsigned *type, unsigned *flags, uint32_t *seq, uint32_t *plen) {
    if (n < HEADER + TRAILER) return ERR_SHORT;
    if (b[0] != 'P' || b[1] != 'L') return ERR_MAGIC;
    if (b[2] != 1) return ERR_VERSION;
    uint32_t len = (uint32_t)b[10] << 24 | (uint32_t)b[11] << 16 | (uint32_t)b[12] << 8 | b[13];
    if (len > MAX_PAYLOAD) return ERR_TOO_LARGE;
    if ((uint64_t)n != (uint64_t)HEADER + len + TRAILER) return ERR_LENGTH;
    size_t body = n - TRAILER;
    uint32_t want = (uint32_t)b[body] << 24 | (uint32_t)b[body + 1] << 16 | (uint32_t)b[body + 2] << 8 | b[body + 3];
    if (crc32_ref(b, body) != want) return ERR_CRC;
    *type = b[3];
    *flags = (unsigned)b[4] << 8 | b[5];
    *seq = (uint32_t)b[6] << 24 | (uint32_t)b[7] << 16 | (uint32_t)b[8] << 8 | b[9];
    *plen = len;
    return 0;
}

static void sas_ref(const uint8_t *h, size_t hl, const uint8_t *g, size_t gl, const uint8_t *s, size_t sl, uint8_t out[8]) {
    sha_t c;
    uint8_t d[32], l[2];
    static const uint8_t tag[16] = {'p','a','i','r','l','i','n','k','-','s','a','s','-','v','1',0};
    sha_init(&c);
    sha_update(&c, tag, 16);
    l[0] = (uint8_t)(hl >> 8); l[1] = (uint8_t)hl; sha_update(&c, l, 2); sha_update(&c, h, hl);
    l[0] = (uint8_t)(gl >> 8); l[1] = (uint8_t)gl; sha_update(&c, l, 2); sha_update(&c, g, gl);
    sha_update(&c, s, sl);
    sha_final(&c, d);
    uint32_t code = ((uint32_t)d[0] << 24 | (uint32_t)d[1] << 16 | (uint32_t)d[2] << 8 | d[3]) % 1000000u;
    out[0] = (uint8_t)(code >> 24); out[1] = (uint8_t)(code >> 16); out[2] = (uint8_t)(code >> 8); out[3] = (uint8_t)code;
    for (int i = 0; i < 4; i++) out[4 + i] = d[4 + i] % 64;
}

/* ---------------- CLI plumbing ---------------- */
static int hexval(int c) {
    if (c >= '0' && c <= '9') return c - '0';
    if (c >= 'a' && c <= 'f') return c - 'a' + 10;
    if (c >= 'A' && c <= 'F') return c - 'A' + 10;
    return -1;
}

static uint8_t *parse_hex(const char *s, size_t *n) {
    if (strcmp(s, "-") == 0) { *n = 0; return (uint8_t *)malloc(1); }
    size_t len = strlen(s);
    if (len % 2) { *n = (size_t)-1; return NULL; }
    uint8_t *o = (uint8_t *)malloc(len / 2 + 1);
    for (size_t i = 0; i < len / 2; i++) {
        int a = hexval(s[2 * i]), b = hexval(s[2 * i + 1]);
        if (a < 0 || b < 0) { free(o); *n = (size_t)-1; return NULL; }
        o[i] = (uint8_t)(a << 4 | b);
    }
    *n = len / 2;
    return o;
}

static void print_hex(const uint8_t *d, size_t n) {
    if (n == 0) { fputs("-", stdout); return; }
    for (size_t i = 0; i < n; i++) printf("%02x", d[i]);
}

int main(void) {
    crc_init();
    char *line = NULL;
    size_t cap = 0;
    ssize_t got;
    while ((got = getline(&line, &cap, stdin)) > 0) {
        char *tok[8];
        int nt = 0;
        for (char *p = strtok(line, " \r\n"); p && nt < 8; p = strtok(NULL, " \r\n")) tok[nt++] = p;
        if (nt == 0) continue;
        size_t n1 = 0, n2 = 0, n3 = 0;
        if (!strcmp(tok[0], "crc32") && nt == 2) {
            uint8_t *d = parse_hex(tok[1], &n1);
            printf("%08x\n", crc32_ref(d, n1));
            free(d);
        } else if (!strcmp(tok[0], "sha256") && nt == 2) {
            uint8_t *d = parse_hex(tok[1], &n1), o[32];
            sha_t s; sha_init(&s); sha_update(&s, d, n1); sha_final(&s, o);
            print_hex(o, 32); puts("");
            free(d);
        } else if (!strcmp(tok[0], "sha256s") && nt == 3) {
            size_t chunk = (size_t)strtoul(tok[1], NULL, 10);
            if (chunk == 0) chunk = 1;
            uint8_t *d = parse_hex(tok[2], &n1), o[32];
            sha_t s; sha_init(&s);
            for (size_t off = 0; off < n1; off += chunk) sha_update(&s, d + off, (n1 - off < chunk) ? n1 - off : chunk);
            sha_final(&s, o);
            print_hex(o, 32); puts("");
            free(d);
        } else if (!strcmp(tok[0], "frame") && nt == 5) {
            uint8_t *p = parse_hex(tok[4], &n1);
            uint8_t *out = (uint8_t *)malloc(n1 + HEADER + TRAILER);
            size_t m = frame_encode((unsigned)strtoul(tok[1], NULL, 10), (unsigned)strtoul(tok[2], NULL, 10),
                                    (uint32_t)strtoul(tok[3], NULL, 10), p, n1, out);
            print_hex(out, m); puts("");
            free(p); free(out);
        } else if (!strcmp(tok[0], "decode") && nt == 2) {
            uint8_t *b = parse_hex(tok[1], &n1);
            unsigned ty = 0, fl = 0; uint32_t seq = 0, pl = 0;
            int r = frame_decode(b, n1, &ty, &fl, &seq, &pl);
            if (r) printf("err %d\n", r);
            else { printf("ok %u %u %u ", ty, fl, seq); print_hex(b + HEADER, pl); puts(""); }
            free(b);
        } else if (!strcmp(tok[0], "sas") && nt == 4) {
            uint8_t *h = parse_hex(tok[1], &n1), *g = parse_hex(tok[2], &n2), *s = parse_hex(tok[3], &n3), o[8];
            sas_ref(h, n1, g, n2, s, n3, o);
            print_hex(o, 8); puts("");
            free(h); free(g); free(s);
        } else {
            puts("error");
        }
    }
    free(line);
    return 0;
}
