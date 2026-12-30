// 编译 C++ 像素内核（g++ / MinGW g++）。不链接 libstdc++，保持单文件可执行。
fn main() {
    println!("cargo:rerun-if-changed=native/pixels.cpp");
    cc::Build::new()
        .cpp(true)
        .cpp_link_stdlib(None)
        .std("c++17")
        .opt_level(3)
        .flag_if_supported("-fno-exceptions")
        .flag_if_supported("-fno-rtti")
        // 函数内静态变量只做幂等的指令集选择，不引入 libstdc++ 的守卫
        .flag_if_supported("-fno-threadsafe-statics")
        .file("native/pixels.cpp")
        .compile("nimbus_pixels");
}
