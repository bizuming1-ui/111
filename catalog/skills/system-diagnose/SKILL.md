---
name: system-diagnose
title: 系统诊断
description: 电脑卡顿、磁盘不足、网络异常需要排查时使用。
---

# 系统诊断（只读）
- 进程：Get-Process | Sort-Object WS -Descending | Select-Object -First 10 Name,@{n="MB";e={[int]($_.WS/1MB)}}
- 磁盘：Get-PSDrive -PSProvider FileSystem
- 网络：Test-Connection 1.1.1.1 -Count 2；Get-NetIPConfiguration
只诊断不修复；结束进程、清理文件前先问用户。
