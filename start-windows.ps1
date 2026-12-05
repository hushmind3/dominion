$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot
if (-not (Get-Command node -ErrorAction SilentlyContinue)) { throw 'Node.js 24.12+ required.' }
npm.cmd install --prefix .runtime --no-audit --no-fund --save-exact @openai/codex@0.174.0
if ($LASTEXITCODE -ne 0) { throw 'Official Codex installation failed.' }
npm.cmd ci --prefix web
if ($LASTEXITCODE -ne 0) { throw 'GUI dependencies failed.' }
npm.cmd --prefix web run build
if ($LASTEXITCODE -ne 0) { throw 'GUI build failed.' }
node bridge/main.mjs
