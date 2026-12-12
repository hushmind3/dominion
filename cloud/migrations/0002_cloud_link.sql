-- Account-scoped state that follows the same Google account across devices.
-- A single snapshot per account; `version` is the optimistic concurrency token.
CREATE TABLE IF NOT EXISTS cloud_user_state (
  user_id TEXT PRIMARY KEY,
  version INTEGER NOT NULL DEFAULT 0,
  payload TEXT NOT NULL DEFAULT '{}',
  size INTEGER NOT NULL DEFAULT 0,
  device_id TEXT NOT NULL DEFAULT '',
  updated_at INTEGER NOT NULL
);

-- A device registers only the models it runs locally (loopback / `local`).
CREATE TABLE IF NOT EXISTS cloud_devices (
  user_id TEXT NOT NULL,
  device_id TEXT NOT NULL,
  name TEXT NOT NULL DEFAULT '',
  platform TEXT NOT NULL DEFAULT '',
  models TEXT NOT NULL DEFAULT '[]',
  status TEXT NOT NULL DEFAULT 'online',
  last_seen INTEGER NOT NULL,
  created_at INTEGER NOT NULL,
  PRIMARY KEY (user_id, device_id)
);
CREATE INDEX IF NOT EXISTS cloud_devices_seen ON cloud_devices(user_id, last_seen);

-- Relay queue: the caller enqueues, the owner's PC claims, the answer is read
-- back by the same caller. Rows are always filtered by user_id.
CREATE TABLE IF NOT EXISTS cloud_relay_requests (
  id TEXT PRIMARY KEY,
  user_id TEXT NOT NULL,
  device_id TEXT NOT NULL,
  model TEXT NOT NULL,
  body TEXT NOT NULL,
  status TEXT NOT NULL DEFAULT 'pending',
  response TEXT,
  error TEXT,
  created_at INTEGER NOT NULL,
  claimed_at INTEGER,
  finished_at INTEGER
);
CREATE INDEX IF NOT EXISTS cloud_relay_owner ON cloud_relay_requests(user_id, device_id, status, created_at);
CREATE INDEX IF NOT EXISTS cloud_relay_age ON cloud_relay_requests(created_at);
