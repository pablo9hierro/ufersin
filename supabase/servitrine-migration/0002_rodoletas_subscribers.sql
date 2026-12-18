-- =====================================================================
-- Rodoletas (plataforma SaaS) — tabelas de assinantes, no MESMO schema
-- `servitrine` do motor, mas com prefixo claro pra não colidir com
-- products/orders/admins do e-commerce.
-- Espelho das migrations backend/migrations/0001..0005.
-- Rode DEPOIS de 0001_bootstrap_servitrine_schema.sql.
-- =====================================================================

SET search_path TO servitrine, public, extensions;

CREATE TABLE IF NOT EXISTS rodoletas_subscribers (
  id text PRIMARY KEY,
  loja_nome text NOT NULL,
  responsavel_nome text NOT NULL,
  whatsapp text NOT NULL,
  email text NOT NULL,
  password_hash text,
  plan_code text,
  valor_mensal double precision,
  gateway text,
  mp_preapproval_id text,
  status text NOT NULL DEFAULT 'sem_assinatura'
    CHECK (status IN ('sem_assinatura','pendente','ativo','pausado','cancelado')),
  onboarding_status text NOT NULL DEFAULT 'aguardando_pagamento'
    CHECK (onboarding_status IN ('aguardando_pagamento','aguardando_onboarding','provisionado')),
  tenant_id text,
  categoria text,
  endereco text,
  logo_url text,
  cor_principal text,
  banner_url text,
  slug text,
  documento text,
  tipo_documento text CHECK (tipo_documento IN ('cnpj','cpf')),
  vender_externamente boolean NOT NULL DEFAULT true,
  whatsapp_habilitado boolean NOT NULL DEFAULT true,
  forma_pagamento text NOT NULL DEFAULT 'manual'
    CHECK (forma_pagamento IN ('manual','plataforma')),
  plataforma_pagamento text
    CHECK (plataforma_pagamento IS NULL OR plataforma_pagamento IN ('mercado_pago','abacate_pay')),
  plataforma_credenciais jsonb,
  created_at timestamptz NOT NULL DEFAULT now(),
  updated_at timestamptz NOT NULL DEFAULT now(),
  CONSTRAINT rodoletas_subscribers_plataforma_pagamento_requer_forma
    CHECK (forma_pagamento = 'manual' OR plataforma_pagamento IS NOT NULL)
);

CREATE INDEX IF NOT EXISTS idx_rodoletas_subscribers_email ON rodoletas_subscribers(email);
CREATE INDEX IF NOT EXISTS idx_rodoletas_subscribers_slug ON rodoletas_subscribers(slug);

NOTIFY pgrst, 'reload schema';
