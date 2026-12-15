import test from 'node:test'
import assert from 'node:assert/strict'
import {clipboardImageFiles, isClipboardImage} from '../src/utils/clipboardImages.ts'

const png = (name = '') => new File([new Uint8Array([137, 80, 78, 71])], name, {type: 'image/png'})
const text = (value, type = 'text/plain') => new File([value], '', {type})

test('only image payloads are treated as pasted images', () => {
  assert.equal(isClipboardImage('image/png'), true)
  assert.equal(isClipboardImage('IMAGE/JPEG'), true)
  assert.equal(isClipboardImage('image/tiff'), true)
  assert.equal(isClipboardImage('text/plain'), false)
  assert.equal(isClipboardImage(''), false)
})

test('an unsupported image format still reaches the composer so it can explain', () => {
  const files = clipboardImageFiles({files: [new File(['x'], '', {type: 'image/tiff'})], items: []})
  assert.equal(files.length, 1)
  assert.match(files[0].name, /^pasted-image-\d{8}-\d{6}\.tiff$/)
})

test('a screenshot on the clipboard becomes a named png attachment', () => {
  const files = clipboardImageFiles({files: [png()], items: []}, new Date(2026, 11, 13, 11, 42, 10))
  assert.equal(files.length, 1)
  assert.equal(files[0].type, 'image/png')
  assert.equal(files[0].name, 'pasted-image-20261213-114210.png')
})

test('a pasted file keeps the name it already has', () => {
  const files = clipboardImageFiles({files: [png('capture.png')], items: []})
  assert.equal(files[0].name, 'capture.png')
})

test('text and unsupported files are left to the browser', () => {
  assert.deepEqual(clipboardImageFiles(null), [])
  assert.deepEqual(clipboardImageFiles({files: [], items: []}), [])
  assert.deepEqual(clipboardImageFiles({files: [text('hello')], items: []}), [])
  assert.deepEqual(clipboardImageFiles({files: [new File(['x'], 'a.pdf', {type: 'application/pdf'})], items: []}), [])
})

test('an image offered only as a clipboard item is still collected', () => {
  const file = png('from-item.png')
  const items = [
    {kind: 'string', type: 'text/html', getAsFile: () => null},
    {kind: 'file', type: 'image/png', getAsFile: () => file},
  ]
  const files = clipboardImageFiles({files: [], items})
  assert.equal(files.length, 1)
  assert.equal(files[0].name, 'from-item.png')
})

test('the same image listed twice is attached once', () => {
  const file = png('once.png')
  const files = clipboardImageFiles({files: [file, file], items: []})
  assert.equal(files.length, 1)
})
