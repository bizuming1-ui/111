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
function Add-NimbusGuardStep {
    param(
        [Parameter(Mandatory)]$Guard,
        [Parameter(Mandatory)][string]$Tool,
        [string]$Arguments = '',
        [string]$Observation = ''
    )
    if ($Tool -in 'wait', 'wait_for', 'watch', 'observe', 'zoom') { return $null }
    $Guard.TextOnly = 0
    $h = $Guard.History
    $h.Add([pscustomobject]@{ Sig = "$Tool $Arguments"; Obs = $Observation })
    while ($h.Count -gt 8) { $h.RemoveAt(0) }

    if ($h.Count -ge 3) {
        $a = $h[$h.Count - 3]; $b = $h[$h.Count - 2]; $c = $h[$h.Count - 1]
        $same = $a.Sig -ceq $b.Sig -and $b.Sig -ceq $c.Sig
        $still = $c.Obs -and $a.Obs -ceq $b.Obs -and $b.Obs -ceq $c.Obs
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

Export-ModuleMember -Function New-NimbusGuard, Add-NimbusGuardStep, Add-NimbusGuardText
