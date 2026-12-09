// ============================================================
//  MineKaggle v4 - relief.cpp   (C++17, std only)
//  Stage 3: turns the column map of the spawn region into a hill-shaded relief
//  map (bilinear height field, Lambert + slope shading, bathymetry, contour lines,
//  chunk grid).  Called from Python through ctypes; returns raw RGB.
//  Build:  g++ -O2 -std=c++17 -shared -fPIC relief.cpp
// ============================================================
#include <algorithm>
#include <cmath>
#include <cstdint>
#include <vector>

namespace {

template <typename T>
struct Grid {
    int w, h;
    std::vector<T> d;
    Grid(int w_, int h_) : w(w_), h(h_), d(static_cast<size_t>(w_) * h_) {}
    T& at(int x, int z) { return d[static_cast<size_t>(x) * h + z]; }
    const T& at(int x, int z) const { return d[static_cast<size_t>(x) * h + z]; }
    int cx(int x) const { return std::min(std::max(x, 0), w - 1); }
    int cz(int z) const { return std::min(std::max(z, 0), h - 1); }
};

struct Rgb { float r, g, b; };
const Rgb BIOME[8] = {{36, 78, 160}, {222, 208, 140}, {120, 180, 70}, {46, 124, 50},
                      {232, 200, 110}, {232, 240, 245}, {130, 130, 135}, {40, 100, 80}};

float sampleH(const Grid<float>& g, float x, float z) {
    x = std::min(std::max(x, 0.f), g.w - 1.001f);
    z = std::min(std::max(z, 0.f), g.h - 1.001f);
    int xi = static_cast<int>(x), zi = static_cast<int>(z);
    float fx = x - xi, fz = z - zi;
    float a = g.at(xi, zi), b = g.at(xi + 1, zi), c = g.at(xi, zi + 1), d = g.at(xi + 1, zi + 1);
    return (a + (b - a) * fx) * (1 - fz) + (c + (d - c) * fx) * fz;
}

}  // namespace

extern "C" {

int relief_abi() { return 2; }

/* cols: w*h columns, 3 bytes each (height, biome, top block), index x*h+z.
   rgb : (w*scale) * (h*scale) * 3 bytes, row = z, column = x. */
int render_relief(int w, int h, int scale, const uint8_t* cols, uint8_t* rgb) {
    if (w < 2 || h < 2 || scale < 1) return -1;
    Grid<float> H(w, h);
    Grid<uint8_t> B(w, h);
    for (int x = 0; x < w; x++)
        for (int z = 0; z < h; z++) {
            const uint8_t* c = cols + (static_cast<size_t>(x) * h + z) * 3;
            H.at(x, z) = c[0];
            B.at(x, z) = std::min<int>(c[1], 7);
        }
    const int W = w * scale, Hh = h * scale;
    const float lx = -0.55f, lz = -0.65f, ly = 0.52f;  // light from the north-west, above
    const float ll = std::sqrt(lx * lx + lz * lz + ly * ly);
    for (int oz = 0; oz < Hh; oz++) {
        for (int ox = 0; ox < W; ox++) {
            float fx = (ox + 0.5f) / scale - 0.5f, fz = (oz + 0.5f) / scale - 0.5f;
            float hc = sampleH(H, fx, fz);
            float dx = sampleH(H, fx + 0.5f, fz) - sampleH(H, fx - 0.5f, fz);
            float dz = sampleH(H, fx, fz + 0.5f) - sampleH(H, fx, fz - 0.5f);
            float nx = -dx * 1.6f, nz = -dz * 1.6f, ny = 1.0f, nl = std::sqrt(nx * nx + nz * nz + ny * ny);
            float lam = std::max(0.f, (nx * lx + nz * lz + ny * ly) / (nl * ll));
            int bx = H.cx(static_cast<int>(std::lround(fx))), bz = H.cz(static_cast<int>(std::lround(fz)));
            Rgb c = BIOME[B.at(bx, bz)];
            float k = 0.45f + 0.9f * lam;
            if (B.at(bx, bz) == 0) {  // bathymetry: deeper water is darker
                float depth = std::max(0.f, 22.f - hc);
                k = (1.05f - std::min(0.55f, depth * 0.045f)) * (0.9f + 0.15f * lam);
            } else {
                k *= 0.8f + 0.5f * std::min(1.f, std::max(0.f, (hc - 18.f) / 40.f));
                if (std::fmod(hc, 4.0f) < 0.18f * (nl > 1.2f ? 1.f : 0.5f)) k *= 0.82f;  // contour lines
            }
            if (scale >= 4 && (((ox / scale) & 15) == 0 || ((oz / scale) & 15) == 0) && ((ox % scale) == 0 || (oz % scale) == 0)) k *= 0.9f;  // chunk grid
            uint8_t* o = rgb + (static_cast<size_t>(oz) * W + ox) * 3;
            o[0] = static_cast<uint8_t>(std::min(255.f, c.r * k));
            o[1] = static_cast<uint8_t>(std::min(255.f, c.g * k));
            o[2] = static_cast<uint8_t>(std::min(255.f, c.b * k));
        }
    }
    return 0;
}

}  // extern "C"
