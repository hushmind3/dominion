// Code-size ratchet (audit recovery, search round 24).
//
// Line caps are a smoke detector, not the quality criterion:
// boundaries and change frequency decide splits. What this gate
// does mechanically enforce:
//   - a NEW Rust file over 600 lines, or TS/TSX file over 500,
//     fails (it is not in the baseline);
//   - a baselined oversized file that grows past its recorded
//     line count fails (ratchet freeze, per file);
//   - a baselined file that shrinks to/under the limit must be
//     removed from the baseline, so the list only ever shrinks.
// Split order is hotspot (size x change frequency), not size
// alone. Cognitive complexity, duplication and import-boundary
// checks are NOT covered here and must not be claimed from this.
//
// Baseline: scripts/code-ratchet-baseline.json
// Regenerate only when a split lands: node scripts/check-code-ratchet.mjs --write-baseline
// Run: npm run gate:ratchet   (from web/)
import {readdirSync, readFileSync, statSync, writeFileSync} from 'node:fs'
import path from 'node:path'
import {fileURLToPath} from 'node:url'

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..')
const baselinePath = path.join(root, 'scripts', 'code-ratchet-baseline.json')
const LIMITS = {'.rs': 600, '.ts': 500, '.tsx': 500}
const SCAN = ['src', 'crates', 'web/src']

function walk(dir, out = []) {
  for (const entry of readdirSync(dir)) {
    const full = path.join(dir, entry)
    if (statSync(full).isDirectory()) walk(full, out)
    else if (LIMITS[path.extname(entry)]) out.push(full)
  }
  return out
}

const files = SCAN.flatMap(dir => walk(path.join(root, dir)))
  .map(full => ({
    rel: path.relative(root, full).split(path.sep).join('/'),
    lines: readFileSync(full, 'utf8').split('\n').length - 1,
    limit: LIMITS[path.extname(full)],
  }))
  .sort((a, b) => b.lines - a.lines)

if (process.argv.includes('--write-baseline')) {
  const baseline = {}
  for (const f of files) if (f.lines > f.limit) baseline[f.rel] = f.lines
  writeFileSync(baselinePath, JSON.stringify(baseline, null, 1) + '\n')
  console.log(`baseline written: ${Object.keys(baseline).length} oversized files frozen`)
  process.exit(0)
}

const baseline = JSON.parse(readFileSync(baselinePath, 'utf8'))
const failures = []
for (const f of files) {
  const frozen = baseline[f.rel]
  if (frozen === undefined) {
    if (f.lines > f.limit)
      failures.push(`${f.rel}: ${f.lines} lines exceeds new-file limit ${f.limit}; split by responsibility or record a reviewed baseline entry`)
  } else if (f.lines > frozen) {
    failures.push(`${f.rel}: grew ${frozen} -> ${f.lines} lines; oversized files are ratchet-frozen, split instead of growing`)
  } else if (f.lines <= f.limit) {
    failures.push(`${f.rel}: now ${f.lines} lines (limit ${f.limit}); remove it from scripts/code-ratchet-baseline.json`)
  }
}
for (const rel of Object.keys(baseline)) {
  if (!files.some(f => f.rel === rel))
    failures.push(`${rel}: in baseline but no longer exists; remove it from scripts/code-ratchet-baseline.json`)
}

if (failures.length) {
  console.error('Code ratchet gate FAILED:')
  for (const failure of failures) console.error(' - ' + failure)
  process.exit(1)
}
const over1200 = files.filter(f => f.lines > 1200)
console.log(`Code ratchet gate OK: ${files.length} files scanned, ${Object.keys(baseline).length} frozen oversized, ${over1200.length} over 1200 lines`)
