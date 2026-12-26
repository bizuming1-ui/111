# Deterministic stuck detector. A module, so StrictMode does not leak into the app.
Set-StrictMode -Version Latest

function New-NimbusGuard {
    return [pscustomobject]@{
        History  = [System.Collections.Generic.List[object]]::new()
        TextOnly = 0
        Strikes  = 0
        Clean    = 0
    }
}

function New-Detection($Guard, [string]$Kind, [string]$Tool) {
    $Guard.Clean = 0
    $Guard.Strikes++
    $level = if ($Guard.Strikes -eq 1) { 'hint' } elseif ($Guard.Strikes -eq 2) { 'disable' } else { 'abort' }
    return [pscustomobject]@{ Kind = $Kind; Level = $level; Tool = $Tool }
}

# Observation is the UI tree text AFTER the action (without timestamps).
# ChangeRatio is the fraction of RGB pixels changed since the previous step (-1 = unknown).
$script:FrozenRatio = 0.0002   # essentially no pixel changed
$script:QuietRatio = 0.02      # clock / caret / small flicker; above this the screen really changed

# Removes clock-like tokens and the frame id so a ticking timer does not look like progress.
function Get-NimbusFingerprint([string]$Observation) {
    return $Observation -replace '(?m)\r?\n#frame\d+$', '' -replace '\b\d{1,2}:\d{2}(:\d{2})?\b', '<time>'
}

# One step "did not move": with a pixel ratio, combine it with the tree instead of trusting text equality.
function Test-NimbusStepStill($Previous, $Current) {
    if ($Current.Ratio -lt 0) { return $Previous.Obs -ceq $Current.Obs }
    if ($Current.Ratio -le $script:FrozenRatio) { return $true }
    if ($Current.Ratio -ge $script:QuietRatio) { return $false }
    return (Get-NimbusFingerprint $Previous.Obs) -ceq (Get-NimbusFingerprint $Current.Obs)
}
function Add-NimbusGuardStep {
    param(
        [Parameter(Mandatory)]$Guard,
        [Parameter(Mandatory)][string]$Tool,
        [string]$Arguments = '',
        [string]$Observation = '',
        [double]$ChangeRatio = -1
    )
    if ($Tool -in 'wait', 'wait_for', 'watch', 'observe', 'zoom') { return $null }
    $Guard.TextOnly = 0
    $h = $Guard.History
    $h.Add([pscustomobject]@{ Sig = "$Tool $Arguments"; Obs = $Observation; Ratio = $ChangeRatio })
    while ($h.Count -gt 8) { $h.RemoveAt(0) }

    if ($h.Count -ge 3) {
        $a = $h[$h.Count - 3]; $b = $h[$h.Count - 2]; $c = $h[$h.Count - 1]
        $same = $a.Sig -ceq $b.Sig -and $b.Sig -ceq $c.Sig
        $still = $c.Obs -and (Test-NimbusStepStill $a $b) -and (Test-NimbusStepStill $b $c)
        # Repeating scroll or keys is normal while the screen keeps changing.
        if ($same -and ($still -or $Tool -notin 'scroll', 'press_keys')) { return New-Detection $Guard 'repeat' $Tool }
        if ($c.Sig -ceq $a.Sig -and $c.Sig -cne $b.Sig -and $c.Obs -ceq $a.Obs -and $c.Obs -cne $b.Obs) { return New-Detection $Guard 'pingpong' $Tool }
        if ($still) { return New-Detection $Guard 'noop' $Tool }
    }
    $Guard.Clean++
    if ($Guard.Clean -ge 3) { $Guard.Strikes = 0 }
    return $null
}

function Add-NimbusGuardText {
    param([Parameter(Mandatory)]$Guard)
    $Guard.TextOnly++
    if ($Guard.TextOnly -ge 3) { return New-Detection $Guard 'text-only' '' }
    return $null
}

