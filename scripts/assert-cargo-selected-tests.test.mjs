import test from 'node:test'
import assert from 'node:assert/strict'
import { summarizeCargoTests } from './assert-cargo-selected-tests.mjs'

test('cargo success with zero matched tests is not accepted as coverage', () => {
  const result = summarizeCargoTests('running 0 tests\n\ntest result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 93 filtered out; finished in 0.00s\n')
  assert.deepEqual(result, { suites: 1, executed: 0 })
})

test('multiple cargo targets aggregate only actual executed tests', () => {
  const output = [
    'test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 22 filtered out; finished in 0.00s',
    'test result: ok. 2 passed; 0 failed; 1 ignored; 0 measured; 7 filtered out; finished in 0.02s',
    'test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s',
  ].join('\n')
  assert.deepEqual(summarizeCargoTests(output), { suites: 3, executed: 3 })
})

test('ignored tests alone are not counted as executed', () => {
  assert.deepEqual(summarizeCargoTests('test result: ok. 0 passed; 0 failed; 2 ignored; 0 measured; 0 filtered out;'), { suites: 1, executed: 0 })
})

test('missing cargo summaries are rejected by caller', () => {
  assert.deepEqual(summarizeCargoTests('Compiling dominion...\nFinished test profile'), { suites: 0, executed: 0 })
})
