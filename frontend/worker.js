// Arquivos estáticos; rotas de SPA caem no index certo (/loja/* → loja, resto → site).
export default {
  async fetch(request, env) {
    const res = await env.ASSETS.fetch(request)
    if (res.status !== 404) return res
    const url = new URL(request.url)
    if (/\.[a-z0-9]+$/i.test(url.pathname)) return res
    const index = url.pathname.startsWith('/loja/') ? '/loja/' : '/'
    return env.ASSETS.fetch(new Request(new URL(index, url), request))
  },
}
