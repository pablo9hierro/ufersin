// Uso:
//   node scripts/new-supabase/apply.mjs "<DATABASE_URL do owner>" pre  [--local]
//   (subir os 2 backends uma vez pra eles criarem loja.* e servitrine.* -- ver README.md)
//   node scripts/new-supabase/apply.mjs "<DATABASE_URL do owner>" post
// --local = Postgres puro de teste (cria stubs de storage/auth que o Supabase real já tem).
import fs from 'node:fs'
import path from 'node:path'
import { fileURLToPath } from 'node:url'
// PG_MODULE permite reaproveitar o `pg` instalado em local/ (ver local/setup.mjs).
const pg = (await import(process.env.PG_MODULE || 'pg')).default

const [, , url, phase, ...flags] = process.argv
if (!url || !['pre', 'post', 'tenant'].includes(phase)) {
  console.error('uso: node apply.mjs "<DATABASE_URL>" pre|post|tenant [--local]')
  process.exit(1)
}
const here = path.dirname(fileURLToPath(import.meta.url))
const repo = path.resolve(here, '../..')
const read = (p) => fs.readFileSync(p, 'utf8')

// O bootstrap legado agenda (pg_cron + pg_net) um job de Pix POR MINUTO contra tabela legada vazia,
// chamando uma URL antiga. Obsoleto (Pix hoje é o Rust) -- fora do kit.
function withoutLegacyPixCron(sql) {
  const before = sql.length
  const out = sql
    .replace(/CREATE EXTENSION IF NOT EXISTS pg_cron;\s*/g, '')
    .replace(/CREATE EXTENSION IF NOT EXISTS pg_net;\s*/g, '')
    .replace(/DO \$\$\s*BEGIN\s*IF EXISTS \(SELECT 1 FROM cron\.job[\s\S]*?END \$\$;/g, '')
    .replace(/SELECT cron\.schedule\([^\n]*\n/g, '')
  if (out.length === before) throw new Error('filtro do pg_cron não casou -- bootstrap mudou?')
  if (/cron\.schedule|CREATE EXTENSION IF NOT EXISTS pg_cron/.test(out)) throw new Error('sobrou pg_cron no bootstrap')
  return out
}

// Patches de login de cliente por loja (escritos quando o schema ainda se chamava `sunset`).
const tenantPatch = (file) => [
  `ecommerce/supabase/${file} (sunset -> loja)`,
  () => read(path.join(repo, 'ecommerce/supabase', file)).replace(/\bsunset\./g, 'loja.'),
]
const tenantSteps = [
  ['colunas de cliente', () => `ALTER TABLE servitrine.customers ADD COLUMN IF NOT EXISTS tenant_id text;
    -- reexecução: remove os envoltórios do passo 43 para os patches recriarem os originais
    DROP FUNCTION IF EXISTS servitrine.customer_verify_login_code(text, text, text);
    DROP FUNCTION IF EXISTS servitrine.customer_verify_reset_code(text, text, text);
    DROP FUNCTION IF EXISTS servitrine.customer_reset_password(text, text, text, text);
    DROP FUNCTION IF EXISTS servitrine._inner_verify_login_code(text, text, text);
    DROP FUNCTION IF EXISTS servitrine._inner_verify_reset_code(text, text, text);
    DROP FUNCTION IF EXISTS servitrine._inner_reset_password(text, text, text, text);`],
  tenantPatch('servitrine_customer_auth_tenant_scope.sql'),
  tenantPatch('servitrine_customer_register_birthdate_optional.sql'),
  tenantPatch('servitrine_customer_otp_login.sql'),
  tenantPatch('servitrine_track_orders_fuzzy_phone.sql'),
  ['40_isolamento_camada_rpc.sql', () => read(path.join(here, '40_isolamento_camada_rpc.sql'))],
  ['41_sincronia_plataforma.sql', () => read(path.join(here, '41_sincronia_plataforma.sql'))],
  ['42_ajustes_funcoes.sql', () => read(path.join(here, '42_ajustes_funcoes.sql'))],
  // Configuração pública da vitrine e preferências do lojista (tabela da plataforma).
  ['backend/scripts/servitrine_tenant_config_rpc.sql', () => read(path.join(repo, 'backend/scripts/servitrine_tenant_config_rpc.sql'))],
  ['43_codigos_de_cliente.sql', () => read(path.join(here, '43_codigos_de_cliente.sql'))],
]

const steps =
  phase === 'tenant' ? tenantSteps : phase === 'pre'
    ? [
        ['00_prepare.sql', () => read(path.join(here, '00_prepare.sql'))],
        ...(flags.includes('--local') ? [['local-test/supabase_stubs.sql', () => read(path.join(here, 'local-test/supabase_stubs.sql'))]] : []),
        ['supabase/servitrine-migration/0001_bootstrap_servitrine_schema.sql (sem pg_cron)', () =>
          withoutLegacyPixCron(read(path.join(repo, 'supabase/servitrine-migration/0001_bootstrap_servitrine_schema.sql')))],
      ]
    : [
        ['ecommerce/supabase/servitrine_create_order_fiscal_context.sql', () => read(path.join(repo, 'ecommerce/supabase/servitrine_create_order_fiscal_context.sql'))],
        ['ecommerce/supabase/servitrine_get_order_shipping_tenant_fix.sql', () => read(path.join(repo, 'ecommerce/supabase/servitrine_get_order_shipping_tenant_fix.sql'))],
        ['ecommerce/supabase/servitrine_create_order_contribuinte_icms.sql', () => read(path.join(repo, 'ecommerce/supabase/servitrine_create_order_contribuinte_icms.sql'))],
        ['30_motoboy_run_fixes.sql', () => read(path.join(here, '30_motoboy_run_fixes.sql'))],
      ]

const client = new pg.Client({
  connectionString: url.replace(/[?&]sslmode=[^&]*/, ''),
  ssl: /supabase|pooler/.test(url) ? { rejectUnauthorized: false } : false,
})
await client.connect()
for (const [name, load] of steps) {
  process.stdout.write(`-> ${name} ... `)
  await client.query('RESET search_path')
  try {
    await client.query(load())
    console.log('ok')
  } catch (e) {
    console.log('ERRO')
    console.error(`   ${e.message}${e.where ? '\n   ' + e.where : ''}`)
    await client.end()
    process.exit(1)
  }
}
await client.end()
console.log(`fase "${phase}" concluída`)
