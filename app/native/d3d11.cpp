// Windows GPU 面积平均缩放：Direct3D 11 计算着色器（AMD Radeon 780M 等任何 FL11 显卡）。
// 接口与 Linux 版 gpu.cpp 相同。d3d11.dll / d3dcompiler_47.dll 运行时加载，不可用时返回失败，调用方走 CPU。
// 整数运算，结果应与 CPU 内核逐字节一致（由 Rust 侧实测确认后才启用）。
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <d3d11.h>
#include <d3dcompiler.h>
#include <stddef.h>
#include <stdint.h>
#include <string.h>

namespace {

const char kShader[] = R"(
StructuredBuffer<uint> src : register(t0);
RWStructuredBuffer<uint> dst : register(u0);
cbuffer Size : register(b0) { uint sw, sh, dw, dh; };
[numthreads(8, 8, 1)]
void main(uint3 id : SV_DispatchThreadID) {
    uint2 p = id.xy;
    if (p.x >= dw || p.y >= dh) return;
    uint x0 = p.x * sw / dw, x1 = max((p.x + 1u) * sw / dw, x0 + 1u);
    uint y0 = p.y * sh / dh, y1 = max((p.y + 1u) * sh / dh, y0 + 1u);
    uint3 sum = uint3(0u, 0u, 0u);
    for (uint y = y0; y < y1; ++y)
        for (uint x = x0; x < x1; ++x) {
            uint v = src[y * sw + x];
            sum += uint3(v & 255u, (v >> 8) & 255u, (v >> 16) & 255u);
        }
    uint3 c = sum / ((x1 - x0) * (y1 - y0));
    dst[p.y * dw + p.x] = c.x | (c.y << 8) | (c.z << 16) | 0xFF000000u;
}
)";

struct Gpu {
    ID3D11Device* device = nullptr;
    ID3D11DeviceContext* context = nullptr;
    ID3D11ComputeShader* shader = nullptr;
    ID3D11Buffer* constants = nullptr;
    ID3D11Buffer* input = nullptr;
    ID3D11Buffer* output = nullptr;
    ID3D11Buffer* staging = nullptr;
    ID3D11ShaderResourceView* input_view = nullptr;
    ID3D11UnorderedAccessView* output_view = nullptr;
    size_t input_bytes = 0, output_bytes = 0;
    bool tried = false, ready = false;
};
Gpu g;
SRWLOCK g_lock = SRWLOCK_INIT;

template <class T> void drop(T*& p) {
    if (p) p->Release();
    p = nullptr;
}

template <class F> F proc(const char* dll, const char* name) {
    HMODULE module = LoadLibraryExA(dll, nullptr, LOAD_LIBRARY_SEARCH_SYSTEM32);
    return module ? reinterpret_cast<F>(reinterpret_cast<void*>(GetProcAddress(module, name))) : nullptr;
}

bool start() {
    auto create = proc<PFN_D3D11_CREATE_DEVICE>("d3d11.dll", "D3D11CreateDevice");
    auto compile = proc<pD3DCompile>("d3dcompiler_47.dll", "D3DCompile");
    if (!create || !compile) return false;
    const D3D_FEATURE_LEVEL want = D3D_FEATURE_LEVEL_11_0;
    if (FAILED(create(nullptr, D3D_DRIVER_TYPE_HARDWARE, nullptr, 0, &want, 1, D3D11_SDK_VERSION, &g.device, nullptr, &g.context))) return false;
    ID3DBlob* code = nullptr;
    ID3DBlob* errors = nullptr;
    const HRESULT compiled = compile(kShader, sizeof(kShader) - 1, nullptr, nullptr, nullptr, "main", "cs_5_0", D3DCOMPILE_OPTIMIZATION_LEVEL3, 0, &code, &errors);
    drop(errors);
    if (FAILED(compiled) || !code) return false;
    const HRESULT made = g.device->CreateComputeShader(code->GetBufferPointer(), code->GetBufferSize(), nullptr, &g.shader);
    drop(code);
    if (FAILED(made)) return false;
    D3D11_BUFFER_DESC d = {};
    d.ByteWidth = 16;
    d.Usage = D3D11_USAGE_DEFAULT;
    d.BindFlags = D3D11_BIND_CONSTANT_BUFFER;
    return SUCCEEDED(g.device->CreateBuffer(&d, nullptr, &g.constants));
}

bool reserve_input(size_t bytes) {
    if (g.input_bytes == bytes) return true;
    drop(g.input_view);
    drop(g.input);
    g.input_bytes = 0;
    D3D11_BUFFER_DESC d = {};
    d.ByteWidth = static_cast<UINT>(bytes);
    d.Usage = D3D11_USAGE_DYNAMIC;
    d.BindFlags = D3D11_BIND_SHADER_RESOURCE;
    d.CPUAccessFlags = D3D11_CPU_ACCESS_WRITE;
    d.MiscFlags = D3D11_RESOURCE_MISC_BUFFER_STRUCTURED;
    d.StructureByteStride = 4;
    if (FAILED(g.device->CreateBuffer(&d, nullptr, &g.input))) return false;
    if (FAILED(g.device->CreateShaderResourceView(g.input, nullptr, &g.input_view))) return false;
    g.input_bytes = bytes;
    return true;
}

