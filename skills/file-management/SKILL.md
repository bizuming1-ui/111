---
name: file-management
title: File management
description: Count, find, copy, move or rename files; prefer PowerShell over GUI.
---

# File management
1. Read-only survey first: Get-ChildItem -LiteralPath <dir> -File | Group-Object Extension | Sort-Object Count -Descending
2. Rehearse moves/renames with -WhatIf and tell the user the plan.
3. Always use -LiteralPath; Downloads is $HOME\Downloads.
4. Never overwrite same-named files; deletion needs user approval.
5. Select only needed columns to avoid truncated output.
