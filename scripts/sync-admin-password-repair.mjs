/**
 * One-shot prod repair / inspect for loja admin password sync.
 * Reads DATABASE_URL + SYNC_PASSWORD from env. Never prints secrets.
 *
 * Usage:
 *   node scripts/sync-admin-password-repair.mjs --check
 *   node scripts/sync-admin-password-repair.mjs --repair
 *   node scripts/sync-admin-password-repair.mjs --login-test
 */
import { spawnSync } from 'node:child_process'
import { createHash, randomBytes } from 'node:crypto'

const EMAIL = 'pablo9hierro@gmail.com'
const SLUG = 'xibata'
const ECOM_API = process.env.ECOM_API || 'https://ecommerce-api-production-d447.up.railway.app'

function requireEnv(name) {
  const v = process.env[name]
  if (!v) {
    console.error(`missing env ${name}`)
    process.exit(2)
  }
  return v
}

function psql(sql) {
  const u = new URL(requireEnv('DATABASE_URL'))
  const args = [
    'run',
    '--rm',
    '-e',
    `PGPASSWORD=${decodeURIComponent(u.password)}`,
    'postgres:16-alpine',
    'psql',
    '-h',
    u.hostname,
    '-p',
    u.port || '5432',
    '-U',
    decodeURIComponent(u.username),
    '-d',
    u.pathname.replace(/^\//, ''),
    '-v',
    'ON_ERROR_STOP=1',
    '-t',
    '-A',
    '-c',
    sql,
  ]
  const r = spawnSync('docker', args, { encoding: 'utf8' })
  if (r.status !== 0) {
    console.error('psql failed')
    if (r.stderr) console.error(r.stderr.slice(0, 400))
    process.exit(r.status ?? 1)
  }
  return (r.stdout || '').trim()
}

/** Argon2id via `argon2` npm if present, else docker+python passlib, else fail. */
async function hashPassword(password) {
  try {
    const argon2 = await import('argon2')
    return await argon2.hash(password, { type: argon2.argon2id })
  } catch {
    // fall through
  }
  // Python argon2-cffi in ephemeral container
  const py = `
import os, sys
try:
  from argon2 import PasswordHasher
except ImportError:
  import subprocess
  subprocess.check_call([sys.executable, '-m', 'pip', 'install', '-q', 'argon2-cffi'])
  from argon2 import PasswordHasher
print(PasswordHasher().hash(os.environ['SYNC_PASSWORD']), end='')
`
  const r = spawnSync(
    'docker',
    ['run', '--rm', '-e', `SYNC_PASSWORD=${password}`, 'python:3.12-slim', 'python', '-c', py],
    { encoding: 'utf8', maxBuffer: 10 * 1024 * 1024 },
  )
  if (r.status !== 0) {
    console.error('hash failed')
    process.exit(1)
  }
  const hash = (r.stdout || '').trim()
  if (!hash.startsWith('$argon2')) {
    console.error('hash output invalid')
    process.exit(1)
  }
  return hash
}

async function check() {
  const out = psql(`
SELECT t.slug || '|' || t.status || '|' || COALESCE(a.email,'(none)') || '|' ||
       COALESCE(a.role_code,'') || '|' || COALESCE(length(a.password_hash)::text,'0') || '|' ||
       COALESCE(left(a.password_hash,12),'')
FROM tenants t
LEFT JOIN admins a ON a.tenant_id = t.id AND lower(a.email) = lower('${EMAIL}')
WHERE t.slug = '${SLUG}';
`)
  console.log('xibata_row=', out || '(no tenant)')
}

async function repair() {
  const password = requireEnv('SYNC_PASSWORD')
  const hash = await hashPassword(password)
  console.log('hash_prefix=', hash.slice(0, 12), 'hash_len=', hash.length)

  const tenantId = psql(`SELECT id FROM tenants WHERE slug = '${SLUG}'`)
  if (!tenantId) {
    console.error('tenant xibata not found')
    process.exit(1)
  }
  const adminId = psql(
    `SELECT id FROM admins WHERE tenant_id = '${tenantId}' AND lower(email) = lower('${EMAIL}')`,
  )
  if (adminId) {
    // Escape single quotes in hash for SQL
    const esc = hash.replace(/'/g, "''")
    psql(`UPDATE admins SET password_hash = '${esc}' WHERE id = '${adminId}'`)
    console.log('updated_admin=1')
  } else {
    const name = psql(`SELECT COALESCE(name, 'Admin') FROM tenants WHERE id = '${tenantId}'`) || 'Admin'
    const id = cryptoRandomId()
    const esc = hash.replace(/'/g, "''")
    const escName = name.replace(/'/g, "''")
    psql(
      `INSERT INTO admins (id, tenant_id, email, password_hash, name) VALUES ('${id}', '${tenantId}', '${EMAIL}', '${esc}', '${escName}')`,
    )
    console.log('created_admin=1')
  }
}

function cryptoRandomId() {
  return randomBytes(16).toString('hex')
}

async function loginTest() {
  const password = requireEnv('SYNC_PASSWORD')
  const res = await fetch(`${ECOM_API}/api/auth/admin/login`, {
    method: 'POST',
    headers: { 'content-type': 'application/json' },
    body: JSON.stringify({ email: EMAIL, password, tenant_slug: SLUG }),
  })
  const text = await res.text()
  let body
  try {
    body = JSON.parse(text)
  } catch {
    body = {}
  }
  // Never print token or password
  console.log(
    JSON.stringify({
      status: res.status,
      ok: res.ok,
      has_token: Boolean(body.token),
      tenant_slug: body.tenant_slug || null,
      name_present: Boolean(body.name),
      error: body.error || null,
    }),
  )
  process.exit(res.ok ? 0 : 1)
}

const mode = process.argv[2] || '--check'
if (mode === '--check') await check()
else if (mode === '--repair') {
  await repair()
  await loginTest()
} else if (mode === '--login-test') await loginTest()
else {
  console.error('unknown mode', mode)
  process.exit(2)
}
