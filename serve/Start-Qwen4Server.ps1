#Requires -Version 7.0
# 在有 NVIDIA GPU 的机器上用官方 vLLM 镜像启动 qwen4-35b-a3b（需要 Docker + NVIDIA Container Toolkit）。
# 官方配方: https://recipes.vllm.ai/Qwen/Qwen4-35B-A3B  （FP8：约 40 GB 显存 + 约 21 GB 内存）
# 用法: pwsh -File serve/Start-Qwen4Server.ps1 [-Port 8000] [-Model Qwen/Qwen4-35B-A3B-FP8]
# Nimbus 在另一台机器时，用 SSH 端口转发访问: ssh -L 8000:localhost:8000 user@gpu-host
param([int]$Port = 8000, [string]$Model = 'Qwen/Qwen4-35B-A3B-FP8')
$ErrorActionPreference = 'Stop'
if (-not (Get-Command docker -ErrorAction Ignore)) { throw 'Docker is required' }
$cache = Join-Path $HOME '.cache/huggingface'
[void](New-Item -ItemType Directory -Path $cache -Force)
$speculative = '{"method":"mtp","num_speculative_tokens":3,"index_share_for_mtp_iteration":true}'
# 只监听本机；前缀缓存 + 多模态处理缓存让预缓存通道生效
docker run --rm --gpus all --ipc=host -p "127.0.0.1:${Port}:8000" -v "${cache}:/root/.cache/huggingface" `
    -e VLLM_USE_RUST_FRONTEND=1 vllm/vllm-openai:qwen4 $Model `
    --served-model-name qwen4-35b-a3b --trust-remote-code `
    --enable-prefix-caching --enable-prompt-tokens-details --mm-processor-cache-gb 8 `
    --max-model-len auto --disable-flashinfer-autotune `
    --kv-cache-dtype nvfp4 --attention-config.indexer_kv_dtype fp8 `
    --enable-auto-tool-choice --tool-call-parser qwen4 --reasoning-parser qwen4 `
    --speculative-config $speculative
