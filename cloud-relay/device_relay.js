// DOMINION per-account cloud sync + PC/device model relay.
// Every route is scoped to the bearer session's account id; no endpoint accepts
// a caller-supplied owner.

const DVC_PREFIX = 'device/';
const DVC_ONLINE_SECONDS = 90;
export const RELAY_WAIT_CAP_SECONDS = 5;
export const RELAY_HEARTBEAT_SECONDS = 60;
const DVC_RELAY_WAIT_MS = 100000;
const DVC_SYNC_MAX = 1900000;
const DVC_RELAY_BODY_MAX = 400000;
const DVC_RELAY_RESPONSE_MAX = 1500000;

const now10 = () => Math.floor(Date.now() / 1000);

const json = (data, status = 200) => new Response(JSON.stringify(data), {
  status,
  headers: { 'content-type': 'application/json; charset=utf-8', 'cache-control': 'no-store' },
});

const err = (message, status = 400) => json({ error: message }, status);

const maxBody = async (request, limit = 150000) => {
  if (Number(request.headers.get('content-length') || 0) > limit) throw new Error('Request too large');
  const text = await request.text();
  if (text.length > limit) throw new Error('Request too large');
  return JSON.parse(text);
};

const b64url = (data) => btoa(String.fromCharCode(...new Uint8Array(data)))
  .replace(/=/g, '').replace(/\+/g, '-').replace(/\//g, '_');

const hashToken = async (value) => b64url(await crypto.subtle.digest('SHA-256', new TextEncoder().encode(value)));

// Matches the Worker's account(request, env) lookup. The Worker may pass its own
// `account` through the environment for app-session handling; owner sessions
// resolve directly from D1.
async function dvcAccount(request, env) {
  if (typeof env.account === 'function') return env.account(request, env);
  const token = /^Bearer ([A-Za-z0-9_-]{32,})$/.exec(request.headers.get('authorization') || '')?.[1];
  if (!token) return null;
  return env.DB.prepare('SELECT a.id, a.credits FROM sessions s JOIN accounts a ON a.id=s.account_id WHERE s.token_hash=? AND s.expires_at>?')
    .bind(await hashToken(token), now10()).first();
}

export function dvcText(value, max) {
  return typeof value === 'string' ? value.slice(0, max) : '';
}

export function dvcId(value) {
  return typeof value === 'string' && /^[A-Za-z0-9_-]{8,64}$/.test(value) ? value : null;
}

export function dvcModels(value) {
  if (!Array.isArray(value)) return [];
  const seen = new Set();
  const out = [];
  for (const item of value.slice(0, 64)) {
    if (!item) continue;
    const id = dvcText(typeof item === 'string' ? item : item.id, 120).trim();
    if (!id || seen.has(id)) continue;
    seen.add(id);
    const name = dvcText(typeof item === 'object' ? item.name : '', 120).trim() || id;
    const entry = { id, name };
    const context = Number(typeof item === 'object' ? item.context : 0);
    if (Number.isFinite(context) && context > 0) entry.context = Math.min(Math.floor(context), 1e7);
    out.push(entry);
  }
  return out;
}

export function dvcModelName(model, device) {
  const id = dvcText(model && model.id, 120).trim();
  let label = dvcText(model && model.name, 120).trim() || id;
  label = label.replace(/^Strata\s*[\u00B7:\-|]\s*/i, '').trim() || id;
  const machine = dvcText(device && device.name, 80).trim() || dvcText(device && device.platform, 40) || 'PC';
  if (!label || label === machine) return label || machine;
  return (machine + ' \u00B7 ' + label).slice(0, 160);
}

export async function dvcCleanup(env) {
  const cutoff = now10() - 86400;
  await env.DB.prepare('DELETE FROM cloud_relay_requests WHERE created_at < ?').bind(cutoff).run();
  await env.DB.prepare("UPDATE cloud_devices SET status='offline' WHERE status='online' AND last_seen < ?").bind(now10() - 3600).run();
}

export async function dvcModelList(env, user) {
  const rows = await env.DB.prepare("SELECT device_id,name,platform,models,last_seen,status FROM cloud_devices WHERE user_id=? AND status='online'").bind(user.id).all();
  const out = [];
  const fresh = now10() - DVC_ONLINE_SECONDS;
  for (const device of rows.results || []) {
    if (Number(device.last_seen) < fresh) continue;
    let models = [];
    try { models = JSON.parse(device.models || '[]'); } catch { models = []; }
    for (const model of models) {
      out.push({
        id: DVC_PREFIX + device.device_id + '/' + model.id,
        name: dvcModelName(model, device),
        object: 'model',
        free: true,
        provider: 'device',
        device_id: device.device_id,
        device_name: device.name || '',
        platform: device.platform || '',
        relay: true,
      });
    }
  }
  return out;
}

export async function dvcSyncRoute(request, env) {
  const user = await dvcAccount(request, env);
  if (!user) return err('Unauthorized', 401);
  if (user.scope === 'app') return err('Owner login required', 403);
  if (request.method === 'GET') {
    // Check the small metadata row first so an unchanged device never reads
    // the full 1.59 MB snapshot payload (which exceeds the free-plan CPU cap).
    const meta = await env.DB.prepare('SELECT version,updated_at,device_id FROM cloud_user_state WHERE user_id=?').bind(user.id).first();
    if (!meta) return json({ version: 0, payload: null, updated_at: null, device_id: null });
    const since = Number(new URL(request.url).searchParams.get('since') || -1);
    if (Number.isFinite(since) && since === Number(meta.version)) {
      return json({ version: meta.version, unchanged: true, updated_at: meta.updated_at });
    }
    const row = await env.DB.prepare('SELECT payload FROM cloud_user_state WHERE user_id=?').bind(user.id).first();
    let payload = null;
    try { payload = JSON.parse(row && row.payload || 'null'); } catch { payload = null; }
    return json({ version: meta.version, payload, updated_at: meta.updated_at, device_id: meta.device_id });
  }
  if (request.method !== 'PUT') return err('Method not allowed', 405);
  if (Number(request.headers.get('content-length') || 0) > DVC_SYNC_MAX + 20000) return err('Snapshot too large', 413);
  const body = await maxBody(request, DVC_SYNC_MAX + 20000);
  const base = Number(body.base_version);
  if (!Number.isSafeInteger(base) || base < 0) return err('base_version required', 400);
  if (!body.payload || typeof body.payload !== 'object') return err('payload required', 400);
  const payload = JSON.stringify(body.payload);
  if (payload.length > DVC_SYNC_MAX) return err('Snapshot too large', 413);
  const device = dvcId(body.device_id) || '';
  const stamp = now10();
  const existing = await env.DB.prepare('SELECT version FROM cloud_user_state WHERE user_id=?').bind(user.id).first();
  if (!existing) {
    if (base !== 0) return json({ error: 'sync_conflict', version: 0 }, 409);
    const inserted = await env.DB.prepare('INSERT INTO cloud_user_state(user_id,version,payload,size,device_id,updated_at) VALUES(?,1,?,?,?,?) ON CONFLICT(user_id) DO NOTHING').bind(user.id, payload, payload.length, device, stamp).run();
    if (!inserted.meta || inserted.meta.changes !== 1) return json({ error: 'sync_conflict', version: 1 }, 409);
    return json({ version: 1, size: payload.length, updated_at: stamp });
  }
  if (Number(existing.version) !== base) {
    return json({ error: 'sync_conflict', version: existing.version }, 409);
  }
  const updated = await env.DB.prepare('UPDATE cloud_user_state SET version=version+1, payload=?, size=?, device_id=?, updated_at=? WHERE user_id=? AND version=?').bind(payload, payload.length, device, stamp, user.id, base).run();
  if (!updated.meta || updated.meta.changes !== 1) {
    const latest = await env.DB.prepare('SELECT version FROM cloud_user_state WHERE user_id=?').bind(user.id).first();
    return json({ error: 'sync_conflict', version: latest ? latest.version : base }, 409);
  }
  return json({ version: base + 1, size: payload.length, updated_at: stamp });
}

export function relayWaitSeconds(value) {
  const wait = Number(value || 0);
  if (!Number.isFinite(wait)) return 0;
  return Math.min(Math.max(wait, 0), RELAY_WAIT_CAP_SECONDS);
}

async function heartbeatDevice(env, userId, deviceId, stamp) {
  await env.DB.prepare("UPDATE cloud_devices SET status='online', last_seen=? WHERE user_id=? AND device_id=?").bind(stamp, userId, deviceId).run();
}

export async function dvcDeviceRoute(request, env, path, url) {
  const user = await dvcAccount(request, env);
  if (!user) return err('Unauthorized', 401);
  if (user.scope === 'app') return err('Owner login required', 403);
  const sub = path.slice('/v1/devices'.length) || '/';
  if (sub === '/register' && request.method === 'POST') {
    const body = await maxBody(request, 250000);
    const deviceId = dvcId(body.device_id);
    if (!deviceId) return err('device_id required', 400);
    const name = dvcText(body.name, 80).trim() || 'DOMINION';
    const platform = dvcText(body.platform, 40).trim() || 'desktop';
    const models = dvcModels(body.models);
    const stamp = now10();
    await env.DB.prepare("INSERT INTO cloud_devices(user_id,device_id,name,platform,models,status,last_seen,created_at) VALUES(?,?,?,?,?,'online',?,?) ON CONFLICT(user_id,device_id) DO UPDATE SET name=excluded.name, platform=excluded.platform, models=excluded.models, status='online', last_seen=excluded.last_seen").bind(user.id, deviceId, name, platform, JSON.stringify(models), stamp, stamp).run();
    return json({ ok: true, device: { device_id: deviceId, name, platform, models, online: true, last_seen: stamp }, model_ids: models.map((model) => DVC_PREFIX + deviceId + '/' + model.id) });
  }
  if (sub === '/' && request.method === 'GET') {
    const rows = await env.DB.prepare('SELECT device_id,name,platform,models,status,last_seen,created_at FROM cloud_devices WHERE user_id=? ORDER BY last_seen DESC LIMIT 50').bind(user.id).all();
    const fresh = now10() - DVC_ONLINE_SECONDS;
    const devices = (rows.results || []).map((device) => {
      let models = [];
      try { models = JSON.parse(device.models || '[]'); } catch { models = []; }
      return {
        device_id: device.device_id,
        name: device.name,
        platform: device.platform,
        models,
        online: device.status === 'online' && Number(device.last_seen) >= fresh,
        last_seen: device.last_seen,
        created_at: device.created_at,
      };
    });
    const sync = await env.DB.prepare('SELECT version,updated_at FROM cloud_user_state WHERE user_id=?').bind(user.id).first();
    return json({ devices, sync: sync ? { version: sync.version, updated_at: sync.updated_at } : { version: 0, updated_at: null } });
  }
  if (sub === '/relay' && request.method === 'GET') {
    const deviceId = dvcId(url.searchParams.get('device_id'));
    if (!deviceId) return err('device_id required', 400);
    const owned = await env.DB.prepare('SELECT device_id,status,last_seen FROM cloud_devices WHERE user_id=? AND device_id=?').bind(user.id, deviceId).first();
    if (!owned) return err('Unknown device', 404);
    const wait = relayWaitSeconds(url.searchParams.get('wait'));
    const deadline = Date.now() + wait * 1000;
    // Heartbeat outside the poll loop, and only when the stored last_seen is at
    // least 60 s old. With a <=5 s poll this performs at most one write/minute.
    const nowSec = now10();
    let lastHeartbeatAt = Number(owned.last_seen) || 0;
    if (owned.status !== 'online' || nowSec - lastHeartbeatAt >= RELAY_HEARTBEAT_SECONDS) {
      await heartbeatDevice(env, user.id, deviceId, nowSec);
      lastHeartbeatAt = nowSec;
    }
    let first = true;
    while (true) {
      const row = await env.DB.prepare("SELECT id,model,body,created_at FROM cloud_relay_requests WHERE user_id=? AND device_id=? AND status='pending' ORDER BY created_at LIMIT 1").bind(user.id, deviceId).first();
      if (row) {
        const claimed = await env.DB.prepare("UPDATE cloud_relay_requests SET status='running', claimed_at=? WHERE id=? AND status='pending'").bind(now10(), row.id).run();
        if (claimed.meta && claimed.meta.changes === 1) {
          let body = null;
          try { body = JSON.parse(row.body); } catch { body = null; }
          return json({ request: { id: row.id, model: row.model, body, created_at: row.created_at } });
        }
      }
      if (Date.now() >= deadline) return json({ request: null });
      const tick = now10();
      if (tick - lastHeartbeatAt >= RELAY_HEARTBEAT_SECONDS) {
        await heartbeatDevice(env, user.id, deviceId, tick);
        lastHeartbeatAt = tick;
      }
      await new Promise((resolve) => setTimeout(resolve, first ? 400 : 900));
      first = false;
    }
  }
  const relayResult = /^\/relay\/(rl_[A-Za-z0-9]{8,64})$/.exec(sub);
  if (relayResult && request.method === 'POST') {
    const id = relayResult[1];
    const body = await maxBody(request, DVC_RELAY_RESPONSE_MAX + 40000);
    const row = await env.DB.prepare('SELECT id,device_id,status FROM cloud_relay_requests WHERE id=? AND user_id=?').bind(id, user.id).first();
    if (!row) return err('Unknown relay request', 404);
    if (row.device_id !== dvcId(body.device_id)) return err('Device mismatch', 403);
    const stamp = now10();
    if (body.ok === false) {
      await env.DB.prepare("UPDATE cloud_relay_requests SET status='error', error=?, finished_at=? WHERE id=? AND status IN ('pending','running')").bind(dvcText(body.error, 500) || 'inference failed', stamp, id).run();
      return json({ ok: true });
    }
    if (!body.response || typeof body.response !== 'object') return err('response required', 400);
    const text = JSON.stringify(body.response);
    if (text.length > DVC_RELAY_RESPONSE_MAX) {
      await env.DB.prepare("UPDATE cloud_relay_requests SET status='error', error='response too large', finished_at=? WHERE id=? AND status IN ('pending','running')").bind(stamp, id).run();
      return err('Response too large', 413);
    }
    const saved = await env.DB.prepare("UPDATE cloud_relay_requests SET status='done', response=?, finished_at=? WHERE id=? AND status IN ('pending','running')").bind(text, stamp, id).run();
    if (!saved.meta || saved.meta.changes !== 1) return json({ ok: false, status: row.status }, 409);
    return json({ ok: true });
  }
  if (relayResult && request.method === 'GET') {
    const row = await env.DB.prepare('SELECT id,status,response,error,model,created_at,finished_at FROM cloud_relay_requests WHERE id=? AND user_id=?').bind(relayResult[1], user.id).first();
    if (!row) return err('Unknown relay request', 404);
    let response = null;
    try { response = row.response ? JSON.parse(row.response) : null; } catch { response = null; }
    return json({ id: row.id, status: row.status, model: row.model, response, error: row.error || null, created_at: row.created_at, finished_at: row.finished_at });
  }
  const devicePath = /^\/([A-Za-z0-9_-]{8,64})$/.exec(sub);
  if (devicePath && request.method === 'DELETE') {
    await env.DB.prepare("UPDATE cloud_devices SET status='removed', models='[]' WHERE user_id=? AND device_id=?").bind(user.id, devicePath[1]).run();
    await env.DB.prepare("DELETE FROM cloud_relay_requests WHERE user_id=? AND device_id=? AND status='pending'").bind(user.id, devicePath[1]).run();
    return json({ ok: true });
  }
  return err('Not found', 404);
}

function dvcSseContent(message) {
  const content = message && message.content;
  if (typeof content === 'string') return content;
  if (Array.isArray(content)) return content.map((part) => typeof part === 'string' ? part : dvcText(part && part.text, 1e6)).join('');
  return '';
}

export function dvcSseFromCompletion(data, deviceId, localModel) {
  const choice = data && Array.isArray(data.choices) && data.choices.length ? data.choices[0] || {} : {};
  const message = choice.message && typeof choice.message === 'object' ? choice.message : {};
  const id = typeof data.id === 'string' && data.id ? data.id : 'chatcmpl-' + crypto.randomUUID().replace(/-/g, '');
  const created = Number.isFinite(data.created) ? data.created : Math.floor(Date.now() / 1e3);
  const modelName = typeof data.model === 'string' && data.model ? data.model : localModel;
  const head = { id, object: 'chat.completion.chunk', created, model: modelName };
  const chunk = (delta, finishReason) => 'data: ' + JSON.stringify(Object.assign({}, head, { choices: [{ index: 0, delta, finish_reason: finishReason || null }] })) + '\n\n';
  let out = chunk({ role: 'assistant' }, null);
  const reasoning = dvcText(message.reasoning_content, 1e6) || dvcText(message.reasoning, 1e6);
  if (reasoning) out += chunk({ reasoning_content: reasoning }, null);
  const content = dvcSseContent(message);
  if (content) out += chunk({ content }, null);
  const calls = Array.isArray(message.tool_calls) ? message.tool_calls : [];
  calls.forEach((call, index) => {
    const fn = call && call.function && typeof call.function === 'object' ? call.function : {};
    const args = typeof fn.arguments === 'string' ? fn.arguments : JSON.stringify(fn.arguments == null ? {} : fn.arguments);
    out += chunk({ tool_calls: [{ index, id: dvcText(call && call.id, 120) || 'call_' + index, type: 'function', function: { name: dvcText(fn.name, 200), arguments: args } }] }, null);
  });
  const finishReason = dvcText(choice.finish_reason, 40) || (calls.length ? 'tool_calls' : 'stop');
  const finalChunk = Object.assign({}, head, { choices: [{ index: 0, delta: {}, finish_reason: finishReason }] });
  if (data.usage && typeof data.usage === 'object') finalChunk.usage = data.usage;
  out += 'data: ' + JSON.stringify(finalChunk) + '\n\n';
  out += 'data: [DONE]\n\n';
  return new Response(out, {
    status: 200,
    headers: {
      'content-type': 'text/event-stream; charset=utf-8',
      'cache-control': 'no-store',
      'x-dominion-relay': 'device',
      'x-dominion-device': deviceId,
      'x-dominion-model': localModel,
      'x-dominion-relay-stream': 'sse',
    },
  });
}

export async function dvcRelayCompletion(request, env, parsed) {
  const wantsStream = parsed.stream === true;
  const model = typeof parsed.model === 'string' ? parsed.model : '';
  const rest = model.slice(DVC_PREFIX.length);
  const cut = rest.indexOf('/');
  const user = await dvcAccount(request, env);
  if (!user) return err('Unauthorized', 401);
  if (cut < 8) return err('Invalid device model', 400);
  const deviceId = rest.slice(0, cut);
  const localModel = rest.slice(cut + 1);
  if (!dvcId(deviceId) || !localModel || localModel.length > 200) return err('Invalid device model', 400);
  const device = await env.DB.prepare('SELECT device_id,name,models,last_seen,status FROM cloud_devices WHERE user_id=? AND device_id=?').bind(user.id, deviceId).first();
  if (!device || device.status === 'removed') return err('This PC is not registered', 404);
  if (device.status !== 'online' || Number(device.last_seen) < now10() - DVC_ONLINE_SECONDS) return err('This PC is offline', 503);
  let models = [];
  try { models = JSON.parse(device.models || '[]'); } catch { models = []; }
  if (!models.some((entry) => entry.id === localModel)) return err('Model is not shared by this PC', 404);
  const forward = Object.assign({}, parsed, { model: localModel, stream: false });
  delete forward.user;
  const payload = JSON.stringify(forward);
  if (payload.length > DVC_RELAY_BODY_MAX) return err('Request too large for PC relay', 413);
  const id = 'rl_' + crypto.randomUUID().replace(/-/g, '');
  const stamp = now10();
  await env.DB.prepare("INSERT INTO cloud_relay_requests(id,user_id,device_id,model,body,status,created_at) VALUES(?,?,?,?,?,'pending',?)").bind(id, user.id, deviceId, localModel, payload, stamp).run();
  const deadline = Date.now() + DVC_RELAY_WAIT_MS;
  while (true) {
    const row = await env.DB.prepare('SELECT status,response,error FROM cloud_relay_requests WHERE id=? AND user_id=?').bind(id, user.id).first();
    if (row && row.status === 'done') {
      let data = null;
      try { data = JSON.parse(row.response); } catch { data = null; }
      if (!data) return err('PC returned an unreadable response', 502);
      if (data.error && !data.choices) return json({ error: typeof data.error === 'string' ? data.error : 'PC inference failed', request_id: id }, 502);
      if (wantsStream) return dvcSseFromCompletion(data, deviceId, localModel);
      return new Response(JSON.stringify(data), {
        status: 200,
        headers: {
          'content-type': 'application/json; charset=utf-8',
          'cache-control': 'no-store',
          'x-dominion-relay': 'device',
          'x-dominion-device': deviceId,
          'x-dominion-model': localModel,
        },
      });
    }
    if (row && row.status === 'error') return json({ error: dvcText(row.error, 300) || 'PC inference failed', request_id: id }, 502);
    if (row && (row.status === 'expired' || row.status === 'failed')) return json({ error: 'PC relay expired', request_id: id }, 504);
    if (Date.now() >= deadline) break;
    await new Promise((resolve) => setTimeout(resolve, 1500));
  }
  await env.DB.prepare("UPDATE cloud_relay_requests SET status='expired', finished_at=? WHERE id=? AND status IN ('pending','running')").bind(now10(), id).run();
  return json({ error: 'This PC did not answer in time', request_id: id, retryable: true }, 504);
}
