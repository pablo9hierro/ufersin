// Sobe a Servitrine inteira no computador local.
//   node local/setup.mjs          -> sobe (idempotente)
//   node local/setup.mjs down     -> para tudo (dados preservados nos volumes)
//   node local/setup.mjs status   -> health checks
import { execFileSync, spawnSync } from 'node:child_process'
import crypto from 'node:crypto'
import fs from 'node:fs'
import path from 'node:path'
import { fileURLToPath, pathToFileURL } from 'node:url'
import pg from 'pg'

const here = path.dirname(fileURLToPath(import.meta.url))
const root = path.resolve(here, '..')
const envFile = path.join(here, '.env')
const supabaseBin = path.join(here, 'node_modules', 'supabase', 'bin', process.platform === 'win32' ? 'supabase.exe' : 'supabase')
const DB_URL = 'postgresql://postgres:postgres@127.0.0.1:54322/postgres'
const SUPABASE_URL = 'http://127.0.0.1:54321'
const SUPERADMIN = { email: 'superadmin@servitrine.local', password: 'servitrine123' }

const log = (msg) => console.log(`\x1b[36m[servitrine]\x1b[0m ${msg}`)

function run(cmd, args, opts = {}) {
  const r = spawnSync(cmd, args, { stdio: 'inherit', cwd: root, ...opts })
  if (r.status !== 0) throw new Error(`falhou: ${cmd} ${args.join(' ')} (exit ${r.status})`)
}

function checkDependencies() {
  for (const [cmd, args] of [['docker', ['info']], ['docker', ['compose', 'version']]]) {
    if (spawnSync(cmd, args, { stdio: 'ignore' }).status !== 0) {
      throw new Error('Docker não está disponível. Abra o Docker Desktop e rode de novo.')
    }
  }
  if (!fs.existsSync(supabaseBin)) throw new Error('Rode antes: npm install --prefix local')
}

function ensureSigningKey() {
  const file = path.join(root, 'supabase', 'signing_keys.json')
  if (fs.existsSync(file)) return
  const { privateKey } = crypto.generateKeyPairSync('ec', { namedCurve: 'P-256' })
  const jwk = privateKey.export({ format: 'jwk' })
  fs.writeFileSync(file, JSON.stringify([{ ...jwk, kid: crypto.randomUUID(), alg: 'ES256', use: 'sig', key_ops: ['sign', 'verify'], ext: true }], null, 2))
  log('chave de assinatura ES256 gerada (supabase/signing_keys.json)')
}

function supabaseStatus() {
  const r = spawnSync(supabaseBin, ['status', '-o', 'env'], { cwd: root, encoding: 'utf8' })
  if (r.status !== 0) return null
  const out = {}
  for (const line of r.stdout.split(/\r?\n/)) {
    const m = line.match(/^([A-Z_]+)="?(.*?)"?$/)
    if (m) out[m[1]] = m[2]
  }
  return out.ANON_KEY ? out : null
}

function ensureSupabase() {
  let status = supabaseStatus()
  if (!status) {
    log('subindo Supabase local (primeira vez baixa as imagens)...')
    run(supabaseBin, ['start', '-x', 'edge-runtime,logflare,vector,realtime,imgproxy,supavisor'])
    status = supabaseStatus()
  }
  if (!status) throw new Error('Supabase local não respondeu ao status')
  return status
}

function readEnv() {
  if (!fs.existsSync(envFile)) return {}
  return Object.fromEntries(
    fs.readFileSync(envFile, 'utf8').split(/\r?\n/).map((l) => l.match(/^([A-Z0-9_]+)=(.*)$/)).filter(Boolean).map((m) => [m[1], m[2]]),
  )
}

function writeEnv(status) {
  const env = readEnv()
  const secret = () => crypto.randomBytes(32).toString('hex')
  env.ENGINE_JWT_SECRET ||= secret()
  env.ENGINE_INTERNAL_KEY ||= secret()
  env.PLATFORM_INTERNAL_KEY ||= secret()
  env.SUPABASE_ANON_KEY = status.ANON_KEY
  env.SUPABASE_SERVICE_ROLE_KEY = status.SERVICE_ROLE_KEY
  fs.writeFileSync(envFile, Object.entries(env).map(([k, v]) => `${k}=${v}`).join('\n') + '\n')
  return env
}

async function withDb(fn) {
  const client = new pg.Client({ connectionString: DB_URL })
  await client.connect()
  try {
    return await fn(client)
  } finally {
    await client.end()
  }
}

const hasTable = (c, name) => c.query('SELECT to_regclass($1) AS t', [name]).then((r) => r.rows[0].t !== null)

async function stepDone(c, name) {
  await c.query('CREATE TABLE IF NOT EXISTS public.local_setup_steps (name text PRIMARY KEY, applied_at timestamptz NOT NULL DEFAULT now())')
  return (await c.query('SELECT 1 FROM public.local_setup_steps WHERE name = $1', [name])).rowCount > 0
}

const markStep = (c, name) => c.query('INSERT INTO public.local_setup_steps (name) VALUES ($1) ON CONFLICT DO NOTHING', [name])

async function applyKit(phase) {
  const done = await withDb((c) => stepDone(c, `kit-${phase}`))
  if (done) return
  log(`aplicando kit de banco (fase ${phase})...`)
  run('node', [path.join(root, 'scripts', 'new-supabase', 'apply.mjs'), DB_URL, phase], {
    env: { ...process.env, PG_MODULE: pathToFileURL(path.join(here, 'node_modules', 'pg', 'lib', 'index.js')).href },
  })
  await withDb((c) => markStep(c, `kit-${phase}`))
}

