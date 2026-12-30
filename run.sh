#!/usr/bin/env bash
# Nimbus 8（Rust · Qwen3.8-Flash）一条命令：拉取最新代码 → 校验完整 → 编译 → 启动（WSL2 / Linux，不需要 PowerShell）
#
#   curl -fsSL https://raw.githubusercontent.com/bizuming1-ui/111/main/run.sh | bash                 # 原生 Linux 版
#   curl -fsSL https://raw.githubusercontent.com/bizuming1-ui/111/main/run.sh | bash -s -- windows   # 在 WSL2 里编译并启动 Windows 版（操控 Windows 桌面）
#
# 之后的参数原样传给 nimbus：selftest [次数] · probe · bench（性能实测）· check（只校验并跑测试，不启动）
# 环境变量：DASHSCOPE_API_KEY（不填则首次运行时提示粘贴一次）
#   NIMBUS_DIR=~/nimbus-111   NIMBUS_SCREEN=1600x900（Linux 桌面分辨率）
#   NIMBUS_DESKTOP=nested|current（默认：WSL / Wayland 用独立桌面，原生 X11 直接用当前桌面）
#   NIMBUS_SKIP_VERIFY=1（跳过文件完整性校验）
#   NIMBUS_KEEP_SETTINGS=1（保留界面里的速度设置；默认按“满血档”--unleashed 启动）
#   NIMBUS_GPU=off（禁用 GPU 缩放） NIMBUS_STANDBY=off（禁用待机连接保温）
#   NIMBUS_CAPTURE=full（Windows 版关闭增量截屏，每帧整屏拷贝）
#   NIMBUS_PORTABLE=1（Windows 版不按本机 CPU 指令集编译；要把 exe 拷到别的电脑时用）
set -euo pipefail

say() { printf '\033[36m  * %s\033[0m\n' "$*"; }
die() { printf '\033[31m  ! %s\033[0m\n' "$*" >&2; exit 1; }
is_wsl() { grep -qi microsoft /proc/version 2>/dev/null; }

