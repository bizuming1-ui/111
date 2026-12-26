# 拉取最新提交、安装并运行真机精度自检
#   irm https://raw.githubusercontent.com/bizuming1-ui/111/main/Verify-Nimbus.ps1 | iex
$env:NIMBUS_SELFTEST = '1'
irm https://raw.githubusercontent.com/bizuming1-ui/111/main/install.ps1 | iex
