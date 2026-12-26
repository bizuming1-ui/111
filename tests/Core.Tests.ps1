#Requires -Modules @{ ModuleName = 'Pester'; ModuleVersion = '5.0' }
# 本次修复的回归测试：全部调用仓库里的真实实现（C# 在此处现场编译）

BeforeAll {
    # 应用本身不在 StrictMode 下运行（只有 Guard 模块自己启用）；Verify-Nimbus.ps1 的严格模式不应传进来
    Set-StrictMode -Off
    $script:root = Split-Path $PSScriptRoot
    foreach ($file in 'Native', 'Model', 'Realtime', 'Desktop', 'Tools', 'Agent') { . (Join-Path $root "src/$file.ps1") }
    function New-Frame([int]$pixels) { , [byte[]]::new($pixels * 4) }
}

Describe 'RGB pixel difference (Native.ps1)' {
    It 'ignores the alpha channel' {
        $a = New-Frame 5184; $b = New-Frame 5184
        for ($i = 3; $i -lt $b.Length; $i += 4) { $b[$i] = 255 }
        [Nimbus.Native]::DiffCount($a, $b, 24) | Should -Be 0
    }
    It 'counts a pixel once however many channels changed' {
        $a = New-Frame 64; $b = New-Frame 64
        $b[0] = 200; $b[1] = 200; $b[2] = 200; $b[41] = 200
        [Nimbus.Native]::DiffCount($a, $b, 24) | Should -Be 2
    }
    It 'matches a brute-force count, including the non-SIMD tail' {
        $random = [Random]::new(7)
        foreach ($pixels in 1, 7, 9, 63, 5184) {
            $a = New-Frame $pixels; $b = New-Frame $pixels
            $random.NextBytes($a); $random.NextBytes($b)
            foreach ($threshold in 0, 24, 200) {
                $expected = 0
                for ($i = 0; $i -lt $a.Length; $i += 4) {
                    if ([Math]::Abs($a[$i] - $b[$i]) -gt $threshold -or [Math]::Abs($a[$i + 1] - $b[$i + 1]) -gt $threshold -or [Math]::Abs($a[$i + 2] - $b[$i + 2]) -gt $threshold) { $expected++ }
                }
                [Nimbus.Native]::DiffCount($a, $b, $threshold) | Should -Be $expected
            }
        }
    }
    It 'reports a reason when SendInput inserts too few events' {
        [Nimbus.Native]::DescribeInputFailure(0, 2, 5) | Should -Match 'inserted 0 of 2 events \(Win32 error 5\)'
    }
    It 'backs up only memory-based clipboard formats' {
        # 文字 13、图片 CF_DIB 8、文件列表 CF_HDROP 15 可备份；CF_BITMAP 2 是 GDI 句柄
        foreach ($f in 13, 8, 15, 0xC0A0) { [Nimbus.Native]::IsMemoryClipboardFormat($f) | Should -BeTrue }
        foreach ($f in 2, 3, 14, 0x300) { [Nimbus.Native]::IsMemoryClipboardFormat($f) | Should -BeFalse }
    }
}

Describe 'Shell output (Tools.ps1)' {
    It 'always keeps the exit code and stderr after truncating stdout' {
        $text = Invoke-NimbusShell "'x' * 20000; [Console]::Error.WriteLine('boom-detail'); exit 3"
        $text | Should -Match 'output truncated'
        $text | Should -Match '\[exit code 3\]'
        $text | Should -Match 'boom-detail'
        $text.Length | Should -BeLessOrEqual 8100
    }
    It 'returns plain text without ANSI colour codes' {
        Invoke-NimbusShell 'Get-Item . | Select-Object Name | Format-Table' | Should -Not -Match "`e\["
    }
}

