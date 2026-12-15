import test from 'node:test';
import assert from 'node:assert/strict';
import {
  dvcDeviceRoute,
  dvcSyncRoute,
  relayWaitSeconds,
  RELAY_WAIT_CAP_SECONDS,
  RELAY_HEARTBEAT_SECONDS,
} from './device_relay.js';

const AUTH = { authorization: 'Bearer ' + 'a'.repeat(32) };

function fakeDb(first) {
  const queries = [];
  return {
    queries,
    prepare(sql) {
      const q = {
        sql,
        args: [],
        bind(...args) { q.args = args; return q; },
        async first() {
          queries.push({ mode: 'first', sql, args: q.args });
          return typeof first === 'function' ? first(sql, q.args) : null;
        },
        async run() {
          queries.push({ mode: 'run', sql, args: q.args });
          return { meta: { changes: 1 } };
        },
      };
      return q;
    },
  };
}

test('wait is capped at 5 seconds', async () => {
  assert.ok(RELAY_WAIT_CAP_SECONDS <= 5);
  assert.equal(relayWaitSeconds(25), 5);
  assert.equal(relayWaitSeconds(999), 5);
  assert.equal(relayWaitSeconds(3), 3);
  assert.equal(relayWaitSeconds(-1), 0);
});

test('unchanged sync checks metadata first and skips the snapshot payload', async () => {
  const db = fakeDb((sql) => {
    if (sql.includes('SELECT version,updated_at,device_id FROM cloud_user_state')) {
      return { version: 5, updated_at: 123, device_id: 'dev-test-0001' };
    }
    if (sql.includes('SELECT payload FROM cloud_user_state')) {
      return { payload: JSON.stringify({ format: 1, messages: [] }) };
    }
    return null;
  });
  const env = { DB: db, account: async () => ({ id: 'user:1' }) };
  const response = await dvcSyncRoute(new Request('https://cloud.test/v1/sync?since=5', { headers: AUTH }), env);
  const body = await response.json();
  assert.equal(body.unchanged, true);
  assert.equal(body.version, 5);
  assert.ok(db.queries[0].sql.includes('SELECT version,updated_at,device_id'));
  assert.ok(!db.queries.some((q) => q.sql.includes('SELECT payload')));
});

test('changed sync reads the payload only after the version check', async () => {
  const db = fakeDb((sql) => {
    if (sql.includes('SELECT version,updated_at,device_id FROM cloud_user_state')) {
      return { version: 6, updated_at: 124, device_id: 'dev-test-0001' };
    }
    if (sql.includes('SELECT payload FROM cloud_user_state')) {
      return { payload: JSON.stringify({ format: 1, messages: [{ id: 'm1' }] }) };
    }
    return null;
  });
  const env = { DB: db, account: async () => ({ id: 'user:1' }) };
  const response = await dvcSyncRoute(new Request('https://cloud.test/v1/sync?since=5', { headers: AUTH }), env);
  const body = await response.json();
  assert.equal(body.version, 6);
  assert.equal(body.payload.messages[0].id, 'm1');
  assert.ok(db.queries.some((q) => q.sql.includes('SELECT payload FROM cloud_user_state')));
});

test('relay heartbeat is throttled to at most once per 60 seconds', async () => {
  const realNow = Date.now;
  const realSetTimeout = globalThis.setTimeout;
  const baseMs = 1_800_000_000_000;
  let clock = baseMs;
  Date.now = () => (clock += 500);
  globalThis.setTimeout = (fn) => { fn(); return 0; };
  try {
    const nowSec = Math.floor(baseMs / 1000);
    const db = fakeDb((sql) => {
      if (sql.includes('SELECT device_id,status,last_seen FROM cloud_devices')) {
        return { device_id: 'dev-test-0001', status: 'online', last_seen: nowSec - 100 };
      }
      if (sql.includes("status='pending'")) return null;
      return null;
    });
    const env = { DB: db, account: async () => ({ id: 'user:1' }) };
    const url = new URL('https://cloud.test/v1/devices/relay?device_id=dev-test-0001&wait=2');
    const response = await dvcDeviceRoute(new Request(url, { headers: AUTH }), env, '/v1/devices/relay', url);
    assert.equal((await response.json()).request, null);
    const writes = db.queries.filter((q) => q.mode === 'run' && q.sql.includes("UPDATE cloud_devices SET status='online', last_seen=?"));
    assert.equal(writes.length, 1, 'one heartbeat write outside the poll loop');
    assert.ok(RELAY_HEARTBEAT_SECONDS >= 60);
  } finally {
    Date.now = realNow;
    globalThis.setTimeout = realSetTimeout;
  }
});

test('fresh device does not write a heartbeat on every relay poll', async () => {
  const nowSec = Math.floor(Date.now() / 1000);
  const db = fakeDb((sql) => {
    if (sql.includes('SELECT device_id,status,last_seen FROM cloud_devices')) {
      return { device_id: 'dev-test-0001', status: 'online', last_seen: nowSec };
    }
    return null;
  });
  const env = { DB: db, account: async () => ({ id: 'user:1' }) };
  const url = new URL('https://cloud.test/v1/devices/relay?device_id=dev-test-0001&wait=0');
  const response = await dvcDeviceRoute(new Request(url, { headers: AUTH }), env, '/v1/devices/relay', url);
  assert.equal((await response.json()).request, null);
  assert.ok(!db.queries.some((q) => q.mode === 'run' && q.sql.includes('UPDATE cloud_devices')));
});
