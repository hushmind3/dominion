@echo off
setlocal EnableExtensions
cd /d "%~dp0"
where node >nul 2>nul || (echo Node.js 24 or newer is required. & exit /b 1)
where npm >nul 2>nul || (echo npm is required. & exit /b 1)
if not exist "node_modules\@earendil-works\pi-coding-agent" (
  if exist "package-lock.json" (
    call npm ci --no-audit --no-fund || exit /b 1
  ) else (
    call npm install --ignore-scripts --no-audit --no-fund || exit /b 1
  )
)
if not exist "web\node_modules\vite" (
  call npm ci --prefix web --no-audit --no-fund || exit /b 1
)
echo DOMINION PC starting with official Pi.
call npm start
