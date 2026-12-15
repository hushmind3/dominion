// cloud/migrations/ is the single source of truth for the Dominion Cloud D1
// schema. This gate fails if a second schema copy reappears, if a migration
// is not safe to re-apply, or if the migrations no longer build the full
// schema from an empty database.
import fs from 'node:fs'
import path from 'node:path'
import { DatabaseSync } from 'node:sqlite'
import { fileURLToPath } from 'node:url'

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..')
const cloudDir = path.join(root, 'cloud')
const migrationsDir = path.join(cloudDir, 'migrations')

const failures = []

if (fs.existsSync(path.join(cloudDir, 'schema.sql'))) {
  failures.push('cloud/schema.sql exists again; schema changes belong in cloud/migrations/ only')
}

const files = fs
  .readdirSync(migrationsDir)
  .filter((name) => name.endsWith('.sql'))
  .sort()

if (files.length === 0) failures.push('cloud/migrations/ contains no .sql files')

for (const file of files) {
  const sql = fs.readFileSync(path.join(migrationsDir, file), 'utf8')
  for (const match of sql.matchAll(/CREATE\s+(?:UNIQUE\s+)?(?:TABLE|INDEX)\s+(?!IF\s+NOT\s+EXISTS)/gi)) {
    failures.push(`${file}: "${match[0].trim()} ..." is not IF NOT EXISTS, so re-applying is unsafe`)
  }
}

const requiredTables = [
  'accounts',
  'sessions',
  'usage',
  'free_quota',
  'app_sessions',
  'cloud_user_state',
  'cloud_devices',
  'cloud_relay_requests',
]

try {
  const db = new DatabaseSync(':memory:')
  // Apply twice: the second pass proves every migration is idempotent, which
  // is what makes converging the existing production database safe.
  for (let pass = 0; pass < 2; pass += 1) {
    for (const file of files) {
      db.exec(fs.readFileSync(path.join(migrationsDir, file), 'utf8'))
    }
  }
  const tables = new Set(
    db.prepare("SELECT name FROM sqlite_master WHERE type = 'table'").all().map((row) => row.name),
  )
  for (const table of requiredTables) {
    if (!tables.has(table)) failures.push(`migrations do not create required table: ${table}`)
  }
  db.close()
} catch (error) {
  failures.push(`applying migrations failed: ${error.message}`)
}

if (failures.length > 0) {
  console.error('Cloud schema check failed:')
  for (const failure of failures) console.error(`  - ${failure}`)
  process.exit(1)
}

console.log(`Cloud schema check OK (${files.length} migrations, idempotent)`)
