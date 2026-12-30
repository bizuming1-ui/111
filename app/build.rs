// 把仓库里的 ui/、skills/、agents/、catalog/ 编进 exe：单文件分发，界面与原版逐字节一致。
use std::{env, fs, path::Path};

fn walk(dir: &Path, root: &Path, out: &mut String) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    let mut entries: Vec<_> = entries.flatten().map(|e| e.path()).collect();
    entries.sort();
    for p in entries {
        if p.is_dir() {
            walk(&p, root, out);
        } else {
            let rel = p.strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/");
            out.push_str(&format!("(\"{rel}\", include_bytes!(r\"{}\")),\n", p.display()));
        }
    }
}

fn native() {
    let target = env::var("CARGO_CFG_TARGET_OS");
    // Windows：Direct3D 11 GPU 缩放（运行时加载系统 DLL，不增加链接依赖）；截屏与输入沿用原后端
    if target.as_deref() == Ok("windows") {
        println!("cargo:rerun-if-changed=native/d3d11.cpp");
        cc::Build::new()
            .cpp(true)
            .cpp_link_stdlib(None)
            .std("c++17")
            .opt_level(3)
            .flag_if_supported("-fno-exceptions")
            .flag_if_supported("-fno-rtti")
            .flag_if_supported("-fno-threadsafe-statics")
            .file("native/d3d11.cpp")
            .compile("nimbus_gpu");
        return;
    }
    // X11 / EGL 的 C++ 代码只给 Linux 目标编译
    if target.as_deref() != Ok("linux") {
        return;
    }
    println!("cargo:rerun-if-changed=native/x11.cpp");
    cc::Build::new()
        .cpp(true)
        .cpp_link_stdlib(None)
        .std("c++17")
        .opt_level(3)
        .flag_if_supported("-fno-exceptions")
        .flag_if_supported("-fno-rtti")
        .flag_if_supported("-fno-threadsafe-statics")
        .file("native/x11.cpp")
        .compile("nimbus_native");
    println!("cargo:rerun-if-changed=native/gpu.cpp");
    cc::Build::new()
        .cpp(true)
        .cpp_link_stdlib(None)
        .std("c++17")
        .opt_level(3)
        .flag_if_supported("-fno-exceptions")
        .flag_if_supported("-fno-rtti")
        .flag_if_supported("-fno-threadsafe-statics")
        .file("native/gpu.cpp")
        .compile("nimbus_gpu");
    println!("cargo:rerun-if-changed=native/jpeg.cpp");
    cc::Build::new()
        .cpp(true)
        .cpp_link_stdlib(None)
        .std("c++17")
        .opt_level(3)
        .flag_if_supported("-fno-exceptions")
        .flag_if_supported("-fno-rtti")
        .file("native/jpeg.cpp")
        .compile("nimbus_jpeg");
    for lib in ["xcb", "xcb-shm", "xcb-xtest", "dl", "turbojpeg"] {
        println!("cargo:rustc-link-lib={lib}");
    }
}

fn main() {
    native();
    let manifest = env::var("CARGO_MANIFEST_DIR").unwrap();
    let root = Path::new(&manifest).parent().unwrap();
    let mut out = String::from("pub static ASSETS: &[(&str, &[u8])] = &[\n");
    for dir in ["ui", "skills", "agents", "catalog", "workbench/web"] {
        walk(&root.join(dir), root, &mut out);
        println!("cargo:rerun-if-changed={}", root.join(dir).display());
    }
    out.push_str("];\n");
    assert!(out.contains("ui/index.html"), "ui/index.html not found: run the build inside the full repository");
    fs::write(Path::new(&env::var("OUT_DIR").unwrap()).join("assets.rs"), out).unwrap();
}
