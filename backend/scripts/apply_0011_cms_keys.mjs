import { readFileSync, writeFileSync } from 'fs'
import { resolve, dirname } from 'path'
import { fileURLToPath } from 'url'
import crypto from 'crypto'
import pg from 'pg'

const root = resolve(dirname(fileURLToPath(import.meta.url)), '../..')
const stripBom = (s) => s.replace(/^\uFEFF/, '')
const ufer = JSON.parse(stripBom(readFileSync(resolve(root, '.migration-tmp/ufer_vars.json'), 'utf8')))

const migPath = resolve(root, 'backend/migrations/0011_cms_demo_assinar_keys.sql')
let raw = readFileSync(migPath)
// normalize CRLF -> LF like other checksum tooling
const lf = Buffer.from(raw.toString('utf8').replace(/^\uFEFF/, '').replace(/\r\n/g, '\n'))
writeFileSync(migPath, lf) // keep file LF for consistent checksums
const checksum = crypto.createHash('sha384').update(lf).digest()

const client = new pg.Client({ connectionString: ufer.DATABASE_URL, ssl: { rejectUnauthorized: false } })
await client.connect()
await client.query('SET search_path TO servitrine, public')

const sample = await client.query('SELECT * FROM _sqlx_migrations WHERE version = 10')
console.log('sample_cols:', Object.keys(sample.rows[0] || {}))
console.log('sample_checksum_type:', sample.rows[0] ? typeof sample.rows[0].checksum : 'n/a', Buffer.isBuffer(sample.rows[0]?.checksum))

const t0 = Date.now()
await client.query(lf.toString('utf8'))
const elapsed = (Date.now() - t0) * 1000000 // ns approx like sqlx

const exists = await client.query('SELECT 1 FROM _sqlx_migrations WHERE version = 11')
if (exists.rowCount === 0) {
  await client.query(
    `INSERT INTO _sqlx_migrations (version, description, installed_on, success, checksum, execution_time)
     VALUES ($1, $2, now(), true, $3, $4)`,
    [11, 'cms demo assinar keys', checksum, Math.max(1, Math.floor(elapsed))],
  )
  console.log('recorded _sqlx_migrations version 11')
} else {
  console.log('version 11 already recorded')
}

const keys = await client.query("SELECT key FROM platform_content WHERE key LIKE 'demo.%' OR key LIKE 'assinar.%' ORDER BY 1")
console.log('content_keys_after:', keys.rows.map((r) => r.key).join(', '))
const mig = await client.query('SELECT version, description, success FROM _sqlx_migrations WHERE version >= 10 ORDER BY version')
console.log('migrations_tail:', mig.rows.map((r) => `${r.version}:${r.description}:${r.success}`).join(' | '))
await client.end()
console.log('OK 0011 applied')