/** SQL idempotente em local/sql/*.sql, aplicado depois que os backends migraram. */
async function applyLocalSql() {
  const dir = path.join(here, 'sql')
  if (!fs.existsSync(dir)) return
  await withDb(async (c) => {
    for (const file of fs.readdirSync(dir).filter((f) => f.endsWith('.sql')).sort()) {
      const sql = fs.readFileSync(path.join(dir, file), 'utf8')
      const name = `sql:${file}:${crypto.createHash('sha1').update(sql).digest('hex').slice(0, 10)}`
      if (await stepDone(c, name)) continue
      log(`aplicando ${file}`)
      await c.query('RESET search_path')
      await c.query(sql)
      await markStep(c, name)
    }
    await c.query("NOTIFY pgrst, 'reload schema'")
    await c.query("NOTIFY pgrst, 'reload config'")
  })
}

async function waitFor(url, label, tries = 120) {
  for (let i = 0; i < tries; i++) {
    try {
      const r = await fetch(url, { signal: AbortSignal.timeout(3000) })
      if (r.ok) return log(`${label} ok`)
    } catch {
      /* ainda subindo */
    }
    await new Promise((r) => setTimeout(r, 2000))
  }
  throw new Error(`${label} não respondeu em ${url}`)
}

async function seedSuperadmin(env) {
  const headers = { apikey: env.SUPABASE_SERVICE_ROLE_KEY, Authorization: `Bearer ${env.SUPABASE_SERVICE_ROLE_KEY}`, 'Content-Type': 'application/json' }
  const exists = await withDb((c) => c.query('SELECT id FROM auth.users WHERE email = $1', [SUPERADMIN.email]))
  let id = exists.rows[0]?.id
  if (!id) {
    const res = await fetch(`${SUPABASE_URL}/auth/v1/admin/users`, {
      method: 'POST',
      headers,
      body: JSON.stringify({ ...SUPERADMIN, email_confirm: true, user_metadata: { role: 'superadmin' } }),
    })
    if (!res.ok) throw new Error(`criar superadmin: ${res.status} ${await res.text()}`)
    id = (await res.json()).id
    log('superadmin criado no Auth local')
  }
  await withDb((c) =>
    c.query('INSERT INTO servitrine.platform_admins (user_id, email) VALUES ($1, $2) ON CONFLICT (user_id) DO UPDATE SET email = EXCLUDED.email', [id, SUPERADMIN.email]),
  )
}

const compose = (...args) => run('docker', ['compose', '--env-file', envFile, '-f', path.join(here, 'docker-compose.yml'), ...args])

async function health() {
  const targets = [
    ['Supabase', `${SUPABASE_URL}/auth/v1/health`],
    ['API do motor', 'http://localhost:4000/internal/health'],
    ['API da plataforma', 'http://localhost:4001/health'],
    ['Plataforma (web)', 'http://localhost:5174/'],
    ['Lojas (vitrine/painel)', 'http://localhost:5173/'],
  ]
  let ok = true
  for (const [label, url] of targets) {
    try {
      const r = await fetch(url, { signal: AbortSignal.timeout(4000), headers: label === 'Supabase' ? { apikey: readEnv().SUPABASE_ANON_KEY ?? '' } : {} })
      console.log(`${r.ok ? 'OK ' : 'ERRO'} ${label.padEnd(24)} ${url} (${r.status})`)
      ok &&= r.ok
    } catch (e) {
      console.log(`ERRO ${label.padEnd(24)} ${url} (${e.message})`)
      ok = false
    }
  }
  return ok
}

async function up() {
  checkDependencies()
  ensureSigningKey()
  const env = writeEnv(ensureSupabase())
  const fresh = !(await withDb((c) => hasTable(c, 'servitrine.admins')))
  if (fresh) await applyKit('pre')
  log('compilando e subindo as APIs (primeira vez demora alguns minutos)...')
  // Um build por vez: compilar os dois Rust juntos estoura a memória do Docker.
  compose('build', 'engine-api')
  compose('build', 'platform-api')
  compose('up', '-d', 'engine-api', 'platform-api')
  await waitFor('http://localhost:4000/internal/health', 'API do motor')
  await waitFor('http://localhost:4001/health', 'API da plataforma')
  await applyKit('post')
  await applyKit('tenant')
  await applyLocalSql()
  await seedSuperadmin(env)
  log('compilando e subindo os frontends...')
  compose('build', 'loja')
  compose('build', 'web')
  compose('up', '-d', 'loja', 'web')
  await waitFor('http://localhost:5174/', 'Plataforma')
  await waitFor('http://localhost:5173/', 'Lojas')
  console.log(`
  Plataforma Servitrine ........ http://localhost:5174
  Super Admin ................. http://localhost:5174/login   ${SUPERADMIN.email} / ${SUPERADMIN.password}
  Loja demo (vitrine) ......... http://localhost:5173/?tenant=servitrine-demo
  Loja demo (painel) .......... http://localhost:5173/admin/login?tenant=servitrine-demo   admin@servitrine-demo.com / admin123
  Supabase Studio (banco) ..... http://localhost:54323
  E-mails locais .............. http://localhost:54324
  API do motor / plataforma ... http://localhost:4000/api/docs  |  http://localhost:4001/api/docs
`)
}

const cmd = process.argv[2] ?? 'up'
try {
  if (cmd === 'down') {
    compose('down')
    execFileSync(supabaseBin, ['stop'], { cwd: root, stdio: 'inherit' })
  } else if (cmd === 'status') {
    process.exit((await health()) ? 0 : 1)
  } else {
    await up()
  }
} catch (e) {
  console.error(`\x1b[31m[servitrine] ${e.message}\x1b[0m`)
  process.exit(1)
}
