[package]
name = "nimbus"
version.workspace = true
edition.workspace = true
build = "build.rs"

[dependencies]
nimbus-core = { path = "../core" }
serde_json = { version = "1", features = ["preserve_order"] }
base64 = "0.22"
jpeg-encoder = { version = "0.6", features = ["simd"] }

[target.'cfg(windows)'.dependencies]
windows = { version = "0.62", features = [
  "Win32_Foundation", "Win32_Graphics_Gdi", "Win32_Graphics_Direct3D", "Win32_Graphics_Direct3D11", "Win32_Graphics_Dxgi", "Win32_Graphics_Dxgi_Common",
  "Win32_System_Console", "Win32_System_Pipes", "Win32_Security", "Win32_Graphics_Dwm", "Win32_Media", "Win32_Networking_WinHttp",
  "Win32_Security_Cryptography", "Win32_System_Com", "Win32_System_DataExchange", "Win32_System_Memory",
  "Win32_System_Ole", "Win32_System_Power", "Win32_System_Registry", "Win32_System_SystemInformation", "Win32_System_Threading", "Win32_System_Variant", "Win32_System_LibraryLoader",
  "Win32_UI_Accessibility", "Win32_UI_HiDpi", "Win32_UI_Input_KeyboardAndMouse", "Win32_UI_Shell", "Win32_UI_WindowsAndMessaging",
] }