bool reserve_output(size_t bytes) {
    if (g.output_bytes == bytes) return true;
    drop(g.output_view);
    drop(g.output);
    drop(g.staging);
    g.output_bytes = 0;
    D3D11_BUFFER_DESC d = {};
    d.ByteWidth = static_cast<UINT>(bytes);
    d.Usage = D3D11_USAGE_DEFAULT;
    d.BindFlags = D3D11_BIND_UNORDERED_ACCESS;
    d.MiscFlags = D3D11_RESOURCE_MISC_BUFFER_STRUCTURED;
    d.StructureByteStride = 4;
    if (FAILED(g.device->CreateBuffer(&d, nullptr, &g.output))) return false;
    if (FAILED(g.device->CreateUnorderedAccessView(g.output, nullptr, &g.output_view))) return false;
    d.Usage = D3D11_USAGE_STAGING;
    d.BindFlags = 0;
    d.MiscFlags = 0;
    d.StructureByteStride = 0;
    d.CPUAccessFlags = D3D11_CPU_ACCESS_READ;
    if (FAILED(g.device->CreateBuffer(&d, nullptr, &g.staging))) return false;
    g.output_bytes = bytes;
    return true;
}

bool ensure() {
    if (!g.tried) {
        g.tried = true;
        g.ready = start();
    }
    return g.ready;
}

void adapter_name(char* out, size_t length) {
    // {54ec77fa-1377-44e6-8c32-88fd5f44c84c}
    const GUID iid_dxgi_device = {0x54ec77fa, 0x1377, 0x44e6, {0x8c, 0x32, 0x88, 0xfd, 0x5f, 0x44, 0xc8, 0x4c}};
    strncpy(out, "Direct3D 11 device", length - 1);
    out[length - 1] = 0;
    IDXGIDevice* device = nullptr;
    IDXGIAdapter* adapter = nullptr;
    DXGI_ADAPTER_DESC desc;
    if (SUCCEEDED(g.device->QueryInterface(iid_dxgi_device, reinterpret_cast<void**>(&device))) && SUCCEEDED(device->GetAdapter(&adapter)) &&
        SUCCEEDED(adapter->GetDesc(&desc))) {
        WideCharToMultiByte(CP_UTF8, 0, desc.Description, -1, out, static_cast<int>(length), nullptr, nullptr);
        out[length - 1] = 0;
    }
    drop(adapter);
    drop(device);
}

}  // namespace

// 返回 1 表示可用；name 收到显卡名称。
extern "C" int nb_gpu_init(char* name, size_t length) {
    AcquireSRWLockExclusive(&g_lock);
    const bool ok = ensure();
    if (ok && name && length) adapter_name(name, length);
    ReleaseSRWLockExclusive(&g_lock);
    return ok;
}

extern "C" int nb_gpu_resize(const uint8_t* src, uint32_t sw, uint32_t sh, uint32_t dw, uint32_t dh, uint8_t* out) {
    const size_t in_bytes = size_t(sw) * sh * 4, out_bytes = size_t(dw) * dh * 4;
    // D3D11 单个缓冲区与线程组数量的上限
    if (!in_bytes || !out_bytes || in_bytes > (128u << 20) || out_bytes > (128u << 20)) return 0;
    AcquireSRWLockExclusive(&g_lock);
    int done = 0;
    if (ensure() && reserve_input(in_bytes) && reserve_output(out_bytes)) {
        D3D11_MAPPED_SUBRESOURCE mapped;
        if (SUCCEEDED(g.context->Map(g.input, 0, D3D11_MAP_WRITE_DISCARD, 0, &mapped))) {
            memcpy(mapped.pData, src, in_bytes);
            g.context->Unmap(g.input, 0);
            const UINT size[4] = {sw, sh, dw, dh};
            g.context->UpdateSubresource(g.constants, 0, nullptr, size, 0, 0);
            g.context->CSSetShader(g.shader, nullptr, 0);
            g.context->CSSetConstantBuffers(0, 1, &g.constants);
            g.context->CSSetShaderResources(0, 1, &g.input_view);
            g.context->CSSetUnorderedAccessViews(0, 1, &g.output_view, nullptr);
            g.context->Dispatch((dw + 7) / 8, (dh + 7) / 8, 1);
            g.context->CopyResource(g.staging, g.output);
            if (SUCCEEDED(g.context->Map(g.staging, 0, D3D11_MAP_READ, 0, &mapped))) {
                memcpy(out, mapped.pData, out_bytes);
                g.context->Unmap(g.staging, 0);
                done = 1;
            }
        }
    }
    // 显卡被重置或移除：此后一直走 CPU
    if (g.ready && FAILED(g.device->GetDeviceRemovedReason())) g.ready = false;
    ReleaseSRWLockExclusive(&g_lock);
    return done;
}
