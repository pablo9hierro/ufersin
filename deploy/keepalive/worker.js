// Mantém o backend (Render free) acordado e o projeto Supabase ativo (free pausa após 7 dias sem uso).
// No Supabase chama servitrine.manter_vivo(): grava uma linha e apaga em seguida (scripts/new-supabase/50_manter_vivo.sql).
export default {
  async scheduled(_event, env, ctx) {
    ctx.waitUntil(ping(env))
  },
  async fetch(_req, env) {
    return new Response(JSON.stringify(await ping(env)), { headers: { 'content-type': 'application/json' } })
  },
}

async function ping(env) {
  const t = (url, init) =>
    fetch(url, init).then((r) => r.status).catch((e) => String(e))
  return {
    api: await t(`${env.API_URL}/healthz`),
    backend: await t(`${env.API_URL}/u/health`),
    supabase: await t(`${env.SUPABASE_URL}/rest/v1/rpc/manter_vivo`, {
      method: 'POST',
      headers: { apikey: env.SUPABASE_PUBLISHABLE_KEY, 'Content-Profile': 'servitrine', 'content-type': 'application/json' },
      body: '{}',
    }),
  }
}
