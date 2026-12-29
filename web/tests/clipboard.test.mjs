import test from 'node:test'
import assert from 'node:assert/strict'
import {copyText} from '../src/utils/clipboard.ts'

function setup({write, exec=true}) {
  const created = []
  let writeCalls = 0
  const define = (name, value) => Object.defineProperty(globalThis, name, {value, configurable: true, writable: true})
  define('window', {isSecureContext: true})
  define('navigator', write ? {clipboard: {writeText: async value => { writeCalls += 1; return write(value) }}} : {})
  define('document', {
    activeElement: null,
    createElement() {
      const el = {style: {}, value: '', setAttribute() {}, focus() {}, select() {}, setSelectionRange() {}, remove() {}}
      created.push(el)
      return el
    },
    body: {appendChild() {}},
    execCommand(cmd) { return cmd === 'copy' && exec },
  })
  return {created, writeCalls: () => writeCalls}
}

test('copies synchronously while the click user activation is still alive', async () => {
  const env = setup({write: async () => { throw new Error('must not wait for a denied clipboard API first') }})
  assert.equal(await copyText('answer text'), true)
  assert.equal(env.created.length, 1)
  assert.equal(env.created[0].value, 'answer text')
  assert.equal(env.writeCalls(), 0)
})

test('uses the async clipboard when the copy command is unavailable', async () => {
  let written = ''
  const env = setup({exec: false, write: value => { written = value }})
  assert.equal(await copyText('answer text'), true)
  assert.equal(written, 'answer text')
  assert.equal(env.writeCalls(), 1)
})

test('reports failure instead of pretending the copy succeeded', async () => {
  setup({exec: false, write: async () => { throw new Error('NotAllowedError') }})
  assert.equal(await copyText('cannot copy'), false)
})
