# Nimbus · 桌面感知与操作层（截图、无障碍树、鼠标键盘、窗口）

$script:ElementMap = @{}
$script:TargetHandle = 0
$script:LastCursor = $null
$script:DesktopRoot = $PSScriptRoot

function Initialize-NimbusDesktop {
    Add-Type -AssemblyName System.Windows.Forms, System.Drawing
    # 无障碍组件加载失败时自动退化为纯视觉模式
    try { Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes } catch {}
    try { [void][Nimbus.Native]::SetProcessDpiAwarenessContext([IntPtr](-4)) } catch {}
    # 把系统定时器精度提到 1ms，否则几毫秒的 Sleep 实际会睡约 15.6ms
    try { [void][Nimbus.Native]::timeBeginPeriod(1) } catch {}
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
        X = [int][Math]::Round(($px - $b.X) / [Math]::Max(1, $b.Width - 1) * 1000)
        Y = [int][Math]::Round(($py - $b.Y) / [Math]::Max(1, $b.Height - 1) * 1000)
    }
}

$script:JpegCodec = $null
function ConvertTo-JpegBase64($bitmap, [int]$quality) {
    if (-not $script:JpegCodec) { $script:JpegCodec = [System.Drawing.Imaging.ImageCodecInfo]::GetImageEncoders() | Where-Object MimeType -eq 'image/jpeg' }
    $codec = $script:JpegCodec
    $params = [System.Drawing.Imaging.EncoderParameters]::new(1)
    $params.Param[0] = [System.Drawing.Imaging.EncoderParameter]::new([System.Drawing.Imaging.Encoder]::Quality, [long]$quality)
    $ms = [System.IO.MemoryStream]::new()
    $bitmap.Save($ms, $codec, $params)
    $result = [Convert]::ToBase64String($ms.ToArray())
    $ms.Dispose()
    return $result
}

# 控制上传体积（每步都要发一张）：Base64 超过约 3 MB 时先降质量，仍超限再缩小（坐标是归一化的，不受影响）
function ConvertTo-NimbusModelJpeg($bitmap) {
    $quality = 90
    $current = $bitmap
    try {
        while ($true) {
            $data = ConvertTo-JpegBase64 $current $quality
            if ($data.Length -le 3000000 -or $current.Width -le 640) { return $data }
            if ($quality -gt 66) { $quality -= 8; continue }
            $smaller = Resize-NimbusBitmap $current ([int]($current.Width * 0.85))
            if (-not [object]::ReferenceEquals($current, $bitmap)) { $current.Dispose() }
            $current = $smaller
        }
    }
    finally { if (-not [object]::ReferenceEquals($current, $bitmap)) { $current.Dispose() } }
}

# 主屏原始像素位图（带鼠标红圈），截图与实时感知帧共用
function Get-NimbusScreenBitmap {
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
    catch { $bmp.Dispose(); throw }
    finally { $g.Dispose() }
    return $bmp
}

function Get-NimbusScreenshot([int]$maxWidth = 2560, [int]$maxHeight = 1600) {
    $bmp = Get-NimbusScreenBitmap

    # 宽不超过 maxWidth 且高不超过 maxHeight；缩略图从缩小后的图生成，少处理一遍原始像素
    $width = [int][Math]::Min($maxWidth, [Math]::Floor($bmp.Width * [Math]::Min(1.0, $maxHeight / $bmp.Height)))
    $full = if ($bmp.Width -gt $width) { Resize-NimbusBitmap $bmp $width } else { $bmp }
    $thumb = Resize-NimbusBitmap $full 560
    $shot = @{ Full = (ConvertTo-NimbusModelJpeg $full); Thumb = (ConvertTo-JpegBase64 $thumb 62) }
    if (-not [object]::ReferenceEquals($full, $bmp)) { $full.Dispose() }
    $thumb.Dispose(); $bmp.Dispose()
    return $shot
}

# 实时模型单帧限制：JPEG、最高 1080p、Base64 后不超过 256KB。
# 实测分辨率对小字还原的影响大于画质，所以同一宽度先降画质，仍超限才缩小
function Select-NimbusRealtimeJpeg([int]$sourceWidth, [int]$sourceHeight, [scriptblock]$Encode, [int]$limit = 262000) {
    $top = [int][Math]::Min($sourceWidth, [Math]::Min(1920, [Math]::Floor($sourceWidth * [Math]::Min(1.0, 1080 / $sourceHeight))))
    $widths = @($top) + @(1600, 1366, 1280, 960 | Where-Object { $_ -lt $top })
    foreach ($width in $widths) {
        foreach ($quality in 85, 72, 60, 50, 40) {
            $data = & $Encode $width $quality
            if ($data.Length -le $limit) { return $data }
        }
    }
    return $null
}

