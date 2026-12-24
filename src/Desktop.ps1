# Nimbus · 桌面感知与操作层（截图、无障碍树、鼠标键盘、窗口）

$script:ElementMap = @{}
$script:TargetHandle = 0
$script:LastCursor = $null

function Initialize-NimbusDesktop {
    Add-Type -AssemblyName System.Windows.Forms, System.Drawing
    # 无障碍组件加载失败时自动退化为纯视觉模式
    try { Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes } catch {}
    try { [void][Nimbus.Native]::SetProcessDpiAwarenessContext([IntPtr](-4)) } catch {}
}

function Get-NimbusBounds {
    $b = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
    return @{ X = $b.X; Y = $b.Y; Width = $b.Width; Height = $b.Height }
}

# 模型使用 0-1000 归一化坐标，与分辨率无关
function ConvertTo-ScreenPoint([double]$x, [double]$y) {
    $b = Get-NimbusBounds
    $x = [Math]::Max(0, [Math]::Min(1000, $x))
    $y = [Math]::Max(0, [Math]::Min(1000, $y))
    return @{
        X = [int]($b.X + $x / 1000 * ($b.Width - 1))
        Y = [int]($b.Y + $y / 1000 * ($b.Height - 1))
    }
}

function ConvertTo-NormalizedPoint([double]$px, [double]$py) {
    $b = Get-NimbusBounds
    return @{
        X = [int][Math]::Round(($px - $b.X) / $b.Width * 1000)
        Y = [int][Math]::Round(($py - $b.Y) / $b.Height * 1000)
    }
}

function ConvertTo-JpegBase64($bitmap, [int]$quality) {
    $codec = [System.Drawing.Imaging.ImageCodecInfo]::GetImageEncoders() | Where-Object MimeType -eq 'image/jpeg'
    $params = [System.Drawing.Imaging.EncoderParameters]::new(1)
    $params.Param[0] = [System.Drawing.Imaging.EncoderParameter]::new([System.Drawing.Imaging.Encoder]::Quality, [long]$quality)
    $ms = [System.IO.MemoryStream]::new()
    $bitmap.Save($ms, $codec, $params)
    $result = [Convert]::ToBase64String($ms.ToArray())
    $ms.Dispose()
    return $result
}

function Get-NimbusScreenshot {
    $b = Get-NimbusBounds
    $bmp = [System.Drawing.Bitmap]::new($b.Width, $b.Height)
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    try {
        $g.CopyFromScreen($b.X, $b.Y, 0, 0, $bmp.Size)
        # 在截图上标出鼠标位置
        $p = New-Object Nimbus.Native+POINT
        [void][Nimbus.Native]::GetCursorPos([ref]$p)
        $pen = [System.Drawing.Pen]::new([System.Drawing.Color]::FromArgb(230, 255, 59, 48), 3)
        $g.DrawEllipse($pen, $p.X - $b.X - 11, $p.Y - $b.Y - 11, 22, 22)
        $pen.Dispose()
    }
    finally { $g.Dispose() }

    $full = Resize-NimbusBitmap $bmp 1600
    $thumb = Resize-NimbusBitmap $bmp 560
    $shot = @{ Full = (ConvertTo-JpegBase64 $full 82); Thumb = (ConvertTo-JpegBase64 $thumb 62) }
    $full.Dispose(); $thumb.Dispose(); $bmp.Dispose()
    return $shot
}

function Resize-NimbusBitmap($source, [int]$maxWidth) {
    $scale = [Math]::Min(1.0, $maxWidth / $source.Width)
    $w = [int]($source.Width * $scale)
    $h = [int]($source.Height * $scale)
    $target = [System.Drawing.Bitmap]::new($w, $h)
    $g = [System.Drawing.Graphics]::FromImage($target)
    $g.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
    $g.DrawImage($source, 0, 0, $w, $h)
    $g.Dispose()
    return $target
}

function Get-NimbusForegroundHandle {
    return [Nimbus.Native]::GetForegroundWindow()
}

# 启动应用后：新窗口一到前台就继续，最长等待时间与原先固定的 1100ms 相同
function Wait-NimbusForegroundChange($before, [int]$maxMs = 900, [int]$settleMs = 200) {
    $watch = [System.Diagnostics.Stopwatch]::StartNew()
    while ($watch.ElapsedMilliseconds -lt $maxMs -and (Get-NimbusForegroundHandle) -eq $before) { Start-Sleep -Milliseconds 30 }
    Start-Sleep -Milliseconds $settleMs
}

