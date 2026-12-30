// GPU 面积平均缩放：EGL 无窗口上下文 + OpenGL ES 3.1 计算着色器。
// 全部经 dlopen 加载，没有 GPU / 驱动时返回失败，调用方走 CPU。整数运算，结果应与 CPU 内核逐字节一致。
#include <EGL/egl.h>
#include <EGL/eglext.h>
#include <GLES3/gl31.h>
#include <dlfcn.h>
#include <pthread.h>
#include <stddef.h>
#include <stdint.h>
#include <string.h>

namespace {

#define EGL_FUNCTIONS(F) F(eglGetProcAddress) F(eglInitialize) F(eglChooseConfig) F(eglCreateContext) F(eglMakeCurrent) F(eglBindAPI)
#define GL_FUNCTIONS(F)                                                                                             \
    F(glGetString) F(glGetError) F(glCreateShader) F(glShaderSource) F(glCompileShader) F(glGetShaderiv)            \
    F(glCreateProgram) F(glAttachShader) F(glLinkProgram) F(glGetProgramiv) F(glUseProgram) F(glGenBuffers)         \
    F(glBindBuffer) F(glBindBufferBase) F(glBufferData) F(glBufferSubData) F(glUniform4ui) F(glGetUniformLocation)  \
    F(glDispatchCompute) F(glMemoryBarrier) F(glMapBufferRange) F(glUnmapBuffer)

#define DECLARE(name) decltype(&::name) p_##name = nullptr;
EGL_FUNCTIONS(DECLARE)
GL_FUNCTIONS(DECLARE)
#undef DECLARE

const char* kShader = R"(#version 310 es
layout(local_size_x = 8, local_size_y = 8) in;
layout(std430, binding = 0) readonly buffer Src { uint src[]; };
layout(std430, binding = 1) writeonly buffer Dst { uint dst[]; };
uniform uvec4 size; // sw, sh, dw, dh
void main() {
    uvec2 p = gl_GlobalInvocationID.xy;
    if (p.x >= size.z || p.y >= size.w) return;
    uint x0 = p.x * size.x / size.z, x1 = max((p.x + 1u) * size.x / size.z, x0 + 1u);
    uint y0 = p.y * size.y / size.w, y1 = max((p.y + 1u) * size.y / size.w, y0 + 1u);
    uvec3 sum = uvec3(0u);
    for (uint y = y0; y < y1; ++y)
        for (uint x = x0; x < x1; ++x) {
            uint v = src[y * size.x + x];
            sum += uvec3(v & 255u, (v >> 8) & 255u, (v >> 16) & 255u);
        }
    uvec3 c = sum / ((x1 - x0) * (y1 - y0));
    dst[p.y * size.z + p.x] = c.x | (c.y << 8) | (c.z << 16) | 0xFF000000u;
})";

struct Gpu {
    EGLDisplay display = EGL_NO_DISPLAY;
    EGLContext context = EGL_NO_CONTEXT;
    GLuint program = 0, buffers[2] = {0, 0};
    GLint size_location = -1;
    size_t capacity[2] = {0, 0};
    bool ready = false;
};
Gpu g;
pthread_mutex_t g_lock = PTHREAD_MUTEX_INITIALIZER;

