$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot
$env:CODEX_HOME = Join-Path $PSScriptRoot '.runtime/codex-home'
$pkg = Get-Content '.runtime/node_modules/@openai/codex/package.json' -Raw | ConvertFrom-Json
$entry = Join-Path '.runtime/node_modules/@openai/codex' $pkg.bin.codex
node $entry @args