function Get-NimbusProcessName([int]$processId) {
    try { return (Get-Process -Id $processId -ErrorAction Stop).ProcessName } catch { return '' }
}

function Test-NimbusOwnWindow($window) {
    return ($window.Title -eq 'Nimbus' -or $window.Title -like 'Nimbus - *') -and (Get-NimbusProcessName $window.ProcessId) -match '^(msedge|chrome|brave)$'
}

function Get-NimbusOwnWindow {
    foreach ($w in [Nimbus.Native]::Windows()) {
        if (Test-NimbusOwnWindow $w) { return $w }
    }
    return $null
}

function Get-NimbusTargetWindow {
    $fg = [Nimbus.Native]::Describe([Nimbus.Native]::GetForegroundWindow())
    if ($fg.Handle -ne 0 -and -not (Test-NimbusOwnWindow $fg)) { return $fg }
    foreach ($w in [Nimbus.Native]::Windows()) {
        if (-not $w.Minimized -and $w.Width -gt 120 -and $w.Height -gt 80 -and -not (Test-NimbusOwnWindow $w)) { return $w }
    }
    return $null
}

# 键盘输入前确保焦点不在 Nimbus 自己身上
function Set-NimbusTargetFocus {
    $fg = [Nimbus.Native]::Describe([Nimbus.Native]::GetForegroundWindow())
    if ($fg.Handle -ne 0 -and -not (Test-NimbusOwnWindow $fg)) { return }
    $handle = $script:TargetHandle
    if (-not $handle) { $t = Get-NimbusTargetWindow; if ($t) { $handle = $t.Handle } }
    if ($handle) { [void][Nimbus.Native]::Focus([IntPtr]$handle); Start-Sleep -Milliseconds 150 }
}

