#!/usr/bin/env node
// Computer-use live demo + measurement (docs/COMPUTER-USE-BENCHMARK-2026-12-15.md).
//
// Real stack, no mocks: Xvfb display, AT-SPI bus, a real GTK app
// (scripts/computer-use-demo-app.py), and DOMINION's own MCP
// computer server (`dominion --computer-mcp`) as the only control
// channel. Phases:
//   A. consent deny mode: unapproved app click must be refused
//   B. consent elicit mode: approval with "결정 저장" checked,
//      then shopping search (type by ref -> click by ref -> verify)
//   C. free-model loop: kilo-auto/free (keyless) decides each next
//      action from the accessibility snapshot until the document
//      task is done; verified against the saved file
// Prints one JSON object with the measured numbers.
import {spawn} from 'node:child_process'
import {mkdtempSync, readFileSync, existsSync} from 'node:fs'
import {tmpdir} from 'node:os'
import path from 'node:path'
import {fileURLToPath} from 'node:url'

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..')
const binary = process.env.DOMINION_BINARY || path.join(root, 'target/debug/dominion')
const work = mkdtempSync(path.join(tmpdir(), 'dominion-cua-demo-'))
const consentFile = path.join(work, 'computer-consent.json')
const savePath = path.join(work, 'doc.txt')
const display = ':99'
const results = {phases: {}, timingsMs: {}}
const children = []
const sleep = ms => new Promise(r => setTimeout(r, ms))

function launch(cmd, args, env) {
  const child = spawn(cmd, args, {env, stdio: ['ignore', 'pipe', 'pipe']})
  children.push(child)
  return child
}

class Mcp {
  constructor(env, onElicit) {
    this.child = spawn(binary, ['--computer-mcp'], {env, stdio: ['pipe', 'pipe', 'inherit']})
    children.push(this.child)
    this.buffer = ''
    this.pending = new Map()
    this.nextId = 1
    this.onElicit = onElicit
    this.child.stdout.setEncoding('utf8')
    this.child.stdout.on('data', chunk => {
      this.buffer += chunk
      let index
      while ((index = this.buffer.indexOf('\n')) >= 0) {
        const line = this.buffer.slice(0, index)
        this.buffer = this.buffer.slice(index + 1)
        if (!line.trim()) continue
        const message = JSON.parse(line)
        if (message.method === 'elicitation/create') {
          const answer = this.onElicit(message.params)
          this.send({jsonrpc: '2.0', id: message.id, result: answer})
        } else if (this.pending.has(message.id)) {
          this.pending.get(message.id)(message)
          this.pending.delete(message.id)
        }
      }
    })
  }
  send(message) {
    this.child.stdin.write(JSON.stringify(message) + '\n')
  }
  request(method, params = {}) {
    const id = this.nextId++
    return new Promise((resolve, reject) => {
      this.pending.set(id, resolve)
      setTimeout(() => reject(new Error(`MCP timeout: ${method}`)), 30000)
      this.send({jsonrpc: '2.0', id, method, params})
    })
  }
  async call(name, args = {}) {
    const started = Date.now()
    const response = await this.request('tools/call', {name, arguments: args})
    const elapsed = Date.now() - started
    const text = response.result?.content?.find(c => c.type === 'text')?.text ?? ''
    let parsed = null
    try { parsed = JSON.parse(text) } catch { /* plain text */ }
    return {isError: response.result?.isError ?? false, text, parsed, raw: response.result, elapsed}
  }
  close() { this.child.kill() }
}

async function snapshotElements(mcp) {
  const snap = await mcp.call('computer_snapshot', {})
  if (snap.isError) throw new Error(`snapshot failed: ${snap.text}`)
  return snap.parsed
}
const find = (snap, name) => snap.elements.find(e => e.name === name)

// AT-SPI registration is asynchronous; poll until the app shows up
// instead of trusting a fixed sleep.
async function waitForElement(mcp, name) {
  for (let i = 0; i < 30; i++) {
    const snap = await snapshotElements(mcp)
    if (find(snap, name)) return snap
    await sleep(500)
  }
  throw new Error(`element never appeared: ${name}`)
}

async function freeModelStep(goal, snap, history) {
  const elements = snap.elements.map(e =>
    `${e.ref} ${e.role} "${e.name}"${e.value ? ` value="${e.value}"` : ''} app=${e.app}`).join('\n')
  const prompt = `You operate a desktop app through accessibility elements.
Goal: ${goal}
Elements now:
${elements}
Actions already taken: ${JSON.stringify(history)}
Reply with exactly one JSON object, no other text:
{"action":"type","ref":"<ref>","text":"<text>"} or {"action":"click","ref":"<ref>"} or {"action":"done"} when the goal is visibly complete.`
  const started = Date.now()
  const response = await fetch('https://api.kilo.ai/api/gateway/chat/completions', {
    method: 'POST',
    headers: {'Content-Type': 'application/json'},
    body: JSON.stringify({
      model: process.env.DEMO_MODEL || 'kilo-auto/free',
      messages: [{role: 'user', content: prompt}],
      temperature: 0,
    }),
  })
  const body = await response.json()
  const content = body.choices?.[0]?.message?.content ?? ''
  const match = content.match(/\{[\s\S]*\}/)
  return {
    decision: match ? JSON.parse(match[0]) : null,
    model: body.model ?? null,
    usage: body.usage ?? null,
    elapsed: Date.now() - started,
    raw: content.slice(0, 200),
  }
}

