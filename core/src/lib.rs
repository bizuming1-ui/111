//! Nimbus 精度与决策引擎：纯逻辑、无系统调用。
//! Linux / Windows 程序与浏览器模拟器（WASM）编译的是同一份代码。
pub mod align;
pub mod geom;
pub mod image;
pub mod patch;
pub mod pjpeg;
pub mod policy;
pub mod target;
pub mod text;
pub mod ws;
pub mod qwen;
pub mod safety;
pub mod space;
pub mod lenient;
pub mod prompt;
pub mod ril;
