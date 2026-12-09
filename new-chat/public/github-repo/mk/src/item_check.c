/* item_check.c - v10: independent C implementation of the sprite extruder's side-wall enumeration (the geometry behind every 3-D item).
   Prints FNV-1a over 64 pseudo-random 16x16 masks; Python and the page's JS must print the same 8 hex digits. */
#include <stdio.h>
#include <stdint.h>
static uint32_t H = 0x811c9dc5u;
static void fnv(uint32_t v) { H ^= (v & 255u); H *= 16777619u; }
int main(void) {
    uint32_t st = 12345u;
    for (int k = 0; k < 64; k++) {
        unsigned char m[256]; int n = 0;
        for (int i = 0; i < 256; i++) { st = st * 1664525u + 1013904223u; m[i] = (unsigned char)(((st >> 16) & 3u) != 0u); n += m[i]; }
        int s[256 * 4 * 3], c = 0;
        for (int y = 0; y < 16; y++) for (int x = 0; x < 16; x++) {
            if (!m[y * 16 + x]) continue;
            if (x == 0  || !m[y * 16 + x - 1]) { s[c++] = x; s[c++] = y; s[c++] = 0; }
            if (x == 15 || !m[y * 16 + x + 1]) { s[c++] = x; s[c++] = y; s[c++] = 1; }
            if (y == 0  || !m[(y - 1) * 16 + x]) { s[c++] = x; s[c++] = y; s[c++] = 2; }
            if (y == 15 || !m[(y + 1) * 16 + x]) { s[c++] = x; s[c++] = y; s[c++] = 3; }
        }
        int ns = c / 3;
        fnv((uint32_t)(n & 255)); fnv((uint32_t)((n >> 8) & 255)); fnv((uint32_t)(ns & 255)); fnv((uint32_t)((ns >> 8) & 255));
        for (int i = 0; i < c; i++) fnv((uint32_t)s[i]);
    }
    printf("%08x\n", H);
    return 0;
}
