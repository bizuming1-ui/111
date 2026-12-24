#Requires -Modules @{ ModuleName = 'Pester'; ModuleVersion = '5.0' }
Set-StrictMode -Version Latest

BeforeAll {
    Import-Module (Join-Path $PSScriptRoot '../src/Guard.psm1') -Force
}

Describe 'Stuck detector' {
    BeforeEach { $g = New-NimbusGuard }

    It 'detects identical calls' {
        $null = Add-NimbusGuardStep $g click '{"element":1}' 'a'
        $null = Add-NimbusGuardStep $g click '{"element":1}' 'b'
        (Add-NimbusGuardStep $g click '{"element":1}' 'c').Kind | Should -Be 'repeat'
    }
    It 'detects no-op with changing arguments' {
        $null = Add-NimbusGuardStep $g click '1' 'same'
        $null = Add-NimbusGuardStep $g click '2' 'same'
        (Add-NimbusGuardStep $g click '3' 'same').Kind | Should -Be 'noop'
    }
    It 'detects ping-pong' {
        $null = Add-NimbusGuardStep $g click 'A' 'one'
        $null = Add-NimbusGuardStep $g click 'B' 'two'
        (Add-NimbusGuardStep $g click 'A' 'one').Kind | Should -Be 'pingpong'
    }
    It 'detects three text-only replies' {
        $null = Add-NimbusGuardText $g
        $null = Add-NimbusGuardText $g
        (Add-NimbusGuardText $g).Kind | Should -Be 'text-only'
    }
    It 'escalates hint, disable, abort' {
        $levels = foreach ($i in 1..5) {
            $r = Add-NimbusGuardStep $g click 'x' 'same'
            if ($r) { $r.Level }
        }
        $levels -join ',' | Should -Be 'hint,disable,abort'
    }
    It 'allows scrolling while the screen changes' {
        foreach ($i in 1..4) { Add-NimbusGuardStep $g scroll 'down' "page$i" | Should -BeNullOrEmpty }
    }
    It 'ignores wait-like tools' {
        foreach ($i in 1..5) { Add-NimbusGuardStep $g wait_for 'done' 'same' | Should -BeNullOrEmpty }
    }
    It 'flags scrolling when the screen is frozen' {
        $null = Add-NimbusGuardStep $g scroll 'down' 'same'
        $null = Add-NimbusGuardStep $g scroll 'down' 'same'
        (Add-NimbusGuardStep $g scroll 'down' 'same').Kind | Should -Be 'repeat'
    }
    It 'resets strikes after three clean steps' {
        foreach ($i in 1..3) { $null = Add-NimbusGuardStep $g click 'x' 'same' }
        foreach ($i in 1..3) { $null = Add-NimbusGuardStep $g click "n$i" "obs$i" }
        foreach ($i in 1..2) { $null = Add-NimbusGuardStep $g click 'y' 'same2' }
        (Add-NimbusGuardStep $g click 'y' 'same2').Level | Should -Be 'hint'
    }
    It 'a real action resets the text-only counter' {
        $null = Add-NimbusGuardText $g
        $null = Add-NimbusGuardText $g
        $null = Add-NimbusGuardStep $g click 'a' 'o1'
        Add-NimbusGuardText $g | Should -BeNullOrEmpty
    }
}

Describe 'Built-in self test (Pester-free fallback)' {
    It 'passes every case' {
        $results = @(Invoke-NimbusGuardSelfTest)
        $results.Count | Should -BeGreaterThan 0
        @($results | Where-Object { -not $_.Passed }).Count | Should -Be 0
    }
}
