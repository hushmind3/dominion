#!/bin/sh
set -eu
cd "$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)"
command -v node >/dev/null 2>&1 || { echo "Node.js 24 or newer is required"; exit 1; }
command -v npm >/dev/null 2>&1 || { echo "npm is required"; exit 1; }
if [ ! -d node_modules/@earendil-works/pi-coding-agent ]; then npm ci --no-audit --no-fund; fi
if [ ! -d web/node_modules/vite ]; then npm ci --prefix web --no-audit --no-fund; fi
exec npm start
