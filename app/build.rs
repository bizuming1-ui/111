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

fn main() {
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
