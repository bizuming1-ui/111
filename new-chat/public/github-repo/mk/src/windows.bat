@echo off
rem MineKaggle v12 Prism - Windows Ultra launcher.  Double-click it next to minekaggle_v12.html.
rem Opens the game in Edge / Chrome with the Direct3D 11 (ANGLE) backend, GPU rasterisation and the high-performance GPU.
title MineKaggle v12 Prism - Windows Ultra
set "HTML=%~dp0minekaggle_v12.html"
set "EXE="
if exist "%ProgramFiles(x86)%\Microsoft\Edge\Application\msedge.exe" set "EXE=%ProgramFiles(x86)%\Microsoft\Edge\Application\msedge.exe"
if exist "%ProgramFiles%\Microsoft\Edge\Application\msedge.exe" set "EXE=%ProgramFiles%\Microsoft\Edge\Application\msedge.exe"
if exist "%LocalAppData%\Google\Chrome\Application\chrome.exe" set "EXE=%LocalAppData%\Google\Chrome\Application\chrome.exe"
if exist "%ProgramFiles(x86)%\Google\Chrome\Application\chrome.exe" set "EXE=%ProgramFiles(x86)%\Google\Chrome\Application\chrome.exe"
if exist "%ProgramFiles%\Google\Chrome\Application\chrome.exe" set "EXE=%ProgramFiles%\Google\Chrome\Application\chrome.exe"
if not defined EXE goto fallback
reg add "HKCU\Software\Microsoft\DirectX\UserGpuPreferences" /v "%EXE%" /t REG_SZ /d "GpuPreference=2;" /f >nul 2>&1
start "" "%EXE%" --new-window --user-data-dir="%TEMP%\minekaggle_v12_profile" --use-angle=d3d11 --ignore-gpu-blocklist --enable-gpu-rasterization --enable-zero-copy --disable-features=CalculateNativeWinOcclusion "--app=file:///%HTML:\=/%"
exit /b 0
:fallback
echo Edge / Chrome not found - opening the default browser.
start "" "%HTML%"
exit /b 0
