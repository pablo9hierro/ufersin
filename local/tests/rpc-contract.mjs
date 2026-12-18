// Contrato frontend <-> banco: toda chamada supabase.rpc()/rpc() precisa de uma
// função em `servitrine` que aceite aqueles nomes de argumento. Também aponta
// funções ainda presas às tabelas legadas (vazias) do schema `servitrine`.
import fs from 'node:fs'
import path from 'node:path'
import { fileURLToPath } from 'node:url'
import pg from 'pg'

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '../..')
const ts = createTs()

function createTs() {
  const files = []
  const walk = (dir) => {
    for (const e of fs.readdirSync(dir, { withFileTypes: true })) {
      const p = path.join(dir, e.name)
      if (e.isDirectory()) walk(p)
      else if (/\.tsx?$/.test(e.name) && !/localApi|__tests__/.test(p)) files.push(p)
    }
  }
  walk(path.join(root, 'ecommerce/frontend/src'))
  walk(path.join(root, 'frontend/src'))
  return files
}

const calls = new Map()
for (const file of ts) {
  const src = fs.readFileSync(file, 'utf8')
  const re = /\brpc(?:<[^()]*?>)?\(\s*'([a-z0-9_]+)'\s*(?:,\s*\{([\s\S]*?)\}\s*\))?/g
  for (const m of src.matchAll(re)) {
    const args = [...(m[2] ?? '').matchAll(/\b(p_[a-z0-9_]+)\s*:/g)].map((a) => a[1])
    calls.set(`${m[1]}(${[...new Set(args)].sort().join(',')})`, { name: m[1], args, file: path.relative(root, file) })
  }
}

// Chamadas feitas por fetch direto no PostgREST.
for (const file of ts) {
  for (const m of fs.readFileSync(file, 'utf8').matchAll(/\/rest\/v1\/rpc\/([a-z0-9_]+)/g)) {
    if (![...calls.values()].some((c) => c.name === m[1])) calls.set(`${m[1]}(fetch)`, { name: m[1], args: null, file: path.relative(root, file) })
  }
}

const client = new pg.Client('postgresql://postgres:postgres@127.0.0.1:54322/postgres')
await client.connect()
const { rows } = await client.query(`
  SELECT p.proname AS name, coalesce(p.proargnames, '{}') AS argnames, p.pronargs AS n, p.pronargdefaults AS d, p.prosrc AS src
  FROM pg_proc p WHERE p.pronamespace = 'servitrine'::regnamespace`)
await client.end()

const missing = []
for (const [sig, call] of calls) {
  const candidates = rows.filter((r) => r.name === call.name)
  const ok = candidates.some((r) => {
    if (call.args === null) return true
    const names = r.argnames.slice(0, r.n)
    const required = names.slice(0, r.n - r.d)
    return call.args.every((a) => names.includes(a)) && required.every((a) => call.args.includes(a))
  })
  if (!ok) missing.push(`${sig}  [${candidates.length ? 'assinatura diferente' : 'não existe'}]  ${call.file}`)
}

// Caminho de reserva só para sessão antiga sem JWT (o painel autentica no motor,
// então estas assinaturas não são alcançadas).
const unreachable = /^admin_(create|update)_(product|motoboy|vendedor)\(/
const real = missing.filter((m) => !unreachable.test(m))

// Nenhuma tabela legada pode continuar sendo tabela: tem de ser visão sobre loja.*
const c2 = new pg.Client('postgresql://postgres:postgres@127.0.0.1:54322/postgres')
await c2.connect()
const legacy = await c2.query(`SELECT relname FROM pg_class WHERE relnamespace = 'servitrine'::regnamespace AND relkind = 'r'
  AND relname IN ('admins','categories','motoboys','order_items','orders','products','vendedores','shipping_settings','store_hours','store_status')`)
await c2.end()

console.log(`${calls.size} chamadas RPC; ${real.length} sem função compatível (${missing.length - real.length} reservas legadas ignoradas); ${legacy.rowCount} tabelas legadas ativas`)
if (real.length) console.log(['', 'INCOMPATÍVEIS:', ...real.sort()].join(String.fromCharCode(10)))
process.exit(real.length || legacy.rowCount ? 1 : 0)
