# 虚拟桌面：只替换截图、无障碍树、鼠标键盘与窗口这几层，Agent / 服务器 / 模型客户端 / 日志全部是真实代码
$script:VirtualStep = 0
function Initialize-NimbusDesktop {}
function Get-NimbusBounds { @{ X = 0; Y = 0; Width = 1920; Height = 1080 } }
function Get-NimbusUiTree {
    $script:VirtualStep++
    $script:ElementMap = @{ 1 = @{ X = 960; Y = 540; Name = 'target' } }
    return "Active window: `"Virtual window $($script:VirtualStep)`" [virtual]`n[1] Document `"Text editor`" @(500,520) (focused)"
}
function New-VirtualShot {
    $svg = "<svg xmlns='http://www.w3.org/2000/svg' width='560' height='315'><rect width='560' height='315' fill='#1f4e79'/><rect x='60' y='40' width='440' height='230' rx='10' fill='#f5f5f7'/><text x='80' y='80' font-size='14' font-family='sans-serif'>Virtual desktop · step $($script:VirtualStep)</text></svg>"
    return 'data:image/svg+xml;base64,' + [Convert]::ToBase64String([Text.Encoding]::UTF8.GetBytes($svg))
}
function Start-NimbusScreenshot { return $null }
function Receive-NimbusScreenshot { return @{ Full = 'QUJD'; Thumb = (New-VirtualShot) } }
function Get-NimbusScreenshot { return Receive-NimbusScreenshot }
function Get-NimbusRealtimeFrame { [Convert]::ToBase64String([byte[]](0xFF, 0xD8, 0xFF, 0xD9)) }
function Get-NimbusFrame { return , [byte[]]::new(64) }
function Get-NimbusTargetWindow { @{ Handle = 1; ProcessId = 1; Title = 'virtual' } }
function Get-NimbusProcessName { 'virtual' }
function Get-NimbusCursor { @{ X = 960; Y = 540 } }
function ConvertTo-NormalizedPoint { @{ X = 500; Y = 500 } }
function Test-NimbusUserTakeover { $false }
function Test-NimbusElementStale { $false }
function Wait-NimbusUiSettled { Start-Sleep -Milliseconds 60 }
function Set-NimbusTargetFocus {}
# 模拟器里绝不截取真实屏幕
function Start-NimbusLiveFeed {}
function Set-NimbusWindowState {}
function Get-NimbusOwnWindow { $null }
function Invoke-NimbusTool([string]$name, $a, [hashtable]$config) {
    Start-Sleep -Milliseconds 120
    switch ($name) {
        'open_app' { return "已启动 $($a.target)" }
        'type_text' { return '已输入' }
        'click' { return '已点击' }
        'wait_for' { return "已出现「$($a.text)」（120 ms）" }
        'run_powershell' { return "Count Name`n----- ----`n   31 .jpg`n   12 .pdf`n    5 .zip" }
        default { return 'ok' }
    }
}
