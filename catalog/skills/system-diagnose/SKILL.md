---
name: system-diagnose
title: System diagnostics
description: Troubleshoot slowness, low disk space or network problems.
---

# System diagnostics (read-only)
- Processes: Get-Process | Sort-Object WS -Descending | Select-Object -First 10 Name,@{n="MB";e={[int]($_.WS/1MB)}}
- Disks: Get-PSDrive -PSProvider FileSystem
- Network: Test-Connection 1.1.1.1 -Count 2; Get-NetIPConfiguration
Diagnose only; ask before ending processes or cleaning files.