function Get-NimbusRealtimeFrame {
    $bmp = Get-NimbusScreenBitmap
    $cache = @{}
    try {
        return Select-NimbusRealtimeJpeg $bmp.Width $bmp.Height {
            param($width, $quality)
            if (-not $cache.ContainsKey($width)) { $cache[$width] = if ($width -lt $bmp.Width) { Resize-NimbusBitmap $bmp $width } else { $bmp } }
            ConvertTo-JpegBase64 $cache[$width] $quality
        }
    }
    finally {
        foreach ($item in $cache.Values) { if (-not [object]::ReferenceEquals($item, $bmp)) { $item.Dispose() } }
        $bmp.Dispose()
    }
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

# ── 截图与读取无障碍树并行：观察耗时从“两者相加”变为“取较长者” ──
$script:ShotRunspace = $null

# 在独立运行空间里开始截图。任何失败都返回 $null，由 Receive 改为原来的同步截图
function Start-NimbusScreenshot([int]$maxWidth = 2560, [int]$maxHeight = 1600) {
    try {
        if (-not $script:ShotRunspace -or $script:ShotRunspace.RunspaceStateInfo.State -ne 'Opened') {
            $runspace = [runspacefactory]::CreateRunspace()
            $runspace.ThreadOptions = 'ReuseThread'
            $runspace.Open()
            $init = [powershell]::Create()
            $init.Runspace = $runspace
            try {
                [void]$init.AddScript('param($dir) $ErrorActionPreference = "Stop"; . (Join-Path $dir "Native.ps1"); . (Join-Path $dir "Desktop.ps1")').AddArgument($script:DesktopRoot)
                [void]$init.Invoke()
            }
            finally { $init.Dispose() }
            $script:ShotRunspace = $runspace
        }
        $shell = [powershell]::Create()
        $shell.Runspace = $script:ShotRunspace
        [void]$shell.AddScript('param($w, $h) $ErrorActionPreference = "Stop"; Get-NimbusScreenshot $w $h').AddArgument($maxWidth).AddArgument($maxHeight)
        return @{ Shell = $shell; Handle = $shell.BeginInvoke(); Width = $maxWidth; Height = $maxHeight }
    }
    catch { return $null }
}

function Receive-NimbusScreenshot($pending) {
    if ($pending) {
        try {
            $output = $pending.Shell.EndInvoke($pending.Handle)
            if ($output.Count -gt 0 -and $output[$output.Count - 1].Full) { return $output[$output.Count - 1] }
        }
        catch {}
        finally { $pending.Shell.Dispose() }
    }
    if ($pending) { return Get-NimbusScreenshot $pending.Width $pending.Height }
    return Get-NimbusScreenshot
}

# 放大图四周的刻度：把区域均分，刻度值是全屏 0-1000 坐标，模型读刻度即可精确点击
function Get-NimbusRulerTicks([double]$from, [double]$to, [int]$parts = 5) {
    $low = [Math]::Max(0, [Math]::Min($from, $to))
    $high = [Math]::Min(1000, [Math]::Max($from, $to))
    foreach ($i in 0..$parts) {
        @{ Ratio = $i / $parts; Value = [int][Math]::Round($low + ($high - $low) * $i / $parts) }
    }
}

# 在放大图外侧留白画刻度，不遮挡原画面内容
function Add-NimbusRuler($image, [double]$x1, [double]$y1, [double]$x2, [double]$y2) {
    $left = 46; $top = 24
    $canvas = [System.Drawing.Bitmap]::new($image.Width + $left, $image.Height + $top)
    $g = [System.Drawing.Graphics]::FromImage($canvas)
    $font = [System.Drawing.Font]::new('Consolas', 12, [System.Drawing.GraphicsUnit]::Pixel)
    $pen = [System.Drawing.Pen]::new([System.Drawing.Color]::FromArgb(255, 214, 10), 1)
    try {
        $g.Clear([System.Drawing.Color]::Black)
        $g.DrawImage($image, $left, $top, $image.Width, $image.Height)
        foreach ($t in Get-NimbusRulerTicks $x1 $x2) {
            $x = [int]($left + $t.Ratio * ($image.Width - 1))
            $g.DrawLine($pen, $x, $top - 8, $x, $top)
            $g.DrawString("$($t.Value)", $font, [System.Drawing.Brushes]::White, [float]([Math]::Min($x - 10, $canvas.Width - 30)), [float]1)
        }
        foreach ($t in Get-NimbusRulerTicks $y1 $y2) {
            $y = [int]($top + $t.Ratio * ($image.Height - 1))
            $g.DrawLine($pen, $left - 8, $y, $left, $y)
            $g.DrawString("$($t.Value)", $font, [System.Drawing.Brushes]::White, [float]2, [float]([Math]::Min($y - 7, $canvas.Height - 15)))
        }
    }
    catch { $canvas.Dispose(); throw }
    finally { $pen.Dispose(); $font.Dispose(); $g.Dispose() }
    return $canvas
}

# 按原始分辨率截取局部区域（0-1000 坐标），用于看清小图标和小字
function Get-NimbusZoom([double]$x1, [double]$y1, [double]$x2, [double]$y2) {
    $a = ConvertTo-ScreenPoint ([Math]::Min($x1, $x2)) ([Math]::Min($y1, $y2))
    $z = ConvertTo-ScreenPoint ([Math]::Max($x1, $x2)) ([Math]::Max($y1, $y2))
    $w = $z.X - $a.X + 1
    $h = $z.Y - $a.Y + 1
    if ($w -lt 8 -or $h -lt 8) { throw 'Zoom region too small' }
    $bmp = [System.Drawing.Bitmap]::new($w, $h)
    try {
        $g = [System.Drawing.Graphics]::FromImage($bmp)
        try { $g.CopyFromScreen($a.X, $a.Y, 0, 0, $bmp.Size) } finally { $g.Dispose() }
        # 小区域最多放大 4 倍，大区域限制在 2048×1536
        $scale = [Math]::Min(4.0, [Math]::Min(2048 / $w, 1536 / $h))
        $out = [System.Drawing.Bitmap]::new([int]($w * $scale), [int]($h * $scale))
        try {
            $g = [System.Drawing.Graphics]::FromImage($out)
            try {
                $g.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
                $g.DrawImage($bmp, 0, 0, $out.Width, $out.Height)
            }
            finally { $g.Dispose() }
            # 刻度绘制失败时退回不带刻度的放大图
            $ruled = try { Add-NimbusRuler $out $x1 $y1 $x2 $y2 } catch { $out.Clone() }
            try {
                # 小字优先无损 PNG；过大（照片类内容）时退回 JPEG
                $ms = [System.IO.MemoryStream]::new()
                try {
                    $ruled.Save($ms, [System.Drawing.Imaging.ImageFormat]::Png)
                    if ($ms.Length -le 2000000) { return [Convert]::ToBase64String($ms.ToArray()) }
                }
                finally { $ms.Dispose() }
                return ConvertTo-NimbusModelJpeg $ruled
            }
            finally { $ruled.Dispose() }
        }
        finally { $out.Dispose() }
    }
    finally { $bmp.Dispose() }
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

# 96x54 缩略帧（涂黑 Nimbus 悬浮窗，避免它自身的动画干扰判断）
function Get-NimbusFrame {
    $b = Get-NimbusBounds
    $own = Get-NimbusOwnWindow
    $mx, $my, $mw, $mh = if ($own -and -not $own.Minimized) { ($own.Left - $b.X), ($own.Top - $b.Y), $own.Width, $own.Height } else { 0, 0, 0, 0 }
    return , [Nimbus.Native]::CaptureFrame($b.X, $b.Y, $b.Width, $b.Height, 96, 54, $mx, $my, $mw, $mh)
}

# 画面状态编号：与最近见过的某一帧几乎一致就沿用它的编号。
# 卡死检测靠它区分“控件树没变但画面变了”（画布、游戏、网页绘图等纯图形界面）
function Get-NimbusStateId([System.Collections.Generic.List[object]]$seen, [byte[]]$frame) {
    foreach ($item in $seen) {
        if ([Nimbus.Native]::DiffCount($item.Frame, $frame, 24) -le 2) { return $item.Id }
    }
    $id = if ($seen.Count) { $seen[$seen.Count - 1].Id + 1 } else { 1 }
    $seen.Add(@{ Id = $id; Frame = $frame })
    while ($seen.Count -gt 8) { $seen.RemoveAt(0) }
    return $id
}

# 动作前的缩略帧：有它时，“画面确实变了、又静止了”可以提前结束等待
$script:SettleBaseline = $null
function Set-NimbusSettleBaseline([bool]$enabled = $true) {
    $script:SettleBaseline = $null
    if (-not $enabled) { return }
    try { $script:SettleBaseline = Get-NimbusFrame } catch {}
}

# 自适应等待：界面稳定就立即继续，仍在变化（加载、动画）则最多等到上限
function Wait-NimbusUiSettled([string]$speed = 'balanced') {
    $min, $max, $fallback = switch ($speed) {
        'turbo' { 90, 600, 180 } 'fast' { 150, 800, 250 } 'deliberate' { 500, 1500, 500 } default { 250, 1100, 500 }
    }
    $watch = [System.Diagnostics.Stopwatch]::StartNew()
    # 供主循环判断：$true 表示画面确实稳定了；超时或无法截图为 $false
    $script:NimbusSettled = $false
    $baseline = $script:SettleBaseline
    $script:SettleBaseline = $null
    # 提前结束的下限与静止时长（毫秒）；慢速演示不提前
    $floor, $quiet = switch ($speed) { 'turbo' { 50, 50 } 'fast' { 120, 80 } 'deliberate' { 0, 0 } default { 200, 120 } }
    if ($baseline -and $quiet -gt 0) {
        try {
            $reference = Get-NimbusFrame
            $movedAt = 0
            $changed = $false
            while ($watch.ElapsedMilliseconds -lt $max) {
                if ($script:ShouldStop -and (& $script:ShouldStop)) { break }
                Start-Sleep -Milliseconds 15
                $current = Get-NimbusFrame
                $now = $watch.ElapsedMilliseconds
                # 与上次明显变化时的帧比较，缓慢动画的差异会累积，不会被误认为静止
                if ([Nimbus.Native]::DiffCount($reference, $current, 24) -gt 2) { $movedAt = $now; $reference = $current }
                # 变化量需超过约 1% 的画面（菜单、对话框、翻页）；按钮高亮之类的小变化不算
                if (-not $changed -and [Nimbus.Native]::DiffCount($baseline, $current, 24) -gt 52) { $changed = $true }
                $still = $now - $movedAt
                if ($changed -and $now -ge $floor -and $still -ge $quiet) { $script:NimbusSettled = $true; break }
                # 画面没有明显变化时，沿用原来的最短等待与静止判定
                if ($now -ge $min + 60 -and $still -ge 60) { $script:NimbusSettled = $true; break }
            }
            return
        }
        catch {}
    }
    Start-Sleep -Milliseconds ([Math]::Max(0, $min - $watch.ElapsedMilliseconds))
    try {
        $previous = Get-NimbusFrame
        while ($watch.ElapsedMilliseconds -lt $max) {
            if ($script:ShouldStop -and (& $script:ShouldStop)) { break }
            Start-Sleep -Milliseconds 60
            $current = Get-NimbusFrame
            # 允许极少量像素变化（光标闪烁、时钟）
            if ([Nimbus.Native]::DiffCount($previous, $current, 24) -le 2) { $script:NimbusSettled = $true; break }
            $previous = $current
        }
    }
    catch {
        # 无法截图时退回固定等待
        $rest = $fallback - $watch.ElapsedMilliseconds
        if ($rest -gt 0) { Start-Sleep -Milliseconds $rest }
    }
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

# ── 焦点守护：桌面整理类悬浮窗会抢走键盘焦点，导致文字打进别的窗口 ──
function Get-NimbusWindowAt([int]$x, [int]$y) {
    try {
        $handle = [Nimbus.Native]::RootWindowAt($x, $y)
        if (-not $handle) { return $null }
        $window = [Nimbus.Native]::Describe([IntPtr]$handle)
        return @{ Window = $window; Before = [long](Get-NimbusForegroundHandle) }
    }
    catch { return $null }
}

# 点击后焦点没落在被点击的窗口：返回提示文字；-Repair 时若焦点根本没移动过则切回目标窗口
function Get-NimbusFocusNote($target, [switch]$Repair) {
    if (-not $target) { return '' }
    try {
        $want = $target.Window
        $fg = [Nimbus.Native]::Describe([Nimbus.Native]::GetForegroundWindow())
        if ($fg.Handle -eq 0 -or $fg.ProcessId -eq $want.ProcessId -or (Test-NimbusOwnWindow $want)) { return '' }
        if ($Repair -and [long]$fg.Handle -eq $target.Before) {
            [void][Nimbus.Native]::Focus([IntPtr]$want.Handle)
            Start-Sleep -Milliseconds 80
            return " (focus was held by '$($fg.Title)'; switched back to '$($want.Title)' before typing)"
        }
        return " (note: keyboard focus is now on '$($fg.Title)', not the clicked window '$($want.Title)')"
    }
    catch { return '' }
}

# 键盘输入前确保焦点不在 Nimbus 自己身上
function Set-NimbusTargetFocus {
    $fg = [Nimbus.Native]::Describe([Nimbus.Native]::GetForegroundWindow())
    if ($fg.Handle -ne 0 -and -not (Test-NimbusOwnWindow $fg)) { return }
    $handle = $script:TargetHandle
    if (-not $handle) { $t = Get-NimbusTargetWindow; if ($t) { $handle = $t.Handle } }
    if ($handle) { [void][Nimbus.Native]::Focus([IntPtr]$handle); Start-Sleep -Milliseconds 150 }
}

# 让无障碍接口在目标进程侧就过滤掉用不到的控件类型，大页面读取明显更快
$script:TreeCondition = $null
function Get-NimbusTreeCondition {
    if (-not $script:TreeCondition) {
        $AE = [System.Windows.Automation.AutomationElement]
        $parts = @(
            [System.Windows.Automation.PropertyCondition]::new($AE::IsOffscreenProperty, $false)
            [System.Windows.Automation.Automation]::ControlViewCondition
        )
        try {
            $types = foreach ($t in 'Button', 'Edit', 'ComboBox', 'CheckBox', 'RadioButton', 'Hyperlink', 'ListItem', 'MenuItem', 'TabItem', 'TreeItem', 'Slider', 'SplitButton', 'DataItem', 'Document', 'Text') {
                [System.Windows.Automation.PropertyCondition]::new($AE::ControlTypeProperty, [System.Windows.Automation.ControlType]::$t)
            }
            $parts += [System.Windows.Automation.OrCondition]::new([System.Windows.Automation.Condition[]]@($types))
        }
        catch {}
        $script:TreeCondition = [System.Windows.Automation.AndCondition]::new([System.Windows.Automation.Condition[]]$parts)
    }
    return $script:TreeCondition
}

# 超过上限时按价值挑选可操作控件：当前焦点 > 按钮/输入框等主控件 > 链接/列表项 > 已禁用；
# 同级内保持文档顺序。纯文字只占剩余名额。输出仍按原文档顺序
function Select-NimbusUiCandidates($candidates, [int]$limit) {
    $keep = [bool[]]::new($candidates.Count)
    $tiers = foreach ($i in 0..3) { , [System.Collections.Generic.List[int]]::new() }
    $texts = [System.Collections.Generic.List[int]]::new()
    for ($i = 0; $i -lt $candidates.Count; $i++) {
        $c = $candidates[$i]
        if (-not $c.Action) { $texts.Add($i); continue }
        $tier = if ($c.Focused) { 0 }
        elseif (-not $c.Enabled) { 3 }
        elseif ($c.Role -in 'Button', 'Edit', 'ComboBox', 'CheckBox', 'RadioButton', 'TabItem', 'MenuItem', 'SplitButton', 'Slider') { 1 }
        else { 2 }
        $tiers[$tier].Add($i)
    }
    $used = 0
    $overflow = $false
    foreach ($tier in $tiers) {
        foreach ($i in $tier) {
            if ($used -lt $limit) { $keep[$i] = $true; $used++ } else { $overflow = $true }
        }
    }
    foreach ($i in $texts) {
        if ($used -lt $limit) { $keep[$i] = $true; $used++ } else { $overflow = $true }
    }
    $items = [System.Collections.Generic.List[object]]::new()
    for ($i = 0; $i -lt $candidates.Count; $i++) { if ($keep[$i]) { $items.Add($candidates[$i]) } }
    return @{ Items = $items; Overflow = $overflow }
}

function Get-NimbusUiTree([int]$limit = 200) {
    $script:ElementMap = @{}
    $window = Get-NimbusTargetWindow
    if (-not $window) { return '(no visible target window; probably on the desktop)' }
    $script:TargetHandle = $window.Handle
    $lines = [System.Collections.Generic.List[string]]::new()
    $lines.Add("Active window: `"$($window.Title)`" [$(Get-NimbusProcessName $window.ProcessId)]")
    try {
        $AE = [System.Windows.Automation.AutomationElement]
        $root = $AE::FromHandle([IntPtr]$window.Handle)
        $cache = [System.Windows.Automation.CacheRequest]::new()
        foreach ($prop in @($AE::NameProperty, $AE::ControlTypeProperty, $AE::BoundingRectangleProperty, $AE::IsEnabledProperty, $AE::IsPasswordProperty, $AE::HasKeyboardFocusProperty, [System.Windows.Automation.ValuePattern]::ValueProperty)) {
            $cache.Add($prop)
        }
        $condition = Get-NimbusTreeCondition
        $scope = $cache.Activate()
        try { $found = $root.FindAll([System.Windows.Automation.TreeScope]::Descendants, $condition) }
        finally { $scope.Dispose() }

        $interactive = '^(Button|Edit|ComboBox|CheckBox|RadioButton|Hyperlink|ListItem|MenuItem|TabItem|TreeItem|Slider|SplitButton|DataItem|Document)$'
        $b = Get-NimbusBounds
        # 第一遍收集视口内的可见元素（最多扫描 3000 个），超过上限时再按价值挑选
        $candidates = [System.Collections.Generic.List[object]]::new()
        $overflow = $false
        foreach ($el in $found) {
            if ($candidates.Count -ge 3000) { $overflow = $true; break }
            $info = $el.Cached
            $role = $info.ControlType.ProgrammaticName -replace '^ControlType\.', ''
            $name = "$($info.Name)" -replace '\s+', ' '
            $isAction = $role -match $interactive
            if (-not $isAction -and ($role -ne 'Text' -or -not $name)) { continue }
            $r = $info.BoundingRectangle
            if ($r.IsEmpty -or $r.Width -lt 2 -or $r.Height -lt 2) { continue }
            $cx = $r.X + $r.Width / 2
            $cy = $r.Y + $r.Height / 2
            if ($cx -lt $b.X -or $cy -lt $b.Y -or $cx -gt ($b.X + $b.Width) -or $cy -gt ($b.Y + $b.Height)) { continue }
            $candidates.Add(@{ El = $el; Info = $info; Role = $role; Name = $name; X = $cx; Y = $cy; Action = $isAction; Focused = [bool]$info.HasKeyboardFocus; Enabled = [bool]$info.IsEnabled })
        }
        $selected = Select-NimbusUiCandidates $candidates $limit
        if ($selected.Overflow) { $overflow = $true }
        $id = 0
        foreach ($item in $selected.Items) {
            $el = $item.El
            $info = $item.Info
            $role = $item.Role
            $name = $item.Name
            $id++
            $rect = $info.BoundingRectangle
            $script:ElementMap[$id] = @{ X = [int]$item.X; Y = [int]$item.Y; W = [int]$rect.Width; H = [int]$rect.Height; Name = $name; Role = $role; Source = $el }
            $n = ConvertTo-NormalizedPoint $item.X $item.Y
            if ($name.Length -gt 80) { $name = $name.Substring(0, 80) + '…' }
            $line = "[$id] $role `"$name`" @($($n.X),$($n.Y))"
            if ($role -match '^(Edit|ComboBox|Document)$' -and -not $info.IsPassword) {
                $value = "$($el.GetCachedPropertyValue([System.Windows.Automation.ValuePattern]::ValueProperty, $true))" -replace '\s+', ' '
                if ($value -and $value -ne 'System.Object') {
                    if ($value.Length -gt 120) { $value = $value.Substring(0, 120) + '…' }
                    $line += " value=`"$value`""
                }
            }
            if ($info.IsPassword) { $line += ' (password)' }
            if ($info.HasKeyboardFocus) { $line += ' (focused)' }
            if (-not $info.IsEnabled) { $line += ' (disabled)' }
            $lines.Add($line)
        }
        if ($overflow) { $lines.Add('…(too many elements, truncated; scroll or use the screenshot)') }
    }
    catch {
        $lines.Add("(cannot read accessibility tree: $($_.Exception.Message); rely on the screenshot)")
    }
    return $lines -join "`n"
}

# 点击前读取元素的实时位置：观察之后元素移动了（布局变化、滚动）就跟过去。
# 读不到、或该控件已换成别的内容时，沿用观察时的坐标
function Get-NimbusLivePoint($el) {
    $cached = @{ X = $el.X; Y = $el.Y }
    if (-not $el.Source) { return $cached }
    try {
        $current = $el.Source.Current
        $r = $current.BoundingRectangle
        if ($r.IsEmpty -or $r.Width -lt 2 -or $r.Height -lt 2) { return $cached }
        if (("$($current.Name)" -replace '\s+', ' ') -cne $el.Name) { return $cached }
    }
    catch { return $cached }
    $x = [int]($r.X + $r.Width / 2)
    $y = [int]($r.Y + $r.Height / 2)
    $b = Get-NimbusBounds
    if ($x -lt $b.X -or $y -lt $b.Y -or $x -ge ($b.X + $b.Width) -or $y -ge ($b.Y + $b.Height)) {
        throw "Element '$($el.Name)' moved off screen; retry from the new observation"
    }
    return @{ X = $x; Y = $y }
}

# 模型给出的坐标常差几个像素：没落在任何可操作元素内、但紧挨着一个小按钮时，吸附到它的中心
function Find-NimbusSnapElement([int]$x, [int]$y, [int]$reach = 0) {
    # 吸附距离随屏幕高度缩放：1080p 为 10 像素，2160p 为 20 像素
    if ($reach -le 0) { $reach = [Math]::Max(10, [int]((Get-NimbusBounds).Height / 108)) }
    $best = $null
    $bestGap = [double]::MaxValue
    foreach ($el in $script:ElementMap.Values) {
        # Document 往往覆盖整个页面，Text 不可操作：都不参与判断
        if (-not $el.W -or $el.Role -notmatch '^(Button|CheckBox|RadioButton|TabItem|MenuItem|SplitButton|Hyperlink|ListItem|TreeItem|Edit|ComboBox|DataItem|Slider)$') { continue }
        $dx = [Math]::Max(0, [Math]::Abs($x - $el.X) - $el.W / 2)
        $dy = [Math]::Max(0, [Math]::Abs($y - $el.Y) - $el.H / 2)
        # 已经点在某个元素内部：按模型给的坐标执行
        if ($dx -eq 0 -and $dy -eq 0) { return $null }
        if ($el.W -gt 240 -or $el.H -gt 80 -or $el.Role -in 'Edit', 'Slider') { continue }
        $gap = [Math]::Sqrt($dx * $dx + $dy * $dy)
        if ($gap -le $reach -and $gap -lt $bestGap) { $best = $el; $bestGap = $gap }
    }
    return $best
}

# 点击处的蓝色光圈提示（鼠标穿透、不抢焦点）。
# 只创建一个覆盖窗口并在独立线程里反复使用：点击调用立即返回，不再为动画阻塞 40–180ms
$script:Pulse = @{ Runspace = $null; Shell = $null; Handle = $null; Warned = $false }
$script:PulseScript = {
    param([int]$x, [int]$y, [string]$speed)
    if (-not $global:PulseForm -or $global:PulseForm.IsDisposed) {
        Add-Type -AssemblyName System.Windows.Forms, System.Drawing
        $form = [System.Windows.Forms.Form]::new()
        $form.FormBorderStyle = 'None'
        $form.ShowInTaskbar = $false
        $form.StartPosition = 'Manual'
        $form.BackColor = [System.Drawing.Color]::FromArgb(10, 132, 255)
        # LAYERED | TRANSPARENT | TOOLWINDOW | NOACTIVATE
        $style = [Nimbus.Native]::GetWindowLong($form.Handle, -20)
        [void][Nimbus.Native]::SetWindowLong($form.Handle, -20, $style -bor 0x80000 -bor 0x20 -bor 0x80 -bor 0x08000000)
        # WDA_EXCLUDEFROMCAPTURE：光圈不进入截图，也不干扰画面变化检测（Windows 10 2004+）
        [void][Nimbus.Native]::SetWindowDisplayAffinity($form.Handle, 0x11)
        $global:PulseForm = $form
    }
    $form = $global:PulseForm
    $handle = $form.Handle
    $form.Opacity = 0.85
    $sizes, $delay = if ($speed -eq 'fast') { @(30, 46), 20 } else { @(22, 32, 42, 50), 45 }
    foreach ($size in $sizes) {
        $path = [System.Drawing.Drawing2D.GraphicsPath]::new()
        $path.AddEllipse(0, 0, $size, $size)
        $path.AddEllipse(5, 5, $size - 10, $size - 10)
        $old = $form.Region
        $form.Region = [System.Drawing.Region]::new($path)
        if ($old) { $old.Dispose() }
        $path.Dispose()
        [void][Nimbus.Native]::SetWindowPos($handle, [IntPtr](-1), $x - $size / 2, $y - $size / 2, $size, $size, 0x0050)
        [System.Windows.Forms.Application]::DoEvents()
        Start-Sleep -Milliseconds $delay
        $form.Opacity = [Math]::Max(0.2, $form.Opacity - 0.18)
    }
    [void][Nimbus.Native]::ShowWindow($handle, 0)
}

function Show-NimbusPulse([int]$x, [int]$y, [string]$speed = 'balanced') {
    try {
        $pulse = $script:Pulse
        # 上一个动画还没播完就跳过本次：提示不值得让操作排队
        if ($pulse.Handle -and -not $pulse.Handle.IsCompleted) { return }
        if ($pulse.Shell) {
            if ($pulse.Shell.HadErrors -and -not $pulse.Warned) { $pulse.Warned = $true; Write-Warning "Click pulse overlay failed: $($pulse.Shell.Streams.Error | Select-Object -First 1)" }
            $pulse.Shell.Dispose(); $pulse.Shell = $null
        }
        if (-not $pulse.Runspace -or $pulse.Runspace.RunspaceStateInfo.State -ne 'Opened') {
            $pulse.Runspace = [runspacefactory]::CreateRunspace()
            $pulse.Runspace.ApartmentState = 'STA'
            $pulse.Runspace.ThreadOptions = 'ReuseThread'
            $pulse.Runspace.Open()
        }
        $pulse.Shell = [powershell]::Create()
        $pulse.Shell.Runspace = $pulse.Runspace
        [void]$pulse.Shell.AddScript($script:PulseScript.ToString()).AddArgument($x).AddArgument($y).AddArgument($speed)
        $pulse.Handle = $pulse.Shell.BeginInvoke()
    }
    catch {
        # 纯视觉提示：失败不影响点击，但只报告一次而不是静默吞掉
        if (-not $script:Pulse.Warned) { $script:Pulse.Warned = $true; Write-Warning "Click pulse overlay unavailable: $($_.Exception.Message)" }
    }
}

function Get-NimbusCursor {
    $p = New-Object Nimbus.Native+POINT
    [void][Nimbus.Native]::GetCursorPos([ref]$p)
    return @{ X = $p.X; Y = $p.Y }
}

# 移动时长随距离增长；turbo 直接到位
function Get-NimbusMoveDuration([double]$distance, [string]$speed) {
    switch ($speed) {
        'turbo' { return 0 }
        'fast' { return [int][Math]::Min(130, 40 + $distance * 0.06) }
        'deliberate' { return 450 }
        default { return [int][Math]::Min(260, 110 + $distance * 0.1) }
    }
}

function Move-NimbusCursor([int]$x, [int]$y, [string]$speed = 'balanced', [switch]$Drag) {
    $from = Get-NimbusCursor
    $distance = [Math]::Sqrt([Math]::Pow($x - $from.X, 2) + [Math]::Pow($y - $from.Y, 2))
    $duration = if ($distance -lt 2) { 0 } else { Get-NimbusMoveDuration $distance $speed }
    [Nimbus.Native]::Glide($x, $y, $duration, [bool]$Drag)
    $script:LastCursor = @{ X = $x; Y = $y }
}

# 用户在 Agent 动作之间移动了鼠标 → 视为人工接管
function Test-NimbusUserTakeover {
    if (-not $script:LastCursor) { return $false }
    $c = Get-NimbusCursor
    return ([Math]::Abs($c.X - $script:LastCursor.X) + [Math]::Abs($c.Y - $script:LastCursor.Y)) -gt 90
}

# 修饰键（ctrl/shift/alt/win）按住期间执行动作，出错也一定松开
function Invoke-NimbusWithModifiers($modifiers, [scriptblock]$action) {
    $codes = @(foreach ($m in @($modifiers)) {
            if (-not $m) { continue }
            if ("$m".ToLower() -notin 'ctrl', 'control', 'shift', 'alt', 'win') { throw "modifiers supports ctrl, shift, alt, win only; got: $m" }
            $script:VirtualKeys["$m".ToLower()]
        })
    $down = [System.Collections.Generic.List[int]]::new()
    try {
        foreach ($c in $codes) { [Nimbus.Native]::Key($c, $false, ($c -eq 0x5B)); $down.Add($c) }
        & $action
    }
    finally {
        $releaseError = $null
        for ($i = $down.Count - 1; $i -ge 0; $i--) {
            # 某个键释放失败时仍继续释放其余按键，最后把错误报告出去
            try { [Nimbus.Native]::Key($down[$i], $true, ($down[$i] -eq 0x5B)) } catch { $releaseError = $_ }
        }
        if ($releaseError) { throw $releaseError }
    }
}

function Invoke-NimbusClick([int]$x, [int]$y, [string]$button = 'left', [int]$count = 1, [string]$speed = 'balanced') {
    Move-NimbusCursor $x $y $speed
    Start-Sleep -Milliseconds 8
    $hold, $gap = switch ($speed) { 'turbo' { 8, 30 } 'fast' { 15, 45 } default { 25, 60 } }
    $down, $up = switch ($button) { 'right' { 0x0008, 0x0010 } 'middle' { 0x0020, 0x0040 } default { 0x0002, 0x0004 } }
    for ($i = 0; $i -lt [Math]::Max(1, [Math]::Min(3, $count)); $i++) {
        [Nimbus.Native]::Mouse($down, 0)
        Start-Sleep -Milliseconds $hold
        [Nimbus.Native]::Mouse($up, 0)
        Start-Sleep -Milliseconds $gap
    }
    # 光圈放在点击之后：点击本身不必等动画
    if ($speed -ne 'turbo') { Show-NimbusPulse $x $y $speed }
}

function Invoke-NimbusDrag($from, $to, [string]$speed = 'balanced') {
    Move-NimbusCursor $from.X $from.Y $speed
    [Nimbus.Native]::Mouse(0x0002, 0)
    try {
        Start-Sleep -Milliseconds 120
        # 拖拽需要应用持续收到移动事件，任何速度档都不瞬移
        Move-NimbusCursor $to.X $to.Y 'deliberate' -Drag
        [Nimbus.Native]::Mouse(0x0001, 0)
        Start-Sleep -Milliseconds 120
    }
    finally {
        # 中途出错也要松开左键，避免鼠标一直处于按下状态
        [Nimbus.Native]::Mouse(0x0004, 0)
    }
}

function Invoke-NimbusScroll([int]$x, [int]$y, [string]$direction, [int]$amount, [string]$speed = 'fast') {
    Move-NimbusCursor $x $y $(if ($speed -eq 'turbo') { 'turbo' } else { 'fast' })
    $amount = [Math]::Max(1, [Math]::Min(30, $amount))
    $flag = if ($direction -in 'left', 'right') { 0x1000 } else { 0x0800 }
    $delta = if ($direction -in 'down', 'left') { -120 } else { 120 }
    for ($i = 0; $i -lt $amount; $i++) {
        [Nimbus.Native]::Mouse($flag, $delta)
        Start-Sleep -Milliseconds $(if ($speed -eq 'turbo') { 8 } else { 18 })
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
        else { throw "Unknown key: $part" }
    }
    if ($codes.Count -eq 0) { throw 'Empty key combo' }
    return , $codes.ToArray()
}

function Send-NimbusKeys([string]$combo, [int]$holdMs = 10, [int]$durationMs = 0) {
    $codes = ConvertTo-NimbusKeyCodes $combo
    $extended = 0x2E, 0x2D, 0x26, 0x28, 0x25, 0x27, 0x24, 0x23, 0x21, 0x22, 0x5B, 0x5D
    try {
        foreach ($c in $codes) { [Nimbus.Native]::Key($c, $false, ($c -in $extended)); Start-Sleep -Milliseconds $holdMs }
        # 长按：最长 5 秒，可被停止打断
        $watch = [System.Diagnostics.Stopwatch]::StartNew()
        while ($watch.ElapsedMilliseconds -lt [Math]::Min(5000, $durationMs)) {
            if ($script:ShouldStop -and (& $script:ShouldStop)) { break }
            Start-Sleep -Milliseconds 30
        }
    }
    finally {
        $releaseError = $null
        for ($i = $codes.Length - 1; $i -ge 0; $i--) {
            try { [Nimbus.Native]::Key($codes[$i], $true, ($codes[$i] -in $extended)) } catch { $releaseError = $_ }
        }
        if ($releaseError) { throw $releaseError }
    }
}

function Send-NimbusText([string]$text, [string]$speed = 'balanced') {
    $text = $text -replace "`r`n", "`n"
    # 含制表符的表格数据也走粘贴，才能正确落到单元格
    if ($text.Length -gt 40 -or $text.Contains("`n") -or $text.Contains("`t")) {
        # 长文本走剪贴板，速度快且不受输入法影响。
        # 先备份全部剪贴板格式（图片、文件列表、富文本…），粘贴后原样还原
        $backup = [Nimbus.Native]::SaveClipboard()
        $note = ''
        try {
            Set-Clipboard -Value $text
            Start-Sleep -Milliseconds 60
            Send-NimbusKeys 'ctrl+v'
            # 需要还原剪贴板时，必须等目标应用读完；没有可还原的内容就不必干等
            Start-Sleep -Milliseconds $(if ($backup.Count) { 250 } else { 40 })
        }
        finally {
            if ($backup.Count) {
                try { [Nimbus.Native]::RestoreClipboard($backup) }
                catch {
                    $note = " (warning: the original clipboard could not be restored: $($_.Exception.Message))"
                    Write-Warning $note
                }
            }
        }
        return $note
    }
    if ($speed -eq 'deliberate') {
        foreach ($ch in $text.ToCharArray()) {
            [Nimbus.Native]::UnicodeChar($ch)
            Start-Sleep -Milliseconds 30
        }
        return
    }
    # 短文本按小批提交；代理对（emoji）不能被拆到两批
    $i = 0
    while ($i -lt $text.Length) {
        $n = [Math]::Min(12, $text.Length - $i)
        if ([char]::IsHighSurrogate($text[$i + $n - 1]) -and ($i + $n) -lt $text.Length) { $n++ }
        if (-not [Nimbus.Native]::TypeText($text.Substring($i, $n))) { throw 'Input blocked by Windows (target may be running as administrator)' }
        $i += $n
        Start-Sleep -Milliseconds $(if ($speed -eq 'turbo') { 4 } else { 10 })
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
        $state = if ($w.Minimized) { ' (minimized)' } else { '' }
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
            return "Focused window: $($w.Title)"
        }
    }
    throw "No window title contains '$title'"
}
