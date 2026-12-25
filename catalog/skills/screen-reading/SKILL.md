---
name: screen-reading
title: Screen content extraction
description: Turn information from screens, pages or apps into lists or tables.
---

# Content extraction
1. Read the accessibility tree text first, then the screenshot.
2. Scroll and record when content overflows; repeated content means the end.
3. For pages that allow ctrl+a, ctrl+c, read the clipboard with run_powershell Get-Clipboard -Raw.
4. Report only what you actually saw; say when unreadable.