apt_need() {
    local missing=()
    for p in "$@"; do dpkg -s "$p" >/dev/null 2>&1 || missing+=("$p"); done
    [ ${#missing[@]} -eq 0 ] && return 0
    command -v apt-get >/dev/null || die "请先安装：${missing[*]}"
    say "安装系统依赖：${missing[*]}（需要 sudo 密码）"
    sudo apt-get update -qq
    sudo DEBIAN_FRONTEND=noninteractive apt-get install -y -qq --no-install-recommends "${missing[@]}"
}

ensure_rust() {
    export PATH="$HOME/.cargo/bin:$PATH"
    if ! command -v rustup >/dev/null; then
        say "安装 Rust（rustup）"
        curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal
    fi
    # Rust 2024 let-chains 需要 1.88+
    local minor
    minor=$(rustc -V 2>/dev/null | sed -E 's/rustc 1\.([0-9]+).*/\1/' || echo 0)
    if [ "${minor:-0}" -lt 88 ] 2>/dev/null; then rustup toolchain install stable --profile minimal && rustup default stable; fi
}

# 与网页“浏览器模拟器”一致的指纹：忽略回车符与结尾空行
fingerprint() { printf '%s' "$(tr -d '\r' < "$1")" | sha256sum | cut -d' ' -f1; }

# 启动界面时默认满血档（turbo 速度、连点、快速稳定判定；不改变确认策略）
full_power() {
    ARGS=("$@")
    [ "${NIMBUS_KEEP_SETTINGS:-}" = 1 ] && return 0
    case "${1:-}" in
        ""|--*) ARGS+=(--unleashed) ;;
    esac
}

verify() {
    [ "${NIMBUS_SKIP_VERIFY:-}" = 1 ] && return 0
    [ -f MANIFEST.sha256 ] || die "仓库里没有 MANIFEST.sha256：请先把优化版的全部文件上传到 GitHub"
    local bad=() hash path
    while read -r hash path; do
        path=${path%$'\r'}
        [ -z "$path" ] && continue
        if [ ! -f "$path" ]; then bad+=("缺失  $path")
        elif [ "$(fingerprint "$path")" != "$hash" ]; then bad+=("内容不一致  $path"); fi
    done < MANIFEST.sha256
    if [ ${#bad[@]} -gt 0 ]; then
        printf '    %s\n' "${bad[@]}" >&2
        die "GitHub 上有 ${#bad[@]} 个文件没有更新完整（见上），上传后重新运行同一条命令"
    fi
    say "文件完整性校验通过（$(grep -c . MANIFEST.sha256) 个文件）"
    for old in core/src/deepseek.rs install.ps1 app/src/linux/gpu.rs; do
        if [ -e "$old" ]; then say "提示：$old 已废弃，可以在 GitHub 上删除"; fi
    done
}

fetch_code() {
    local repo=${NIMBUS_REPO:-https://github.com/bizuming1-ui/111.git}
    if [ -d "$DIR/.git" ]; then
        say "拉取最新代码到 $DIR"
        git -C "$DIR" fetch --depth 1 "$repo" main
        git -C "$DIR" reset --hard -q FETCH_HEAD
    else
        say "下载代码到 $DIR"
        git clone --depth 1 --branch main "$repo" "$DIR"
    fi
    say "版本 $(git -C "$DIR" log -1 --format='%h %s')"
}

# 没有 Key 时提示粘贴一次
ask_key() {
    [ -n "${DASHSCOPE_API_KEY:-}" ] && return 0
    { true </dev/tty; } 2>/dev/null || return 0
    printf '  粘贴百炼 DashScope API Key（bailian.console.aliyun.com，直接回车可稍后在界面里填）: ' >/dev/tty
    read -rs DASHSCOPE_API_KEY </dev/tty || true
    echo >/dev/tty
    export DASHSCOPE_API_KEY
}

start_desktop() {
    local mode=${NIMBUS_DESKTOP:-}
    if [ -z "$mode" ]; then
        if is_wsl || [ -z "${DISPLAY:-}" ] || [ "${XDG_SESSION_TYPE:-}" = wayland ]; then mode=nested; else mode=current; fi
    fi
    if [ "$mode" = current ]; then say "直接操控当前 X11 桌面 $DISPLAY"; return 0; fi
    local screen=${NIMBUS_SCREEN:-1600x900} display=:7
    if ! xdpyinfo -display $display >/dev/null 2>&1; then
        if [ -n "${DISPLAY:-}" ] && xdpyinfo >/dev/null 2>&1; then
            say "打开独立 Linux 桌面窗口（Xephyr $screen）"
            nohup Xephyr $display -screen "$screen" -title "Nimbus Linux Desktop" -nolisten tcp >/tmp/nimbus-desktop.log 2>&1 &
        else
            say "没有图形显示：启动虚拟桌面（Xvfb $screen，在界面的 Live 里观看）"
            nohup Xvfb $display -screen 0 "${screen}x24" -nolisten tcp >/tmp/nimbus-desktop.log 2>&1 &
        fi
        for _ in $(seq 50); do xdpyinfo -display $display >/dev/null 2>&1 && break; sleep 0.1; done
        xdpyinfo -display $display >/dev/null 2>&1 || die "桌面启动失败，见 /tmp/nimbus-desktop.log"
    fi
    export DISPLAY=$display
    # 让之后启动的程序进这个 X 桌面，而不是跑到 WSLg 的 Wayland 上
    unset WAYLAND_DISPLAY BROWSER
    export GDK_BACKEND=x11 QT_QPA_PLATFORM=xcb MOZ_ENABLE_WAYLAND=0 XDG_SESSION_TYPE=x11
    if ! pgrep -f "openbox --sm-disable" >/dev/null; then
        nohup dbus-launch --exit-with-x11 openbox --sm-disable >/dev/null 2>&1 &
        sleep 0.5
        nohup tint2 >/dev/null 2>&1 &
        nohup xterm -geometry 90x24+40+40 >/dev/null 2>&1 &
    fi
}

run_linux() {
    if is_wsl; then say "注意：这个模式操控的是独立的 Linux 桌面窗口。要让它看到并操控你的 Windows 屏幕，请用：curl -fsSL https://raw.githubusercontent.com/bizuming1-ui/111/main/run.sh | bash -s -- windows"; fi
    apt_need build-essential git curl ca-certificates
    # C++ 热路径：XCB 截屏与输入、libjpeg-turbo、EGL / GLES（GPU）
    apt_need libxcb1-dev libxcb-shm0-dev libxcb-xtest0-dev libturbojpeg0-dev libegl-dev libgles-dev libegl1 libgl1-mesa-dri
    # OCR 引擎常驻进程内（app/native/ocr.cpp）：省掉每次启动 tesseract 进程、重新加载语言模型
    apt_need libtesseract-dev libleptonica-dev
    apt_need xserver-xephyr xvfb openbox tint2 xterm x11-utils dbus-x11 mousepad galculator thunar tesseract-ocr tesseract-ocr-chi-sim fonts-noto-cjk
    # 浏览器可选：Debian 用 firefox-esr，Ubuntu 用 firefox
    command -v firefox >/dev/null || command -v firefox-esr >/dev/null || command -v chromium >/dev/null ||
        sudo apt-get install -y -qq firefox-esr 2>/dev/null || sudo apt-get install -y -qq firefox || say "浏览器未能自动安装（不影响启动）"
    ensure_rust
    fetch_code
    cd "$DIR"
    verify
    if [ "${1:-}" = check ]; then cargo test --release -p nimbus-core -p nimbus; say "校验与测试通过"; return 0; fi
    say "编译（首次约几分钟；按本机 CPU 指令集优化）"
    RUSTFLAGS="${RUSTFLAGS:--C target-cpu=native}" cargo build --release -p nimbus
    local exe="$DIR/target/release/nimbus" config="${XDG_CONFIG_HOME:-$HOME/.config}/Nimbus/config.json"
    if ! grep -q dashscopeSecret "$config" 2>/dev/null; then
        ask_key
        if [ -n "${DASHSCOPE_API_KEY:-}" ]; then "$exe" save-key && say "API Key 已保存（$config，仅本人可读）"; fi
    fi
    start_desktop
    pkill -x nimbus 2>/dev/null && sleep 0.5 || true
    # WSL2 的显卡（如 Radeon 780M）经 /dev/dxg 由 Mesa D3D12 驱动访问
    if [ -e /dev/dxg ]; then export NIMBUS_GALLIUM=d3d12; fi
    if [ $# -eq 0 ] || [[ "${1:-}" == --* ]]; then
        say "本机性能实测（决定是否启用 GPU）"
        if ! timeout 60 "$exe" bench 2>/dev/null; then
            export NIMBUS_GPU=off
            unset NIMBUS_GALLIUM
            say "性能实测未完成（多半是显卡驱动问题）：本次禁用 GPU，使用 CPU"
        fi
    fi
    full_power "$@"
    say "启动 Nimbus（原生 Linux · C++ 截屏与 XTEST 鼠标键盘）"
    exec "$exe" "${ARGS[@]}"
}

run_windows() {
    is_wsl || die "windows 模式需要在 WSL2 里运行"
    apt_need build-essential git curl ca-certificates gcc-mingw-w64-x86-64 g++-mingw-w64-x86-64
    ensure_rust
    fetch_code
    cd "$DIR"
    verify
    rustup target add x86_64-pc-windows-gnu >/dev/null
    if [ "${1:-}" = check ]; then
        cargo test --release -p nimbus-core
        cargo build --release -p nimbus --target x86_64-pc-windows-gnu
        say "校验、核心测试与 Windows 版编译通过"
        return 0
    fi
    say "在 WSL2 里交叉编译 Windows 版（首次约几分钟）"
    # WSL2 与 Windows 是同一颗 CPU：按本机指令集优化
    local flags='-C target-feature=+crt-static'
    [ "${NIMBUS_PORTABLE:-}" = 1 ] || flags+=' -C target-cpu=native'
    RUSTFLAGS="$flags" cargo build --release -p nimbus --target x86_64-pc-windows-gnu
    local appdata dest roaming
    appdata=$(cd /mnt/c && cmd.exe /c 'echo %LOCALAPPDATA%' 2>/dev/null | tr -d '\r')
    roaming=$(cd /mnt/c && cmd.exe /c 'echo %APPDATA%' 2>/dev/null | tr -d '\r')
    [ -n "$appdata" ] || die "读不到 Windows 目录：请确认 WSL interop 已开启"
    dest="$(wslpath "$appdata")/Nimbus/rust"
    mkdir -p "$dest"
    (cd /mnt/c && taskkill.exe /F /IM nimbus.exe >/dev/null 2>&1) && sleep 0.5 || true
    cp target/x86_64-pc-windows-gnu/release/nimbus.exe "$dest/nimbus.exe"
    cd "$dest"
    # WSL 里的环境变量默认传不到 Windows 进程：显式转发这几个开关
    export WSLENV="NIMBUS_GPU:NIMBUS_STANDBY:NIMBUS_CAPTURE:${WSLENV:-}"
    if ! grep -q dashscopeSecret "$(wslpath "$roaming")/Nimbus/config.json" 2>/dev/null; then
        ask_key
        if [ -n "${DASHSCOPE_API_KEY:-}" ]; then WSLENV="DASHSCOPE_API_KEY:${WSLENV:-}" ./nimbus.exe save-key && say "API Key 已用 Windows DPAPI 加密保存"; fi
    fi
    case "${1:-}" in
        selftest|probe|bench) ./nimbus.exe "$@" >/dev/null 2>&1 || true; cat "$(wslpath "$appdata")/Nimbus/$1.txt"; echo ;;
        *) full_power "$@"; start_windows ;;
    esac
}

# 启动后等程序自己确认就绪，启动失败要看得见
start_windows() {
    say "启动 Nimbus Windows 版"
    rm -f ready.txt
    nohup ./nimbus.exe "${ARGS[@]}" --ready-file ready.txt >/dev/null 2>&1 &
    disown
    for _ in $(seq 150); do [ -s ready.txt ] && break; sleep 0.2; done
    case "$(cat ready.txt 2>/dev/null)" in
        ok) say "启动成功：Nimbus 控制面板已在 Windows 上打开" ;;
        "") die "30 秒内没有收到启动确认：请查看 Windows 上的 %LOCALAPPDATA%\\Nimbus\\launch.log（也可能被杀毒软件拦截）" ;;
        *) die "启动失败：$(cat ready.txt)" ;;
    esac
}

main() {
    DIR=${NIMBUS_DIR:-$HOME/nimbus-111}
    case "${1:-}" in
        windows) shift; run_windows "$@" ;;
        linux) shift; run_linux "$@" ;;
        *) run_linux "$@" ;;
    esac
}

main "$@"
