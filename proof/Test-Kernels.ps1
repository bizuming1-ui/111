#Requires -Version 7.0
# 差分自证：运行时的 C#（帧差 SIMD、参数完整性扫描）对照 C 与 Rust 参考实现。
# 需要 gcc 和/或 rustc；缺少的那一个会跳过。用法: pwsh -File proof/Test-Kernels.ps1
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
. (Join-Path $root 'src/Native.ps1')
. (Join-Path $root 'src/Model.ps1')

$random = [Random]::new(20261214)
$cases = [System.Collections.Generic.List[string]]::new()
$expected = [System.Collections.Generic.List[string]]::new()
foreach ($n in 1..300) {
    $length = $random.Next(1, 700)
    $a = [byte[]]::new($length); $b = [byte[]]::new($length)
    $random.NextBytes($a); $random.NextBytes($b)
    # 一半用例只改少量字节，贴近真实帧
    if ($n % 2) { $b = [byte[]]$a.Clone(); foreach ($i in 1..($random.Next(1, 20))) { $b[$random.Next($length)] = $random.Next(256) } }
    $threshold = $random.Next(0, 255)
    $cases.Add("D $threshold $([Convert]::ToHexString($a).ToLower()) $([Convert]::ToHexString($b).ToLower())")
    $expected.Add("$([Nimbus.Native]::DiffCount($a, $b, $threshold))")
}
$alphabet = '{}"\a:,[] '
foreach ($n in 1..2000) {
    $text = -join (1..$random.Next(1, 40) | ForEach-Object { $alphabet[$random.Next($alphabet.Length)] })
    if ($n % 3 -eq 0) { $text = '{"a":' + $text }
    $scanner = [Nimbus.JsonObjectScanner]::new()
    $end = -1
    for ($i = 0; $i -lt $text.Length; $i++) { if ($scanner.Push([string]$text[$i])) { $end = $i + 1; break } }
    $cases.Add("J $([Convert]::ToHexString([Text.Encoding]::ASCII.GetBytes($text)).ToLower())")
    $expected.Add("$end")
}

$failed = 0
$work = Join-Path ([IO.Path]::GetTempPath()) "nimbus-kernels-$PID"
[void](New-Item -ItemType Directory $work -Force)
$builds = @{
    gcc   = { param($out) gcc -O2 -Wall -Wextra -Werror -o $out (Join-Path $PSScriptRoot 'kernel.c') }
    rustc = { param($out) rustc -O -D warnings -o $out (Join-Path $PSScriptRoot 'kernel.rs') }
}
foreach ($compiler in 'gcc', 'rustc') {
    if (-not (Get-Command $compiler -ErrorAction Ignore)) { Write-Host "SKIP $compiler 未安装"; continue }
    $binary = Join-Path $work "$compiler-kernel"
    & $builds[$compiler] $binary
    if ($LASTEXITCODE) { throw "$compiler 编译失败" }
    $actual = @($cases | & $binary)
    $bad = @(for ($i = 0; $i -lt $cases.Count; $i++) { if ($actual[$i] -ne $expected[$i]) { $i } })
    if ($bad.Count -or $actual.Count -ne $cases.Count) { $failed++; Write-Host "FAIL C# 与 $compiler 不一致: $($bad.Count) 处" }
    else { Write-Host "PASS C# == $compiler（$($cases.Count) 个随机用例）" }
}
Remove-Item $work -Recurse -Force

# 实测帧差耗时（96x54x4 字节，与运行时一致）
$a = [byte[]]::new(20736); $b = [byte[]]::new(20736); $random.NextBytes($a); $random.NextBytes($b)
$watch = [System.Diagnostics.Stopwatch]::StartNew()
foreach ($i in 1..3000) { [void][Nimbus.Native]::DiffCount($a, $b, 24) }
Write-Host ('帧差单次耗时（含 PowerShell 调用开销）{0:N1} µs，SIMD={1}' -f ($watch.Elapsed.TotalMilliseconds / 3), [System.Numerics.Vector]::IsHardwareAccelerated)
if ($failed) { exit 1 }
