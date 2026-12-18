/**
 * Assistente IA sai do beta: vem junto com o plano (ecommerce e eletrônica),
 * o lojista liga/desliga pelo próprio toggle em /assistente-ia
 * (assistant_config.enabled). Sem allowlist — mantém a função só pra não
 * mexer nos call sites (AdminLayout, MeuPlano etc.).
 */
export function isAssistantIaBetaTenant(slug: string | null | undefined, _vertical?: string | null): boolean {
  return !!slug
}

/** Serviço externo opcional (repositório separado). Vazio = indisponível. */
export const ASSISTANT_IA_API_URL = (import.meta.env.VITE_ASSISTANT_IA_URL as string | undefined)?.replace(/\/$/, '') ?? ''