async function main() {
  const xvfb = launch('Xvfb', [display, '-screen', '0', '1280x800x24'], process.env)
  await sleep(800)
  const busAddress = await new Promise((resolve, reject) => {
    const daemon = launch('dbus-daemon',
      ['--session', '--print-address=1', '--nofork'], process.env)
    let out = ''
    daemon.stdout.setEncoding('utf8')
    daemon.stdout.on('data', chunk => {
      out += chunk
      const line = out.split('\n')[0].trim()
      if (line) resolve(line)
    })
    daemon.on('error', reject)
    setTimeout(() => reject(new Error('dbus-daemon timeout')), 10000)
  })
  const env = {
    ...process.env,
    DISPLAY: display,
    DBUS_SESSION_BUS_ADDRESS: busAddress,
    DOMINION_COMPUTER_CONSENT_FILE: consentFile,
    DEMO_SAVE_PATH: savePath,
    NO_AT_BRIDGE: '0',
  }
  launch('/usr/libexec/at-spi-bus-launcher', ['--launch-immediately'], env)
  await sleep(800)
  launch('python3', [path.join(root, 'scripts/computer-use-demo-app.py')], env)
  await sleep(2500)

  // Phase A: deny mode refuses the unapproved app.
  {
    const mcp = new Mcp({...env, DOMINION_CUA_CONSENT: 'deny'}, () => ({action: 'decline'}))
    await mcp.request('initialize', {protocolVersion: '2025-03-26', capabilities: {}, clientInfo: {name: 'demo', version: '1'}})
    mcp.send({jsonrpc: '2.0', method: 'notifications/initialized'})
    const tools = await mcp.request('tools/list')
    const snap = await waitForElement(mcp, '검색')
    const search = find(snap, '검색')
    const click = await mcp.call('computer_click', {ref: search.ref})
    results.phases.A_deny = {
      toolsListed: tools.result.tools.length,
      snapshotBackend: snap.backend,
      elements: snap.elements.length,
      elementNames: snap.elements.map(e => `${e.role}:${e.name}`),
      snapshotTokens: snap.estimatedTokens,
      clickRefused: click.isError && click.text.includes('CONSENT_REQUIRED'),
      refusal: click.text.slice(0, 120),
    }
    mcp.close()
  }

  // Phase B: elicit mode, remember checked, shopping search.
  const elicitations = []
  const mcp = new Mcp({...env, DOMINION_CUA_CONSENT: 'elicit'}, params => {
    elicitations.push(params.message)
    return {action: 'accept', content: {remember: true}}
  })
  await mcp.request('initialize', {protocolVersion: '2025-03-26', capabilities: {}, clientInfo: {name: 'demo', version: '1'}})
  mcp.send({jsonrpc: '2.0', method: 'notifications/initialized'})
  {
    const started = Date.now()
    let snap = await snapshotElements(mcp)
    const query = find(snap, '검색어')
    const typed = await mcp.call('computer_type', {ref: query.ref, text: '키보드'})
    snap = await snapshotElements(mcp)
    const clicked = await mcp.call('computer_click', {ref: find(snap, '검색').ref})
    await sleep(400)
    snap = await snapshotElements(mcp)
    const resultText = find(snap, '검색 결과')?.value ?? find(snap, '검색 결과')?.name ?? ''
    const shot = await mcp.call('computer_screenshot', {})
    const image = shot.raw?.content?.find(c => c.type === 'image')
    const consent = await mcp.call('computer_consent_status', {})
    results.phases.B_shopping = {
      elicitations: elicitations.length,
      typedVia: typed.parsed?.via, clickedVia: clicked.parsed?.via,
      resultText,
      verified: resultText.includes('89,000원'),
      screenshotPngBytes: image ? Buffer.from(image.data, 'base64').length : 0,
      persistedDecisions: consent.parsed?.persisted ?? null,
      elapsedMs: Date.now() - started,
    }
  }

  // Phase C: free model drives the document task.
  if (!process.env.DEMO_SKIP_MODEL) {
    const started = Date.now()
    const history = []
    let steps = 0, modelMs = 0, tokens = 0, model = null, done = false
    for (let i = 0; i < 8 && !done; i++) {
      const snap = await snapshotElements(mcp)
      const step = await freeModelStep(
        '문서 제목 칸에 "주간 보고서"라고 쓰고 저장 버튼을 눌러라. 저장 상태가 "저장됨"으로 바뀌면 done.',
        snap, history)
      modelMs += step.elapsed
      tokens += step.usage?.total_tokens ?? 0
      model = step.model ?? model
      if (!step.decision) { history.push({error: 'unparseable', raw: step.raw}); break }
      if (step.decision.action === 'done') { done = true; break }
      const args = step.decision.action === 'type'
        ? {ref: step.decision.ref, text: step.decision.text}
        : {ref: step.decision.ref}
      const acted = await mcp.call(`computer_${step.decision.action}`, args)
      steps++
      history.push({...step.decision, ok: !acted.isError, via: acted.parsed?.via})
      if (acted.isError) break
      await sleep(300)
    }
    const snap = await snapshotElements(mcp)
    const savedText = find(snap, '저장 상태')?.value ?? ''
    results.phases.C_freeModel = {
      model, steps, history, modelMs, tokens,
      savedLabel: savedText,
      savedFile: existsSync(savePath) ? readFileSync(savePath, 'utf8') : null,
      verified: existsSync(savePath) && readFileSync(savePath, 'utf8') === '주간 보고서',
      elapsedMs: Date.now() - started,
    }
  }
  mcp.close()
  console.log(JSON.stringify(results, null, 1))
}

main()
  .catch(error => { console.error(error); process.exitCode = 1 })
  .finally(() => children.forEach(child => child.kill()))
