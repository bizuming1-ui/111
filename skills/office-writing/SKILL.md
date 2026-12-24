---
name: office-writing
title: 文档写作
description: 在记事本、Word、邮件等处撰写较长文本时使用。
---

# 文档写作
1. open_app 打开目标应用，用 wait_for 确认编辑区出现。
2. 一次 type_text 输入整篇（超过 40 字会自动走剪贴板，速度快且不受输入法影响），不要逐句输入。
3. 不要擅自保存或发送；需要保存时 ctrl+s 后在对话框输入完整路径再回车。
4. 发送邮件或消息前把 sensitive 设为 true。
