# CUA-Skill 一键复现脚本（FR-D01）
# 用法（仓库根目录）: pwsh deploy/repro.ps1 [-SkipEval]
param([switch]$SkipEval)

$ErrorActionPreference = "Stop"
$repo = Split-Path -Parent $PSScriptRoot
Set-Location $repo

Write-Host "[1/4] 环境检查"
python deploy/bootstrap.py --check
if ($LASTEXITCODE -ne 0) { Write-Host "环境检查未通过（退出码 $LASTEXITCODE）"; exit $LASTEXITCODE }

Write-Host "[2/4] 初始化数据库"
python deploy/bootstrap.py --init-db
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

Write-Host "[3/4] 导入技能库"
python deploy/bootstrap.py --import-skills
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

if (-not $SkipEval) {
    Write-Host "[4/4] 评测运行（骨架阶段：输出运行计划）"
    python -m eval.runner --set default --round 1 --dry-run
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
}

Write-Host "完成：bootstrap 流程结束。"