# Built-in self test: same cases as tests/Guard.Tests.ps1, no Pester needed.
# Verify-Nimbus.ps1 uses it only when Pester 5 cannot be obtained.
function Invoke-NimbusGuardSelfTest {
    $cases = [ordered]@{
        'detects identical calls' = {
            $g = New-NimbusGuard
            $null = Add-NimbusGuardStep $g click '{"element":1}' 'a'
            $null = Add-NimbusGuardStep $g click '{"element":1}' 'b'
            (Add-NimbusGuardStep $g click '{"element":1}' 'c').Kind -ceq 'repeat'
        }
        'detects no-op with changing arguments' = {
            $g = New-NimbusGuard
            $null = Add-NimbusGuardStep $g click '1' 'same'
            $null = Add-NimbusGuardStep $g click '2' 'same'
            (Add-NimbusGuardStep $g click '3' 'same').Kind -ceq 'noop'
        }
        'detects ping-pong' = {
            $g = New-NimbusGuard
            $null = Add-NimbusGuardStep $g click 'A' 'one'
            $null = Add-NimbusGuardStep $g click 'B' 'two'
            (Add-NimbusGuardStep $g click 'A' 'one').Kind -ceq 'pingpong'
        }
        'detects three text-only replies' = {
            $g = New-NimbusGuard
            $null = Add-NimbusGuardText $g
            $null = Add-NimbusGuardText $g
            (Add-NimbusGuardText $g).Kind -ceq 'text-only'
        }
        'escalates hint, disable, abort' = {
            $g = New-NimbusGuard
            $levels = foreach ($i in 1..5) {
                $r = Add-NimbusGuardStep $g click 'x' 'same'
                if ($r) { $r.Level }
            }
            ($levels -join ',') -ceq 'hint,disable,abort'
        }
        'allows scrolling while the screen changes' = {
            $g = New-NimbusGuard
            $quiet = $true
            foreach ($i in 1..4) { if (Add-NimbusGuardStep $g scroll 'down' "page$i") { $quiet = $false } }
            $quiet
        }
        'ignores wait-like tools' = {
            $g = New-NimbusGuard
            $quiet = $true
            foreach ($i in 1..5) { if (Add-NimbusGuardStep $g wait_for 'done' 'same') { $quiet = $false } }
            $quiet
        }
        'flags scrolling when the screen is frozen' = {
            $g = New-NimbusGuard
            $null = Add-NimbusGuardStep $g scroll 'down' 'same'
            $null = Add-NimbusGuardStep $g scroll 'down' 'same'
            (Add-NimbusGuardStep $g scroll 'down' 'same').Kind -ceq 'repeat'
        }
        'resets strikes after three clean steps' = {
            $g = New-NimbusGuard
            foreach ($i in 1..3) { $null = Add-NimbusGuardStep $g click 'x' 'same' }
            foreach ($i in 1..3) { $null = Add-NimbusGuardStep $g click "n$i" "obs$i" }
            foreach ($i in 1..2) { $null = Add-NimbusGuardStep $g click 'y' 'same2' }
            (Add-NimbusGuardStep $g click 'y' 'same2').Level -ceq 'hint'
        }
        'does not flag a canvas that changed under an identical tree' = {
            $g = New-NimbusGuard
            $quiet = $true
            foreach ($i in 1..4) { if (Add-NimbusGuardStep $g click "$i" 'same' -ChangeRatio 0.2) { $quiet = $false } }
            $quiet
        }
        'flags frozen pixels even when a clock ticks in the tree' = {
            $g = New-NimbusGuard
            $null = Add-NimbusGuardStep $g click '1' 'Time 10:00:01' -ChangeRatio 0
            $null = Add-NimbusGuardStep $g click '2' 'Time 10:00:02' -ChangeRatio 0
            (Add-NimbusGuardStep $g click '3' 'Time 10:00:03' -ChangeRatio 0).Kind -ceq 'noop'
        }
        'ignores small flicker from a timer' = {
            $g = New-NimbusGuard
            $null = Add-NimbusGuardStep $g click '1' "Ad ends in 0:09`n#frame1" -ChangeRatio 0.005
            $null = Add-NimbusGuardStep $g click '2' "Ad ends in 0:07`n#frame2" -ChangeRatio 0.005
            (Add-NimbusGuardStep $g click '3' "Ad ends in 0:05`n#frame3" -ChangeRatio 0.005).Kind -ceq 'noop'
        }
        'keeps quiet progress that changes the tree' = {
            $g = New-NimbusGuard
            $quiet = $true
            foreach ($i in 1..4) { if (Add-NimbusGuardStep $g click "$i" "Display is $i" -ChangeRatio 0.003) { $quiet = $false } }
            $quiet
        }
        'a real action resets the text-only counter' = {
            $g = New-NimbusGuard
            $null = Add-NimbusGuardText $g
            $null = Add-NimbusGuardText $g
            $null = Add-NimbusGuardStep $g click 'a' 'o1'
            $null -eq (Add-NimbusGuardText $g)
        }
    }
    foreach ($name in $cases.Keys) {
        $passed = $false
        try { $passed = [bool](& $cases[$name]) } catch { $passed = $false }
        [pscustomobject]@{ Name = $name; Passed = $passed }
    }
}

Export-ModuleMember -Function New-NimbusGuard, Add-NimbusGuardStep, Add-NimbusGuardText, Invoke-NimbusGuardSelfTest
