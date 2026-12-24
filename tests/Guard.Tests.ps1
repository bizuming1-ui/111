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
}
