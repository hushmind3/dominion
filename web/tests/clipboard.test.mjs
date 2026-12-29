import test from 'node:test'
import assert from 'node:assert/strict'
import {copyText} from '../src/utils/clipboard.ts'

function setup({write, exec=true}) {
  const created = []
  const define = (name, value) => Object.defineProperty(globalThis, name, {value, configurable: true, writable: true})
  define('window', {isSecureContext: true})
  define('navigator', write ? {clipboard: {writeText: write}} : {})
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
  return created
}

test('uses the async clipboard when the browser allows it', async () => {
  let written = ''
  setup({write: async value => { written = value }})
  assert.equal(await copyText('answer text'), true)
  assert.equal(written, 'answer text')
})

test('falls back to the copy command when clipboard permission is denied', async () => {
  const created = setup({write: async () => { throw new Error('NotAllowedError') }})
  assert.equal(await copyText('denied but copied'), true)
  assert.equal(created.length, 1)
  assert.equal(created[0].value, 'denied but copied')
})

test('reports failure instead of pretending the copy succeeded', async () => {
  setup({write: async () => { throw new Error('NotAllowedError') }, exec: false})
  assert.equal(await copyText('cannot copy'), false)
})
