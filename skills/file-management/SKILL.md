---
name: file-management
title: 文件整理
description: 统计、查找、复制、移动、重命名文件时使用；优先用 PowerShell 而不是点界面。
---

# 文件整理
1. 先只读统计：Get-ChildItem -LiteralPath <目录> -File | Group-Object Extension | Sort-Object Count -Descending
2. 移动/重命名前先加 -WhatIf 预演，把计划告诉用户。
3. 路径一律用 -LiteralPath；下载目录是 $HOME\Downloads。
4. 不覆盖同名文件；删除必须让用户确认。
5. 输出只取需要的列，避免超长被截断。