function Get-NimbusUiTree([int]$limit = 160) {
    $script:ElementMap = @{}
    $window = Get-NimbusTargetWindow
    if (-not $window) { return '（没有可见的目标窗口，当前可能在桌面）' }
    $script:TargetHandle = $window.Handle
    $lines = [System.Collections.Generic.List[string]]::new()
    $lines.Add("活动窗口: `"$($window.Title)`" [$(Get-NimbusProcessName $window.ProcessId)]")
    try {
        $AE = [System.Windows.Automation.AutomationElement]
        $root = $AE::FromHandle([IntPtr]$window.Handle)
        $cache = [System.Windows.Automation.CacheRequest]::new()
        foreach ($prop in @($AE::NameProperty, $AE::ControlTypeProperty, $AE::BoundingRectangleProperty, $AE::IsEnabledProperty, $AE::IsPasswordProperty, $AE::HasKeyboardFocusProperty, [System.Windows.Automation.ValuePattern]::ValueProperty)) {
            $cache.Add($prop)
        }
        $condition = [System.Windows.Automation.AndCondition]::new(
            [System.Windows.Automation.PropertyCondition]::new($AE::IsOffscreenProperty, $false),
            [System.Windows.Automation.Automation]::ControlViewCondition)
        $scope = $cache.Activate()
        try { $found = $root.FindAll([System.Windows.Automation.TreeScope]::Descendants, $condition) }
        finally { $scope.Dispose() }

        $interactive = '^(Button|Edit|ComboBox|CheckBox|RadioButton|Hyperlink|ListItem|MenuItem|TabItem|TreeItem|Slider|SplitButton|DataItem|Document)$'
        $id = 0
        $b = Get-NimbusBounds
        foreach ($el in $found) {
            if ($id -ge $limit) { $lines.Add('…（元素过多，已截断，可滚动或查看截图）'); break }
            $info = $el.Cached
            $role = $info.ControlType.ProgrammaticName -replace '^ControlType\.', ''
            $name = "$($info.Name)" -replace '\s+', ' '
            if ($role -notmatch $interactive -and ($role -ne 'Text' -or -not $name)) { continue }
            $r = $info.BoundingRectangle
            if ($r.IsEmpty -or $r.Width -lt 2 -or $r.Height -lt 2) { continue }
            $cx = $r.X + $r.Width / 2
            $cy = $r.Y + $r.Height / 2
            if ($cx -lt $b.X -or $cy -lt $b.Y -or $cx -gt ($b.X + $b.Width) -or $cy -gt ($b.Y + $b.Height)) { continue }
            $id++
            $script:ElementMap[$id] = @{ X = [int]$cx; Y = [int]$cy; Name = $name; Role = $role }
            $n = ConvertTo-NormalizedPoint $cx $cy
            if ($name.Length -gt 80) { $name = $name.Substring(0, 80) + '…' }
            $line = "[$id] $role `"$name`" @($($n.X),$($n.Y))"
            if ($role -match '^(Edit|ComboBox|Document)$' -and -not $info.IsPassword) {
                $value = "$($el.GetCachedPropertyValue([System.Windows.Automation.ValuePattern]::ValueProperty, $true))" -replace '\s+', ' '
                if ($value -and $value -ne 'System.Object') {
                    if ($value.Length -gt 120) { $value = $value.Substring(0, 120) + '…' }
                    $line += " 值=`"$value`""
                }
            }
            if ($info.IsPassword) { $line += ' (密码框)' }
            if ($info.HasKeyboardFocus) { $line += ' (已聚焦)' }
            if (-not $info.IsEnabled) { $line += ' (禁用)' }
            $lines.Add($line)
        }
    }
    catch {
        $lines.Add("（无法读取无障碍树: $($_.Exception.Message)，请依靠截图）")
    }
    return $lines -join "`n"
}

# 点击处的蓝色光圈提示（鼠标穿透、不抢焦点）
function Show-NimbusPulse([int]$x, [int]$y, [string]$speed = 'balanced') {
    try {
        $form = [System.Windows.Forms.Form]::new()
        $form.FormBorderStyle = 'None'
        $form.ShowInTaskbar = $false
        $form.StartPosition = 'Manual'
        $form.BackColor = [System.Drawing.Color]::FromArgb(10, 132, 255)
        $handle = $form.Handle
        # LAYERED | TRANSPARENT | TOOLWINDOW | NOACTIVATE
        $style = [Nimbus.Native]::GetWindowLong($handle, -20)
        [void][Nimbus.Native]::SetWindowLong($handle, -20, $style -bor 0x80000 -bor 0x20 -bor 0x80 -bor 0x08000000)
        $form.Opacity = 0.85
        # 极快模式只播两帧，每次点击少阻塞约 140ms
        $sizes, $delay = if ($speed -eq 'fast') { @(30, 46), 20 } else { @(22, 32, 42, 50), 45 }
        foreach ($size in $sizes) {
            $path = [System.Drawing.Drawing2D.GraphicsPath]::new()
            $path.AddEllipse(0, 0, $size, $size)
            $path.AddEllipse(5, 5, $size - 10, $size - 10)
            $form.Region = [System.Drawing.Region]::new($path)
            [void][Nimbus.Native]::SetWindowPos($handle, [IntPtr](-1), $x - $size / 2, $y - $size / 2, $size, $size, 0x0050)
            [System.Windows.Forms.Application]::DoEvents()
            Start-Sleep -Milliseconds $delay
            $form.Opacity = [Math]::Max(0.2, $form.Opacity - 0.18)
        }
        $form.Dispose()
    }
    catch {}
}

function Get-NimbusCursor {
    $p = New-Object Nimbus.Native+POINT
    [void][Nimbus.Native]::GetCursorPos([ref]$p)
    return @{ X = $p.X; Y = $p.Y }
}

function Move-NimbusCursor([int]$x, [int]$y, [string]$speed = 'balanced') {
    $steps = switch ($speed) { 'fast' { 4 } 'deliberate' { 30 } default { 12 } }
    $from = Get-NimbusCursor
    for ($i = 1; $i -le $steps; $i++) {
        $t = $i / $steps
        $ease = 1 - [Math]::Pow(1 - $t, 3)
        [void][Nimbus.Native]::SetCursorPos([int]($from.X + ($x - $from.X) * $ease), [int]($from.Y + ($y - $from.Y) * $ease))
        Start-Sleep -Milliseconds 9
    }
    $script:LastCursor = @{ X = $x; Y = $y }
}

# 用户在 Agent 动作之间移动了鼠标 → 视为人工接管
function Test-NimbusUserTakeover {
    if (-not $script:LastCursor) { return $false }
    $c = Get-NimbusCursor
    return ([Math]::Abs($c.X - $script:LastCursor.X) + [Math]::Abs($c.Y - $script:LastCursor.Y)) -gt 90
}

function Invoke-NimbusClick([int]$x, [int]$y, [string]$button = 'left', [int]$count = 1, [string]$speed = 'balanced') {
    Move-NimbusCursor $x $y $speed
    Show-NimbusPulse $x $y $speed
    $down, $up = switch ($button) { 'right' { 0x0008, 0x0010 } 'middle' { 0x0020, 0x0040 } default { 0x0002, 0x0004 } }
    for ($i = 0; $i -lt [Math]::Max(1, [Math]::Min(3, $count)); $i++) {
        [Nimbus.Native]::Mouse($down, 0)
        Start-Sleep -Milliseconds 25
        [Nimbus.Native]::Mouse($up, 0)
        Start-Sleep -Milliseconds 60
    }
}

function Invoke-NimbusDrag($from, $to, [string]$speed = 'balanced') {
    Move-NimbusCursor $from.X $from.Y $speed
    [Nimbus.Native]::Mouse(0x0002, 0)
    try {
        Start-Sleep -Milliseconds 120
        Move-NimbusCursor $to.X $to.Y 'deliberate'
        [Nimbus.Native]::Mouse(0x0001, 0)
        Start-Sleep -Milliseconds 120
    }
    finally {
        # 中途出错也要松开左键，避免鼠标一直处于按下状态
        [Nimbus.Native]::Mouse(0x0004, 0)
    }
}

function Invoke-NimbusScroll([int]$x, [int]$y, [string]$direction, [int]$amount) {
    Move-NimbusCursor $x $y 'fast'
    $amount = [Math]::Max(1, [Math]::Min(30, $amount))
    $flag = if ($direction -in 'left', 'right') { 0x1000 } else { 0x0800 }
    $delta = if ($direction -in 'down', 'left') { -120 } else { 120 }
    for ($i = 0; $i -lt $amount; $i++) {
        [Nimbus.Native]::Mouse($flag, $delta)
        Start-Sleep -Milliseconds 20
    }
}

$script:VirtualKeys = @{
    enter = 0x0D; return = 0x0D; tab = 0x09; esc = 0x1B; escape = 0x1B; space = 0x20; backspace = 0x08
    delete = 0x2E; del = 0x2E; insert = 0x2D; up = 0x26; down = 0x28; left = 0x25; right = 0x27
    home = 0x24; end = 0x23; pageup = 0x21; pagedown = 0x22; printscreen = 0x2C; capslock = 0x14
    ctrl = 0x11; control = 0x11; shift = 0x10; alt = 0x12; win = 0x5B; meta = 0x5B; cmd = 0x5B; apps = 0x5D
    plus = 0xBB; '=' = 0xBB; minus = 0xBD; '-' = 0xBD; ',' = 0xBC; '.' = 0xBE; '/' = 0xBF; ';' = 0xBA
    '`' = 0xC0; '[' = 0xDB; '\' = 0xDC; ']' = 0xDD; "'" = 0xDE
}

function ConvertTo-NimbusKeyCodes([string]$combo) {
    $codes = [System.Collections.Generic.List[int]]::new()
    # "ctrl++" 中最后一个加号是按键本身
    $combo = $combo.Trim() -replace '(^|\+)\s*\+$', '$1plus'
    foreach ($part in ($combo.ToLower() -split '\s*\+\s*')) {
        if (-not $part) { continue }
        if ($script:VirtualKeys.ContainsKey($part)) { $codes.Add($script:VirtualKeys[$part]) }
        elseif ($part -match '^f([1-9]|1[0-9]|2[0-4])$') { $codes.Add(0x6F + [int]$Matches[1]) }
        elseif ($part -match '^[a-z0-9]$') { $codes.Add([int][char]$part.ToUpper()) }
        else { throw "无法识别的按键: $part" }
    }
    if ($codes.Count -eq 0) { throw '按键组合为空' }
    return , $codes.ToArray()
}

function Send-NimbusKeys([string]$combo) {
    $codes = ConvertTo-NimbusKeyCodes $combo
    $extended = 0x2E, 0x2D, 0x26, 0x28, 0x25, 0x27, 0x24, 0x23, 0x21, 0x22, 0x5B, 0x5D
    try {
        foreach ($c in $codes) { [Nimbus.Native]::Key($c, $false, ($c -in $extended)); Start-Sleep -Milliseconds 15 }
    }
    finally {
        for ($i = $codes.Length - 1; $i -ge 0; $i--) { [Nimbus.Native]::Key($codes[$i], $true, ($codes[$i] -in $extended)) }
    }
}

function Send-NimbusText([string]$text) {
    $text = $text -replace "`r`n", "`n"
    if ($text.Length -gt 40 -or $text.Contains("`n")) {
        # 长文本走剪贴板，速度快且不受输入法影响
        $previous = $null
        try { $previous = Get-Clipboard -Raw } catch {}
        Set-Clipboard -Value $text
        Start-Sleep -Milliseconds 60
        Send-NimbusKeys 'ctrl+v'
        Start-Sleep -Milliseconds 250
        if ($previous) { Set-Clipboard -Value $previous }
        return
    }
    foreach ($ch in $text.ToCharArray()) {
        [Nimbus.Native]::UnicodeChar($ch)
        Start-Sleep -Milliseconds 6
    }
}

function Set-NimbusWindowState([string]$mode) {
    $own = Get-NimbusOwnWindow
    if (-not $own) { return }
    $h = [IntPtr]$own.Handle
    switch ($mode) {
        'minimize' { [void][Nimbus.Native]::ShowWindow($h, 6) }
        'zoom' { [void][Nimbus.Native]::ShowWindow($h, $(if ([Nimbus.Native]::IsZoomed($h)) { 9 } else { 3 })) }
        'mini' {
            $area = [System.Windows.Forms.Screen]::PrimaryScreen.WorkingArea
            [void][Nimbus.Native]::ShowWindow($h, 9)
            $w = [int]($area.Width * 0.24); if ($w -lt 420) { $w = 420 }
            $hgt = [int]($area.Height * 0.52); if ($hgt -lt 480) { $hgt = 480 }
            [void][Nimbus.Native]::SetWindowPos($h, [IntPtr](-1), $area.Right - $w - 12, $area.Bottom - $hgt - 12, $w, $hgt, 0x0010)
        }
        'restore' {
            $area = [System.Windows.Forms.Screen]::PrimaryScreen.WorkingArea
            [void][Nimbus.Native]::ShowWindow($h, 9)
            $w = [Math]::Min(1280, [int]($area.Width * 0.82))
            $hgt = [Math]::Min(880, [int]($area.Height * 0.86))
            [void][Nimbus.Native]::SetWindowPos($h, [IntPtr](-2), $area.X + ($area.Width - $w) / 2, $area.Y + ($area.Height - $hgt) / 2, $w, $hgt, 0x0040)
            [void][Nimbus.Native]::Focus($h)
        }
    }
}

# 若点击目标被 Nimbus 悬浮窗遮挡，先收起它
function Hide-NimbusIfCovering([int]$x, [int]$y) {
    $own = Get-NimbusOwnWindow
    if ($own -and -not $own.Minimized -and $x -ge $own.Left -and $x -le ($own.Left + $own.Width) -and $y -ge $own.Top -and $y -le ($own.Top + $own.Height)) {
        [void][Nimbus.Native]::ShowWindow([IntPtr]$own.Handle, 6)
        Start-Sleep -Milliseconds 250
        return $true
    }
    return $false
}

function Get-NimbusWindowList {
    $lines = foreach ($w in [Nimbus.Native]::Windows()) {
        if (Test-NimbusOwnWindow $w) { continue }
        $state = if ($w.Minimized) { ' (最小化)' } else { '' }
        "- `"$($w.Title)`" [$(Get-NimbusProcessName $w.ProcessId)]$state"
    }
    return $lines -join "`n"
}

function Set-NimbusWindowFocus([string]$title) {
    foreach ($w in [Nimbus.Native]::Windows()) {
        if (Test-NimbusOwnWindow $w) { continue }
        $name = Get-NimbusProcessName $w.ProcessId
        if ($w.Title.IndexOf($title, [StringComparison]::OrdinalIgnoreCase) -ge 0 -or $name -eq $title) {
            [void][Nimbus.Native]::Focus([IntPtr]$w.Handle)
            $script:TargetHandle = $w.Handle
            return "已切换到窗口: $($w.Title)"
        }
    }
    throw "找不到标题包含 '$title' 的窗口"
}
