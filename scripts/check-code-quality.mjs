// Code-quality ratchet (audit recovery 2, search rounds 27-29).
//
// The size ratchet only freezes file growth. This gate mechanically
// freezes three more decay channels, each measured, none claimed
// beyond what the measurement actually is:
//   - duplication: normalized 8-line windows shared across files
//     (test files excluded). Total may only shrink.
//   - branch-heavy functions: crude branch count (if/match/for/
//     while/&&/||/?) per Rust fn. This is a cognitive-complexity
//     PROXY, not Sonar cognitive complexity. Functions over the
//     threshold are frozen per function; new ones fail.
//   - import boundaries: crates/ must not import product modules
//     (crate::api/state/addons); web pages must not import other
//     pages. Zero tolerance, currently zero violations.
// Baseline: scripts/code-quality-baseline.json
// Regenerate only when a split/dedup lands:
//   node scripts/check-code-quality.mjs --write-baseline
// Run: npm run gate:quality   (from web/)
import {readdirSync, readFileSync, statSync, writeFileSync} from 'node:fs'
import path from 'node:path'
import {fileURLToPath} from 'node:url'

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..')
const baselinePath = path.join(root, 'scripts', 'code-quality-baseline.json')
const BRANCH_LIMIT = 60

function walk(dir, out = []) {
  for (const entry of readdirSync(dir)) {
    const full = path.join(dir, entry)
    if (statSync(full).isDirectory()) walk(full, out)
    else if (/\.(rs|ts|tsx)$/.test(entry)) out.push(full)
  }
  return out
}
const files = ['src', 'crates', 'web/src']
  .flatMap(dir => walk(path.join(root, dir)))
  .map(full => ({full, rel: path.relative(root, full).split(path.sep).join('/')}))
const isTest = rel => /test/.test(rel)

// --- duplication ---
const seen = new Map()
let dupWindows = 0
for (const {full, rel} of files) {
  if (isTest(rel)) continue
  const lines = readFileSync(full, 'utf8').split('\n')
    .map(l => l.trim()).filter(l => l && !l.startsWith('//'))
  for (let i = 0; i + 8 <= lines.length; i++) {
    const key = lines.slice(i, i + 8).join('\n')
    if (seen.has(key) && seen.get(key) !== rel) dupWindows++
    else seen.set(key, rel)
  }
}

// --- branch-heavy functions (proxy) ---
const heavy = {}
for (const {full, rel} of files) {
  if (!rel.endsWith('.rs') || isTest(rel)) continue
  const src = readFileSync(full, 'utf8')
  const re = /^\s*(pub(\(crate\))?\s+)?(async\s+)?fn\s+(\w+)/gm
  const starts = []
  let m
  while ((m = re.exec(src))) starts.push({name: m[4], idx: m.index})
  starts.forEach((s, i) => {
    const body = src.slice(s.idx, starts[i + 1]?.idx ?? src.length)
    const branches = (body.match(/\b(if|match|for|while)\b|&&|\|\||\?/g) || []).length
    if (branches > BRANCH_LIMIT) heavy[`${rel}::${s.name}`] = branches
  })
}

// --- import boundaries (zero tolerance) ---
const boundary = []
for (const {full, rel} of files) {
  const src = readFileSync(full, 'utf8')
  if (rel.startsWith('crates/') && /crate::(api|state|addons)::/.test(src))
    boundary.push(`${rel}: crate imports product module (api/state/addons)`)
  if (rel.startsWith('web/src/pages/')) {
    for (const m of src.matchAll(/from\s+['"](\.[^'"]+)['"]/g))
      if (/pages\//.test(m[1]) && !m[1].startsWith('./'))
        boundary.push(`${rel}: page imports another page (${m[1]})`)
  }
}

if (process.argv.includes('--write-baseline')) {
  writeFileSync(baselinePath, JSON.stringify({dupWindows, heavy}, null, 1) + '\n')
  console.log(`baseline written: dupWindows=${dupWindows}, heavyFns=${Object.keys(heavy).length}`)
  process.exit(0)
}

const baseline = JSON.parse(readFileSync(baselinePath, 'utf8'))
const failures = [...boundary]
if (dupWindows > baseline.dupWindows)
  failures.push(`duplication grew ${baseline.dupWindows} -> ${dupWindows} shared 8-line windows; extract instead of copying`)
for (const [fn, branches] of Object.entries(heavy)) {
  const frozen = baseline.heavy[fn]
  if (frozen === undefined)
    failures.push(`${fn}: new branch-heavy function (${branches} > ${BRANCH_LIMIT}); split by responsibility`)
  else if (branches > frozen)
    failures.push(`${fn}: branches grew ${frozen} -> ${branches}; frozen, split instead of growing`)
}
for (const fn of Object.keys(baseline.heavy))
  if (!(fn in heavy))
    failures.push(`${fn}: no longer branch-heavy; remove it from scripts/code-quality-baseline.json`)

if (failures.length) {
  console.error('Code quality gate FAILED:')
  for (const f of failures) console.error(' - ' + f)
  process.exit(1)
}
console.log(`Code quality gate OK: dupWindows=${dupWindows} (frozen ${baseline.dupWindows}), ` +
  `heavyFns=${Object.keys(heavy).length} frozen, boundary violations=0`)
