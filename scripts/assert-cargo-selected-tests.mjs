// Guard filtered Rust tests: cargo test exits successfully when a filter matches 0 tests.
import { spawn } from 'node:child_process'
import { fileURLToPath } from 'node:url'

export function summarizeCargoTests(output) {
  const summaryPattern = /^\s*test result:\s*(?:ok|FAILED)\.\s*(\d+) passed;\s*(\d+) failed;\s*(\d+) ignored;\s*(\d+) measured;\s*(\d+) filtered out;/gm
  let suites = 0
  let executed = 0
  for (const match of output.matchAll(summaryPattern)) {
    suites += 1
    executed += Number(match[1]) + Number(match[2])
  }
  return { suites, executed }
}

export async function runSelectedCargoTests(args, options = {}) {
  if (!args.length || args.includes('--help') || args.includes('--list')) {
    throw new Error('Usage: node scripts/assert-cargo-selected-tests.mjs [cargo test arguments including a test filter]')
  }
  const run = options.spawn ?? spawn
  const child = run('cargo', ['test', ...args], { stdio: ['inherit', 'pipe', 'inherit'] })
  let output = ''
  child.stdout?.on('data', chunk => {
    process.stdout.write(chunk)
    output += chunk.toString()
  })
  const result = await new Promise((resolve, reject) => {
    child.on('error', reject)
    child.on('close', (code, signal) => resolve({ code, signal }))
  })
  if (result.code !== 0 || result.signal) {
    throw new Error('cargo test failed (exit=' + result.code + ', signal=' + result.signal + ')')
  }
  const summary = summarizeCargoTests(output)
  if (summary.suites === 0 || summary.executed === 0) {
    throw new Error('Filtered cargo test selected zero runnable tests; verify the module and test name')
  }
  console.log('Verified ' + summary.executed + ' executed Rust test(s) across ' + summary.suites + ' suite(s)')
  return summary
}

if (process.argv[1] && fileURLToPath(import.meta.url) === process.argv[1]) {
  runSelectedCargoTests(process.argv.slice(2)).catch(error => {
    console.error(error.message)
    process.exitCode = 1
  })
}
