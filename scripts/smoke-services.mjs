#!/usr/bin/env node
/**
 * Smoke test — Vercel (frontend) + Railway (APIs).
 *
 * Uso:
 *   node scripts/smoke-services.mjs
 *   node scripts/smoke-services.mjs --json
 *
 * Opcional: RAILWAY_TOKEN no ambiente pra listar status dos deploys no Railway CLI.
 */

const TIMEOUT_MS = 15_000
const jsonMode = process.argv.includes('--json')

const checks = [
  // --- Vercel / frontend ---
  {
    group: 'vercel',
    name: 'resolutoo.com (frontend)',
    url: 'https://resolutoo.com/',
    expect: { status: [200], bodyIncludes: ['Resolutoo', 'Rodoletas'] }, // aceita brand antigo em cache
  },
  {
    group: 'vercel',
    name: 'www.resolutoo.com',
    url: 'https://www.resolutoo.com/',
    expect: { status: [200, 301, 308] },
  },
  {
    group: 'vercel',
    name: 'ufersin.vercel.app',
    url: 'https://ufersin.vercel.app/',
    expect: { status: [200] },
  },
  {
    group: 'vercel',
    name: 'planos',
    url: 'https://resolutoo.com/planos',
    expect: { status: [200] },
  },
  {
    group: 'vercel',
    name: 'login',
    url: 'https://resolutoo.com/login',
    expect: { status: [200] },
  },

  // --- Railway APIs ---
  {
    group: 'railway',
    name: 'ufersin-api /health',
    url: 'https://ufersin-api-production.up.railway.app/health',
    expect: { status: [200], bodyIncludes: ['ok'] },
  },
  {
    group: 'railway',
    name: 'ecommerce-api /internal/health',
    url: 'https://ecommerce-api-production-d447.up.railway.app/internal/health',
    expect: { status: [200] },
  },
  {
    group: 'railway',
    name: 'Evolution API /',
    url: 'https://evolution-api-production-8312.up.railway.app/',
    expect: { status: [200, 401, 404] }, // 401 sem apikey ainda conta como "no ar"
  },
  {
    group: 'railway',
    name: 'Evolution API /manager',
    url: 'https://evolution-api-production-8312.up.railway.app/manager/',
    expect: { status: [200] },
  },
]

async function probe(check) {
  const started = Date.now()
  const ctrl = new AbortController()
  const timer = setTimeout(() => ctrl.abort(), TIMEOUT_MS)
  try {
    const res = await fetch(check.url, {
      method: 'GET',
      redirect: 'follow',
      signal: ctrl.signal,
      headers: { Accept: 'text/html,application/json,*/*', 'User-Agent': 'resolutoo-smoke/1.0' },
    })
    const text = await res.text()
    const ms = Date.now() - started
    const statusOk = check.expect.status.includes(res.status)
    let bodyOk = true
    let bodyNote = ''
    if (check.expect.bodyIncludes?.length) {
      bodyOk = check.expect.bodyIncludes.some((s) => text.includes(s))
      if (!bodyOk) bodyNote = `body missing one of: ${check.expect.bodyIncludes.join(' | ')}`
    }
    const ok = statusOk && bodyOk
    return {
      group: check.group,
      name: check.name,
      url: check.url,
      ok,
      status: res.status,
      ms,
      detail: ok ? 'ok' : !statusOk ? `status ${res.status} (expected ${check.expect.status.join('/')})` : bodyNote,
      snippet: text.slice(0, 80).replace(/\s+/g, ' '),
    }
  } catch (e) {
    return {
      group: check.group,
      name: check.name,
      url: check.url,
      ok: false,
      status: 0,
      ms: Date.now() - started,
      detail: e.name === 'AbortError' ? `timeout ${TIMEOUT_MS}ms` : e.message,
      snippet: '',
    }
  } finally {
    clearTimeout(timer)
  }
}

async function railwayCliStatus() {
  if (!process.env.RAILWAY_TOKEN) {
    return { available: false, note: 'RAILWAY_TOKEN não setado — pulando listagem CLI' }
  }
  try {
    const { execSync } = await import('node:child_process')
    const raw = execSync('railway service list --json', {
      encoding: 'utf8',
      env: process.env,
      stdio: ['ignore', 'pipe', 'pipe'],
      timeout: 60_000,
    })
    const services = JSON.parse(raw)
    return {
      available: true,
      services: services.map((s) => ({
        name: s.name,
        status: s.status,
        latestDeploy: s.latestDeployment?.status ?? null,
        url: s.url ?? null,
        ok: s.status === 'SUCCESS' && (s.latestDeployment?.status === 'SUCCESS' || !s.latestDeployment),
      })),
    }
  } catch (e) {
    return { available: false, note: `railway CLI falhou: ${e.message}` }
  }
}

function printHuman(results, cli) {
  const by = { vercel: [], railway: [] }
  for (const r of results) by[r.group].push(r)

  console.log('\n=== VERCEL / FRONTEND ===')
  for (const r of by.vercel) {
    console.log(`${r.ok ? '✅' : '❌'} ${r.name}  [${r.status}] ${r.ms}ms — ${r.detail}`)
    if (!r.ok && r.snippet) console.log(`   ${r.snippet}`)
  }

  console.log('\n=== RAILWAY (HTTP) ===')
  for (const r of by.railway) {
    console.log(`${r.ok ? '✅' : '❌'} ${r.name}  [${r.status}] ${r.ms}ms — ${r.detail}`)
  }

  console.log('\n=== RAILWAY (CLI status) ===')
  if (!cli.available) {
    console.log(`⚠️  ${cli.note}`)
  } else {
    for (const s of cli.services) {
      const mark = s.ok ? '✅' : '❌'
      console.log(`${mark} ${s.name}  service=${s.status}  latestDeploy=${s.latestDeploy}  ${s.url || '(sem URL HTTP)'}`)
    }
    console.log('(Postgres/Redis: sem health HTTP — só status do deploy acima)')
  }

  const httpFail = results.filter((r) => !r.ok).length
  const cliFail = cli.available ? cli.services.filter((s) => !s.ok).length : 0
  console.log(`\nResumo: HTTP ${results.length - httpFail}/${results.length} ok` + (cli.available ? `; CLI ${cli.services.length - cliFail}/${cli.services.length} ok` : ''))
  return httpFail + cliFail
}

const results = await Promise.all(checks.map(probe))
const cli = await railwayCliStatus()

if (jsonMode) {
  console.log(JSON.stringify({ at: new Date().toISOString(), results, railwayCli: cli }, null, 2))
  process.exit(results.every((r) => r.ok) && (!cli.available || cli.services.every((s) => s.ok)) ? 0 : 1)
}

const fails = printHuman(results, cli)
process.exit(fails === 0 ? 0 : 1)