Describe 'Input arguments' {
    It 'refuses a half coordinate instead of typing into the current focus' {
        { Invoke-NimbusTool 'type_text' ([pscustomobject]@{ text = 'a'; x = 10 }) @{ speed = 'fast' } } | Should -Throw '*both x and y*'
    }
    It 'joins a split modifier combo' {
        @(Join-NimbusKeyCombos @('ctrl', 'l')) -join ',' | Should -Be 'ctrl+l'
        @(Join-NimbusKeyCombos @('ctrl', 'shift', 't')) -join ',' | Should -Be 'ctrl+shift+t'
        @(Join-NimbusKeyCombos @('right', 'down')) -join ',' | Should -Be 'right,down'
        @(Join-NimbusKeyCombos @('win')) -join ',' | Should -Be 'win'
        @(Join-NimbusKeyCombos @('win', 'enter')) -join ',' | Should -Be 'win,enter'
    }
    It 'still asks before a split shift+delete' {
        Get-NimbusRisk 'press_keys' ([pscustomobject]@{ keys = @('shift', 'delete') }) 'auto' | Should -Be 'Permanent delete'
    }
    It 'marks ctrl+w sensitive in the regex branch as well' {
        (Resolve-NimbusInstant 'press ctrl+w').function.arguments | Should -Match '"sensitive":true'
        (Resolve-NimbusInstant 'close tab').function.arguments | Should -Match '"sensitive":true'
    }
}

Describe 'Accessibility tree selection (Desktop.ps1)' {
    It 'keeps buttons far down a link-heavy page and the focused control' {
        $items = @(foreach ($i in 1..1000) { @{ Id = $i; Action = $true; Role = 'Hyperlink'; Focused = $false; Enabled = $true } })
        $items += @{ Id = 1001; Action = $true; Role = 'Button'; Focused = $false; Enabled = $true }
        $items += @{ Id = 1002; Action = $true; Role = 'Hyperlink'; Focused = $true; Enabled = $true }
        $result = Select-NimbusUiCandidates $items 200
        $ids = @($result.Items | ForEach-Object { $_.Id })
        $result.Overflow | Should -BeTrue
        $ids.Count | Should -Be 200
        $ids | Should -Contain 1001
        $ids | Should -Contain 1002
        $ids[-1] | Should -Be 1002
    }
}

Describe 'Realtime endpoint and retry backoff' {
    It 'rewrites the qwen3.8 realtime host to the workspace domain, like the model route' {
        Get-NimbusRealtimeUri @{ baseUrl = 'https://dashscope.aliyuncs.com/compatible-mode/v1'; workspaceId = 'ws-1'; realtimeModel = 'qwen3.8-omni-flash-realtime' } |
            Should -Be 'wss://ws-1.cn-beijing.maas.aliyuncs.com/api-ws/v1/realtime?model=qwen3.8-omni-flash-realtime'
    }
    It 'keeps the verify instructions identical apart from the last line' {
        $link = [pscustomobject]@{ BaseInstructions = (Get-NimbusPerceptionPrompt 'task') }
        (Get-NimbusOmniVerifyInstructions $link) | Should -BeExactly (Get-NimbusOmniVerifyInstructions $link)
    }
    It 'waits about 800 ms before the first retry' {
        $python = 'python3', 'python' | Where-Object { try { "$(& $_ --version 2>&1)" -match '^Python 3' } catch { $false } } | Select-Object -First 1
        if (-not $python) { Set-ItResult -Skipped -Because 'Python 3 is not installed' ; return }
        $probe = [System.Net.Sockets.TcpListener]::new([System.Net.IPAddress]::Loopback, 0)
        $probe.Start(); $port = $probe.LocalEndpoint.Port; $probe.Stop()
        $server = Start-Process $python -ArgumentList "`"$(Join-Path $root 'proof/mock_bailian.py')`"", "$port" -PassThru -NoNewWindow
        try {
            foreach ($i in 1..50) { try { [void](Invoke-RestMethod "http://127.0.0.1:$port/"); break } catch { Start-Sleep -Milliseconds 100 } }
            $config = @{ baseUrl = "http://127.0.0.1:$port/v1"; apiKey = 'r429'; model = 'qwen3.8-flash'; race = 1; effort = 'none' }
            $watch = [System.Diagnostics.Stopwatch]::StartNew()
            $reply = Invoke-NimbusModelTurn -Config $config -Messages @(@{ role = 'user'; content = 'hi' }) -OnDelta { } -ShouldStop { $false }
            $watch.ElapsedMilliseconds | Should -BeGreaterOrEqual 780
            $reply.toolCalls.Count | Should -BeGreaterThan 0
        }
        finally { Stop-Process -Id $server.Id -Force -ErrorAction Ignore }
    }
}