bool load() {
    void* egl = dlopen("libEGL.so.1", RTLD_NOW | RTLD_LOCAL);
    if (!egl) return false;
#define LOAD_EGL(name)                                                 \
    p_##name = reinterpret_cast<decltype(p_##name)>(dlsym(egl, #name)); \
    if (!p_##name) return false;
    EGL_FUNCTIONS(LOAD_EGL)
#undef LOAD_EGL
#define LOAD_GL(name)                                                     \
    p_##name = reinterpret_cast<decltype(p_##name)>(p_eglGetProcAddress(#name)); \
    if (!p_##name) return false;
    GL_FUNCTIONS(LOAD_GL)
#undef LOAD_GL
    return true;
}

void unbind() { p_eglMakeCurrent(g.display, EGL_NO_SURFACE, EGL_NO_SURFACE, EGL_NO_CONTEXT); }

bool bind() { return p_eglBindAPI(EGL_OPENGL_ES_API) && p_eglMakeCurrent(g.display, EGL_NO_SURFACE, EGL_NO_SURFACE, g.context); }

bool start() {
    if (!load()) return false;
    auto platform = reinterpret_cast<PFNEGLGETPLATFORMDISPLAYEXTPROC>(p_eglGetProcAddress("eglGetPlatformDisplayEXT"));
    if (!platform) return false;
    g.display = platform(EGL_PLATFORM_SURFACELESS_MESA, EGL_DEFAULT_DISPLAY, nullptr);
    if (g.display == EGL_NO_DISPLAY || !p_eglInitialize(g.display, nullptr, nullptr) || !p_eglBindAPI(EGL_OPENGL_ES_API)) return false;
    const EGLint want[] = {EGL_RENDERABLE_TYPE, EGL_OPENGL_ES3_BIT, EGL_SURFACE_TYPE, 0, EGL_NONE};
    EGLConfig config;
    EGLint found = 0;
    if (!p_eglChooseConfig(g.display, want, &config, 1, &found) || !found) return false;
    const EGLint version[] = {EGL_CONTEXT_MAJOR_VERSION, 3, EGL_CONTEXT_MINOR_VERSION, 1, EGL_NONE};
    g.context = p_eglCreateContext(g.display, config, EGL_NO_CONTEXT, version);
    if (g.context == EGL_NO_CONTEXT || !bind()) return false;
    GLuint shader = p_glCreateShader(GL_COMPUTE_SHADER);
    p_glShaderSource(shader, 1, &kShader, nullptr);
    p_glCompileShader(shader);
    GLint ok = 0;
    p_glGetShaderiv(shader, GL_COMPILE_STATUS, &ok);
    if (!ok) return false;
    g.program = p_glCreateProgram();
    p_glAttachShader(g.program, shader);
    p_glLinkProgram(g.program);
    p_glGetProgramiv(g.program, GL_LINK_STATUS, &ok);
    if (!ok) return false;
    g.size_location = p_glGetUniformLocation(g.program, "size");
    p_glGenBuffers(2, g.buffers);
    return true;
}

}  // namespace

// 返回 1 表示可用；name 收到显卡名称。
extern "C" int nb_gpu_init(char* name, size_t length) {
    pthread_mutex_lock(&g_lock);
    if (!g.ready) {
        g.ready = start();
    }
    if (g.ready && name && length && bind()) {
        const char* renderer = reinterpret_cast<const char*>(p_glGetString(GL_RENDERER));
        strncpy(name, renderer ? renderer : "unknown", length - 1);
        name[length - 1] = 0;
    }
    if (g.context != EGL_NO_CONTEXT) unbind();
    pthread_mutex_unlock(&g_lock);
    return g.ready;
}

extern "C" int nb_gpu_resize(const uint8_t* src, uint32_t sw, uint32_t sh, uint32_t dw, uint32_t dh, uint8_t* out) {
    pthread_mutex_lock(&g_lock);
    int done = 0;
    if (g.ready && bind()) {
        while (p_glGetError() != GL_NO_ERROR) {
        }
        const size_t bytes[2] = {size_t(sw) * sh * 4, size_t(dw) * dh * 4};
        for (int i = 0; i < 2; ++i) {
            p_glBindBuffer(GL_SHADER_STORAGE_BUFFER, g.buffers[i]);
            if (g.capacity[i] != bytes[i]) {
                p_glBufferData(GL_SHADER_STORAGE_BUFFER, bytes[i], nullptr, i ? GL_DYNAMIC_READ : GL_STREAM_DRAW);
                g.capacity[i] = bytes[i];
            }
            if (!i) p_glBufferSubData(GL_SHADER_STORAGE_BUFFER, 0, bytes[0], src);
            p_glBindBufferBase(GL_SHADER_STORAGE_BUFFER, i, g.buffers[i]);
        }
        p_glUseProgram(g.program);
        p_glUniform4ui(g.size_location, sw, sh, dw, dh);
        p_glDispatchCompute((dw + 7) / 8, (dh + 7) / 8, 1);
        p_glMemoryBarrier(GL_BUFFER_UPDATE_BARRIER_BIT);
        p_glBindBuffer(GL_SHADER_STORAGE_BUFFER, g.buffers[1]);
        void* mapped = p_glMapBufferRange(GL_SHADER_STORAGE_BUFFER, 0, bytes[1], GL_MAP_READ_BIT);
        if (mapped) {
            memcpy(out, mapped, bytes[1]);
            done = p_glUnmapBuffer(GL_SHADER_STORAGE_BUFFER) && p_glGetError() == GL_NO_ERROR;
        }
        unbind();
    }
    pthread_mutex_unlock(&g_lock);
    return done;
}
