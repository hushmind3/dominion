-- Baseline schema for Dominion Cloud D1.
-- cloud/migrations/ is the single source of truth for the database schema:
-- apply these files in filename order (wrangler d1 migrations apply).
-- This baseline was derived from the deployed database snapshot formerly kept
-- as cloud/schema.sql (synced 2026-12-12) so a fresh database converges to the
-- production shape. Every statement is IF NOT EXISTS, so applying it to the
-- existing production database is a no-op. The Cloudflare-managed _cf_KV
-- internal table is intentionally omitted.
-- New schema changes go in a new numbered migration, never by editing this
-- file or an already-applied migration.
CREATE TABLE IF NOT EXISTS accounts (
  id TEXT PRIMARY KEY,
  email TEXT NOT NULL DEFAULT '',
  credits INTEGER NOT NULL DEFAULT 0 CHECK (credits >= 0),
  created_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS app_sessions (
  id TEXT PRIMARY KEY,
  token_hash TEXT NOT NULL UNIQUE,
  app_name TEXT NOT NULL,
  ip_hash TEXT NOT NULL,
  account_id TEXT REFERENCES accounts(id),
  status TEXT NOT NULL CHECK(status IN ('pending','approved','revoked')),
  created_at INTEGER NOT NULL,
  expires_at INTEGER NOT NULL,
  approved_at INTEGER
, capability TEXT NOT NULL DEFAULT 'inference' CHECK(capability IN ('inference','assistant_remote','assistant_pc')));

CREATE TABLE IF NOT EXISTS assistant_devices (
 id TEXT PRIMARY KEY,account_id TEXT NOT NULL REFERENCES accounts(id),name TEXT NOT NULL,
 app_session_id TEXT REFERENCES app_sessions(id),
 token_hash TEXT UNIQUE NOT NULL,last_seen INTEGER NOT NULL,revoked INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE IF NOT EXISTS assistant_messages (
 id TEXT NOT NULL,account_id TEXT NOT NULL REFERENCES accounts(id),device_id TEXT NOT NULL REFERENCES assistant_devices(id),
 text TEXT NOT NULL,created_at INTEGER NOT NULL,PRIMARY KEY(device_id,id)
);

CREATE TABLE IF NOT EXISTS assistant_push (
 token TEXT PRIMARY KEY,account_id TEXT NOT NULL REFERENCES accounts(id),app_session_id TEXT NOT NULL REFERENCES app_sessions(id),created_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS assistant_ws_requests (
 id TEXT PRIMARY KEY,account_id TEXT NOT NULL REFERENCES accounts(id),device_id TEXT NOT NULL REFERENCES assistant_devices(id),
 client_id TEXT NOT NULL,device_connection TEXT NOT NULL,fingerprint TEXT NOT NULL,state TEXT NOT NULL,
 created_at INTEGER NOT NULL,expires_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS browser_sessions (
  account_id TEXT NOT NULL REFERENCES accounts(id),
  host TEXT NOT NULL,
  cookie_enc TEXT NOT NULL,
  updated_at INTEGER NOT NULL,
  PRIMARY KEY(account_id,host)
);

CREATE TABLE IF NOT EXISTS checkout_credit_offers(
  order_id TEXT PRIMARY KEY REFERENCES checkout_orders(id),
  credit_micro_krw INTEGER NOT NULL CHECK(credit_micro_krw>=0)
);

CREATE TABLE IF NOT EXISTS checkout_orders (id TEXT PRIMARY KEY,account_id TEXT NOT NULL REFERENCES accounts(id),plan TEXT NOT NULL,amount_krw INTEGER NOT NULL CHECK(amount_krw>0),status TEXT NOT NULL DEFAULT 'pending' CHECK(status IN ('pending','processing','paid','failed')),payment_key TEXT UNIQUE,created_at INTEGER NOT NULL,paid_at INTEGER);

CREATE TABLE IF NOT EXISTS cloud_agent_jobs(
 id TEXT PRIMARY KEY,account_id TEXT NOT NULL,client_id TEXT NOT NULL,
 prompt_enc TEXT NOT NULL,checkpoint_enc TEXT,result_enc TEXT,
 status TEXT NOT NULL CHECK(status IN ('queued','running','done','failed','cancelled')),
 steps INTEGER NOT NULL DEFAULT 0,failures INTEGER NOT NULL DEFAULT 0,error_code TEXT,
 lease_until INTEGER NOT NULL DEFAULT 0,next_run INTEGER NOT NULL,
 created_at INTEGER NOT NULL,updated_at INTEGER NOT NULL,
 UNIQUE(account_id,client_id)
);

CREATE TABLE IF NOT EXISTS cloud_work_assets (
  id TEXT PRIMARY KEY,
  work_id TEXT NOT NULL REFERENCES cloud_work_sessions(id),
  account_id TEXT NOT NULL REFERENCES accounts(id),
  kind TEXT NOT NULL,
  mime TEXT NOT NULL,
  name TEXT NOT NULL,
  kv_key TEXT NOT NULL,
  size INTEGER NOT NULL,
  created_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS cloud_work_events (
  id TEXT PRIMARY KEY,
  work_id TEXT NOT NULL REFERENCES cloud_work_sessions(id),
  role TEXT NOT NULL CHECK(role IN ('system','assistant','user')),
  text TEXT NOT NULL,
  created_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS cloud_work_sessions (
  id TEXT PRIMARY KEY,
  account_id TEXT NOT NULL REFERENCES accounts(id),
  client_id TEXT NOT NULL,
  kind TEXT NOT NULL CHECK(kind IN ('research','browser','phone','admin','document','image')),
  title TEXT NOT NULL,
  request TEXT NOT NULL,
  metadata TEXT NOT NULL DEFAULT '{}',
  status TEXT NOT NULL CHECK(status IN ('queued','running','waiting','done','failed','cancelled')),
  waiting_for TEXT,
  result TEXT,
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL,
  scheduled_at INTEGER NOT NULL DEFAULT 0,
  repeat_rule TEXT NOT NULL DEFAULT 'none',
  condition TEXT,
  deadline INTEGER,
  attempts INTEGER NOT NULL DEFAULT 0,
  next_run INTEGER NOT NULL DEFAULT 0,
  last_error TEXT,
  lease_until INTEGER NOT NULL DEFAULT 0,
  UNIQUE(account_id,client_id)
);

CREATE TABLE IF NOT EXISTS dictation_sessions (
 id TEXT PRIMARY KEY,account_id TEXT NOT NULL REFERENCES accounts(id),
 app_session_id TEXT NOT NULL REFERENCES app_sessions(id),token_hash TEXT NOT NULL,
 provider TEXT NOT NULL,transport TEXT NOT NULL,language TEXT NOT NULL,
 sample_rate INTEGER NOT NULL,max_seconds INTEGER NOT NULL,
 created_at INTEGER NOT NULL,expires_at INTEGER NOT NULL,
 state TEXT NOT NULL DEFAULT 'issued',lease_id TEXT,lease_until INTEGER NOT NULL DEFAULT 0,
 attempts INTEGER NOT NULL DEFAULT 0,uploaded_samples INTEGER NOT NULL DEFAULT 0,
 max_received_samples INTEGER NOT NULL DEFAULT 0,outcome TEXT,stream_seconds REAL
);

CREATE TABLE IF NOT EXISTS email_login_attempts (
  id TEXT PRIMARY KEY,
  email TEXT NOT NULL,
  email_hash TEXT NOT NULL,
  ip_hash TEXT NOT NULL,
  poll_hash TEXT NOT NULL,
  verify_hash TEXT NOT NULL,
  status TEXT NOT NULL CHECK (status IN ('pending','verified','consumed')),
  created_at INTEGER NOT NULL,
  expires_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS free_budget_daily(
  day TEXT PRIMARY KEY,
  used INTEGER NOT NULL DEFAULT 0 CHECK(used>=0)
);

CREATE TABLE IF NOT EXISTS free_quota (account_day TEXT PRIMARY KEY, used INTEGER NOT NULL DEFAULT 0);

CREATE TABLE IF NOT EXISTS identity_attempts(
  id TEXT PRIMARY KEY,
  account_id TEXT NOT NULL REFERENCES accounts(id),
  status TEXT NOT NULL CHECK(status IN ('pending','verified')),
  created_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS identity_verifications(
  account_id TEXT PRIMARY KEY REFERENCES accounts(id),
  provider TEXT NOT NULL,
  verified_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS messenger_friends (
  owner_id TEXT NOT NULL REFERENCES accounts(id),
  peer_id TEXT NOT NULL REFERENCES accounts(id),
  status TEXT NOT NULL CHECK(status IN ('pending','accepted','blocked')),
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL,
  PRIMARY KEY(owner_id,peer_id),
  CHECK(owner_id<>peer_id)
);

CREATE TABLE IF NOT EXISTS messenger_members (
  thread_id TEXT NOT NULL REFERENCES messenger_threads(id),
  account_id TEXT NOT NULL REFERENCES accounts(id),
  joined_at INTEGER NOT NULL,
  last_read_at INTEGER NOT NULL DEFAULT 0,
  PRIMARY KEY(thread_id,account_id)
);

CREATE TABLE IF NOT EXISTS messenger_messages (
  id TEXT PRIMARY KEY,
  thread_id TEXT NOT NULL REFERENCES messenger_threads(id),
  sender_id TEXT NOT NULL REFERENCES accounts(id),
  client_id TEXT NOT NULL,
  text TEXT NOT NULL,
  created_at INTEGER NOT NULL,
  UNIQUE(sender_id,client_id)
);

CREATE TABLE IF NOT EXISTS messenger_profiles (
  account_id TEXT PRIMARY KEY REFERENCES accounts(id),
  handle TEXT NOT NULL UNIQUE,
  display_name TEXT NOT NULL,
  updated_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS messenger_threads (
  id TEXT PRIMARY KEY,
  kind TEXT NOT NULL CHECK(kind IN ('direct','group')),
  title TEXT NOT NULL,
  created_by TEXT NOT NULL REFERENCES accounts(id),
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS oauth_states (state_hash TEXT PRIMARY KEY, provider TEXT NOT NULL CHECK(provider IN ('naver','kakao')), expires_at INTEGER NOT NULL);

CREATE TABLE IF NOT EXISTS paid_budget_daily(
  day TEXT PRIMARY KEY,
  reserved_micro_krw INTEGER NOT NULL DEFAULT 0 CHECK(reserved_micro_krw>=0)
);

CREATE TABLE IF NOT EXISTS payments (order_id TEXT PRIMARY KEY, account_id TEXT NOT NULL REFERENCES accounts(id), amount_krw INTEGER NOT NULL CHECK(amount_krw>0), status TEXT NOT NULL CHECK(status IN ('pending','paid','failed','canceled')), provider TEXT NOT NULL DEFAULT 'toss', payment_key TEXT UNIQUE, created_at INTEGER NOT NULL, confirmed_at INTEGER);

CREATE TABLE IF NOT EXISTS service_connection_requests (
 id TEXT PRIMARY KEY,account_id TEXT NOT NULL REFERENCES accounts(id),
 app_session_id TEXT NOT NULL REFERENCES app_sessions(id),service TEXT NOT NULL,
 state TEXT NOT NULL,expires_at INTEGER NOT NULL,created_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS service_connections (
 account_id TEXT NOT NULL REFERENCES accounts(id),service TEXT NOT NULL,
 subject TEXT NOT NULL,display_name TEXT NOT NULL,scopes TEXT NOT NULL,
 credential_enc TEXT NOT NULL,has_refresh INTEGER NOT NULL,expires_at INTEGER NOT NULL,
 state TEXT NOT NULL,updated_at INTEGER NOT NULL,PRIMARY KEY(account_id,service)
);

CREATE TABLE IF NOT EXISTS sessions (
  token_hash TEXT PRIMARY KEY,
  account_id TEXT NOT NULL REFERENCES accounts(id),
  expires_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS subscriptions (account_id TEXT PRIMARY KEY REFERENCES accounts(id),plan TEXT NOT NULL DEFAULT 'free' CHECK(plan IN ('free','pro')),status TEXT NOT NULL DEFAULT 'inactive' CHECK(status IN ('inactive','active','past_due','canceled')),current_period_end INTEGER,updated_at INTEGER NOT NULL);

CREATE TABLE IF NOT EXISTS usage (
  id TEXT PRIMARY KEY,
  account_id TEXT NOT NULL,
  model TEXT NOT NULL,
  reserved INTEGER NOT NULL,
  charged INTEGER NOT NULL DEFAULT 0,
  status TEXT NOT NULL,
  created_at INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS app_sessions_owner ON app_sessions(account_id,created_at);

CREATE INDEX IF NOT EXISTS app_sessions_rate ON app_sessions(ip_hash,created_at);

CREATE INDEX IF NOT EXISTS assistant_devices_account ON assistant_devices(account_id,revoked);

CREATE INDEX IF NOT EXISTS assistant_messages_account ON assistant_messages(account_id,created_at);

CREATE INDEX IF NOT EXISTS assistant_push_account ON assistant_push(account_id);

CREATE INDEX IF NOT EXISTS assistant_ws_account ON assistant_ws_requests(account_id,created_at);

CREATE INDEX IF NOT EXISTS assistant_ws_connection ON assistant_ws_requests(device_connection,state);

CREATE INDEX IF NOT EXISTS assistant_ws_device ON assistant_ws_requests(device_id,state,expires_at);

CREATE INDEX IF NOT EXISTS assistant_ws_exp ON assistant_ws_requests(expires_at);

CREATE INDEX IF NOT EXISTS browser_sessions_account ON browser_sessions(account_id,updated_at);

CREATE INDEX IF NOT EXISTS checkout_orders_account ON checkout_orders(account_id,created_at);

CREATE INDEX IF NOT EXISTS cloud_agent_owner ON cloud_agent_jobs(account_id,created_at);

CREATE INDEX IF NOT EXISTS cloud_agent_queue ON cloud_agent_jobs(status,next_run,lease_until);

CREATE INDEX IF NOT EXISTS cloud_work_account ON cloud_work_sessions(account_id,updated_at);

CREATE INDEX IF NOT EXISTS cloud_work_assets_work ON cloud_work_assets(work_id,created_at);

CREATE INDEX IF NOT EXISTS cloud_work_events_work ON cloud_work_events(work_id,created_at);

CREATE INDEX IF NOT EXISTS cloud_work_lease ON cloud_work_sessions(status,lease_until);

CREATE INDEX IF NOT EXISTS cloud_work_queue ON cloud_work_sessions(status,next_run);

CREATE INDEX IF NOT EXISTS dictation_sessions_owner ON dictation_sessions(account_id,expires_at);

CREATE INDEX IF NOT EXISTS email_login_attempts_rate_email ON email_login_attempts(email_hash,created_at);

CREATE INDEX IF NOT EXISTS email_login_attempts_rate_ip ON email_login_attempts(ip_hash,created_at);

CREATE INDEX IF NOT EXISTS identity_attempts_account ON identity_attempts(account_id,created_at);

CREATE INDEX IF NOT EXISTS messenger_friends_peer ON messenger_friends(peer_id,status);

CREATE INDEX IF NOT EXISTS messenger_members_account ON messenger_members(account_id);

CREATE INDEX IF NOT EXISTS messenger_messages_account ON messenger_messages(sender_id,created_at);

CREATE INDEX IF NOT EXISTS messenger_messages_thread ON messenger_messages(thread_id,created_at,id);

CREATE INDEX IF NOT EXISTS payments_account ON payments(account_id,created_at);

CREATE INDEX IF NOT EXISTS service_requests_owner ON service_connection_requests(account_id,expires_at);

CREATE INDEX IF NOT EXISTS usage_account ON usage(account_id, created_at);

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
