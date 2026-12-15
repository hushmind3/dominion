// Frontend consistency gate.
//
// The frontend spec is React + Tailwind CSS components reusing the shared
// primitives and the design tokens in web/src/design-system/tokens.css.
// Guidelines alone do not hold, so this gate fails mechanically when:
//   - a raw .css file exists outside the allowlist (Tailwind entry + tokens)
//   - copied third-party code appears under a vendor/ directory
//   - a hardcoded HEX / rgb() / hsl() color appears in TS/TSX source
//     (colors belong in tokens.css and are referenced by token class names)
//
// Run: npm run gate:frontend   (from web/)
import {readdirSync, readFileSync, statSync} from 'node:fs'
import path from 'node:path'
import {fileURLToPath} from 'node:url'

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..')
const srcRoot = path.join(root, 'web', 'src')

// The only raw CSS allowed: the Tailwind entry point and the token source.
const allowedCss = new Set([
  'web/src/theme.css',
  'web/src/design-system/tokens.css',
])

const failures = []

function walk(dir) {
  for (const entry of readdirSync(dir)) {
    const full = path.join(dir, entry)
    if (statSync(full).isDirectory()) {
      if (entry === 'vendor') {
        failures.push(
          `${path.relative(root, full)}/: vendor copies are not allowed; ` +
          'call external services through their API and build the UI from ' +
          'React + Tailwind components instead',
        )
        continue
      }
      walk(full)
    } else {
      checkFile(full)
    }
  }
}

function checkFile(full) {
  const rel = path.relative(root, full).split(path.sep).join('/')
  if (rel.endsWith('.css')) {
    if (!allowedCss.has(rel)) {
      failures.push(
        `${rel}: raw CSS file is not allowed; express styles as Tailwind ` +
        'utilities on React components (tokens live in ' +
        'web/src/design-system/tokens.css)',
      )
    }
    return
  }
  if (!/\.(ts|tsx)$/.test(rel)) return
  const lines = readFileSync(full, 'utf8').split('\n')
  lines.forEach((line, index) => {
    const hex = line.match(/#(?:[0-9a-fA-F]{8}|[0-9a-fA-F]{6}|[0-9a-fA-F]{4}|[0-9a-fA-F]{3})\b/)
    if (hex) {
      failures.push(
        `${rel}:${index + 1}: hardcoded color ${hex[0]}; add a token to ` +
        'web/src/design-system/tokens.css and use its Tailwind class',
      )
    }
    const fn = line.match(/\b(?:rgb|rgba|hsl|hsla)\(/)
    if (fn) {
      failures.push(
        `${rel}:${index + 1}: hardcoded color function ${fn[0]}...); ` +
        'use a design token class instead',
      )
    }
  })
}

walk(srcRoot)

if (failures.length) {
  console.error('Frontend consistency gate failed:\n')
  for (const failure of failures) console.error('  - ' + failure)
  process.exit(1)
}
console.log('Frontend consistency gate OK')
