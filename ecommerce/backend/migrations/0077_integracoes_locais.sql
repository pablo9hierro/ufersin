-- Hub de integrações (99Entrega, 99Food, Melhor Envio, pagamentos, WhatsApp
-- oficial, IA), MCP, impressão, importação de produtos e ledger de estoque.
-- Só ADICIONA: nenhuma tabela/coluna existente é removida.

-- ───────────────────────── Integrações ─────────────────────────

-- Configuração GLOBAL (Super Admin). `secrets` nunca sai do backend em claro.
CREATE TABLE IF NOT EXISTS platform_integrations (
  code TEXT PRIMARY KEY,
  name TEXT NOT NULL,
  category TEXT NOT NULL,
  enabled BOOLEAN NOT NULL DEFAULT true,
  mode TEXT NOT NULL DEFAULT 'simulado' CHECK (mode IN ('simulado', 'real')),
  config JSONB NOT NULL DEFAULT '{}'::jsonb,
  secrets JSONB NOT NULL DEFAULT '{}'::jsonb,
  last_status TEXT,
  last_message TEXT,
  last_checked_at TIMESTAMPTZ,
  updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

INSERT INTO platform_integrations (code, name, category) VALUES
  ('99entrega', '99Entrega', 'entrega'),
  ('99food', '99Food', 'marketplace'),
  ('melhorenvio', 'Melhor Envio', 'envio'),
  ('mercadopago', 'Mercado Pago', 'pagamento'),
  ('pagseguro', 'PagSeguro (PagBank)', 'pagamento'),
  ('stripe', 'Stripe', 'pagamento'),
  ('whatsapp', 'WhatsApp Business (Meta Cloud API)', 'mensagens'),
  ('ia', 'Inteligência artificial', 'ia')
ON CONFLICT (code) DO NOTHING;

-- Por loja: liga/desliga e credenciais próprias.
CREATE TABLE IF NOT EXISTS tenant_integrations (
  tenant_id TEXT NOT NULL REFERENCES tenants(id) ON DELETE CASCADE,
  code TEXT NOT NULL REFERENCES platform_integrations(code),
  enabled BOOLEAN NOT NULL DEFAULT true,
  config JSONB NOT NULL DEFAULT '{}'::jsonb,
  secrets JSONB NOT NULL DEFAULT '{}'::jsonb,
  updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  PRIMARY KEY (tenant_id, code)
);

CREATE TABLE IF NOT EXISTS integration_logs (
  id TEXT PRIMARY KEY DEFAULT gen_random_uuid()::text,
  tenant_id TEXT REFERENCES tenants(id) ON DELETE CASCADE,
  code TEXT NOT NULL,
  direction TEXT NOT NULL DEFAULT 'out' CHECK (direction IN ('out', 'in')),
  operation TEXT NOT NULL,
  mode TEXT NOT NULL,
  ok BOOLEAN NOT NULL,
  request JSONB,
  response JSONB,
  error TEXT,
  created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS idx_integration_logs_code ON integration_logs(code, created_at DESC);
CREATE INDEX IF NOT EXISTS idx_integration_logs_tenant ON integration_logs(tenant_id, created_at DESC);

-- ───────────────────────── WhatsApp ─────────────────────────

CREATE TABLE IF NOT EXISTS whatsapp_messages (
  id TEXT PRIMARY KEY DEFAULT gen_random_uuid()::text,
  tenant_id TEXT REFERENCES tenants(id) ON DELETE CASCADE,
  instance TEXT NOT NULL DEFAULT '',
  direction TEXT NOT NULL DEFAULT 'out' CHECK (direction IN ('out', 'in')),
  phone TEXT NOT NULL,
  body TEXT NOT NULL,
  status TEXT NOT NULL,
  mode TEXT NOT NULL,
  external_id TEXT,
  error TEXT,
  created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS idx_whatsapp_messages_tenant ON whatsapp_messages(tenant_id, created_at DESC);

-- LGPD: campanha de marketing só vai pra quem tem consentimento registrado.
CREATE TABLE IF NOT EXISTS customer_consents (
  tenant_id TEXT NOT NULL REFERENCES tenants(id) ON DELETE CASCADE,
  whatsapp TEXT NOT NULL,
  marketing_opt_in BOOLEAN NOT NULL,
  source TEXT NOT NULL DEFAULT 'painel',
  updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  PRIMARY KEY (tenant_id, whatsapp)
);

CREATE TABLE IF NOT EXISTS campaigns (
  id TEXT PRIMARY KEY DEFAULT gen_random_uuid()::text,
  tenant_id TEXT NOT NULL REFERENCES tenants(id) ON DELETE CASCADE,
  name TEXT NOT NULL,
  kind TEXT NOT NULL CHECK (kind IN ('fidelizacao', 'recuperacao', 'promocao')),
  audience TEXT NOT NULL CHECK (audience IN ('todos', 'recorrentes', 'inativos', 'novos', 'alto_ticket')),
  message TEXT NOT NULL,
  coupon_code TEXT,
  total_audience INTEGER NOT NULL DEFAULT 0,
  sent INTEGER NOT NULL DEFAULT 0,
  skipped_no_consent INTEGER NOT NULL DEFAULT 0,
  failed INTEGER NOT NULL DEFAULT 0,
  created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

-- ───────────────────────── Entregas terceirizadas ─────────────────────────

ALTER TABLE tenant_delivery_settings DROP CONSTRAINT IF EXISTS tenant_delivery_settings_primary_provider_check;
ALTER TABLE tenant_delivery_settings DROP CONSTRAINT IF EXISTS tenant_delivery_settings_fallback_provider_check;
ALTER TABLE tenant_delivery_settings ADD CONSTRAINT tenant_delivery_settings_primary_provider_check
  CHECK (primary_provider IN ('uber_direct', '99entrega'));
ALTER TABLE tenant_delivery_settings ADD CONSTRAINT tenant_delivery_settings_fallback_provider_check
  CHECK (fallback_provider IN ('uber_direct', '99entrega'));
ALTER TABLE delivery_provider_credentials DROP CONSTRAINT IF EXISTS delivery_provider_credentials_provider_check;
ALTER TABLE delivery_provider_credentials ADD CONSTRAINT delivery_provider_credentials_provider_check
  CHECK (provider IN ('uber_direct', '99entrega'));
ALTER TABLE delivery_attempts DROP CONSTRAINT IF EXISTS delivery_attempts_provider_check;
ALTER TABLE delivery_attempts ADD CONSTRAINT delivery_attempts_provider_check
  CHECK (provider IN ('uber_direct', '99entrega'));
ALTER TABLE delivery_webhook_events DROP CONSTRAINT IF EXISTS delivery_webhook_events_provider_check;
ALTER TABLE delivery_webhook_events ADD CONSTRAINT delivery_webhook_events_provider_check
  CHECK (provider IN ('uber_direct', '99entrega'));

ALTER TABLE deliveries ADD COLUMN IF NOT EXISTS courier JSONB;
ALTER TABLE deliveries ADD COLUMN IF NOT EXISTS tracking_url TEXT;
ALTER TABLE deliveries ADD COLUMN IF NOT EXISTS history JSONB NOT NULL DEFAULT '[]'::jsonb;

-- ───────────────────────── 99Food ─────────────────────────

ALTER TABLE orders ADD COLUMN IF NOT EXISTS canal TEXT NOT NULL DEFAULT 'loja';

CREATE TABLE IF NOT EXISTS food99_orders (
  id TEXT PRIMARY KEY DEFAULT gen_random_uuid()::text,
  tenant_id TEXT NOT NULL REFERENCES tenants(id) ON DELETE CASCADE,
  external_order_id TEXT NOT NULL,
  status TEXT NOT NULL DEFAULT 'novo' CHECK (status IN ('novo', 'confirmado', 'pronto', 'entregue', 'cancelado')),
  order_id TEXT REFERENCES orders(id) ON DELETE SET NULL,
  mode TEXT NOT NULL,
  payload JSONB NOT NULL,
  created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  UNIQUE (tenant_id, external_order_id)
);

-- ───────────────────────── Envios (Melhor Envio) ─────────────────────────

CREATE TABLE IF NOT EXISTS shipments (
  id TEXT PRIMARY KEY DEFAULT gen_random_uuid()::text,
  tenant_id TEXT NOT NULL REFERENCES tenants(id) ON DELETE CASCADE,
  order_id TEXT REFERENCES orders(id) ON DELETE SET NULL,
  mode TEXT NOT NULL,
  service_id TEXT NOT NULL,
  service_name TEXT NOT NULL,
  carrier TEXT NOT NULL,
  price DOUBLE PRECISION NOT NULL,
  delivery_days INTEGER,
  status TEXT NOT NULL DEFAULT 'no_carrinho' CHECK (status IN (
    'no_carrinho', 'pago', 'etiqueta_gerada', 'postado', 'em_transito', 'entregue', 'cancelado')),
  external_id TEXT,
  tracking_code TEXT,
  label_url TEXT,
  sender JSONB NOT NULL DEFAULT '{}'::jsonb,
  recipient JSONB NOT NULL DEFAULT '{}'::jsonb,
  package JSONB NOT NULL DEFAULT '{}'::jsonb,
  history JSONB NOT NULL DEFAULT '[]'::jsonb,
  created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS idx_shipments_tenant ON shipments(tenant_id, created_at DESC);

-- ───────────────────────── Pagamentos (multi-provedor) ─────────────────────────

CREATE TABLE IF NOT EXISTS payment_transactions (
  id TEXT PRIMARY KEY DEFAULT gen_random_uuid()::text,
  tenant_id TEXT NOT NULL REFERENCES tenants(id) ON DELETE CASCADE,
  order_id TEXT REFERENCES orders(id) ON DELETE SET NULL,
  provider TEXT NOT NULL CHECK (provider IN ('mercadopago', 'pagseguro', 'stripe')),
  method TEXT NOT NULL CHECK (method IN ('pix', 'credito', 'debito', 'link', 'pos')),
  amount DOUBLE PRECISION NOT NULL CHECK (amount > 0),
  status TEXT NOT NULL DEFAULT 'pendente' CHECK (status IN (
    'pendente', 'aprovado', 'recusado', 'cancelado', 'estornado', 'falhou')),
  mode TEXT NOT NULL,
  external_id TEXT,
  checkout_url TEXT,
  pix_copia_cola TEXT,
  error TEXT,
  history JSONB NOT NULL DEFAULT '[]'::jsonb,
  created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS idx_payment_tx_tenant ON payment_transactions(tenant_id, created_at DESC);
CREATE INDEX IF NOT EXISTS idx_payment_tx_external ON payment_transactions(provider, external_id);

CREATE TABLE IF NOT EXISTS payment_webhook_events (
  provider TEXT NOT NULL,
  external_event_id TEXT NOT NULL,
  processed_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  PRIMARY KEY (provider, external_event_id)
);

-- ───────────────────────── MCP ─────────────────────────

CREATE TABLE IF NOT EXISTS mcp_tokens (
  id TEXT PRIMARY KEY DEFAULT gen_random_uuid()::text,
  tenant_id TEXT NOT NULL REFERENCES tenants(id) ON DELETE CASCADE,
  name TEXT NOT NULL,
  authorized_person TEXT NOT NULL,
  token_hash TEXT NOT NULL UNIQUE,
  token_prefix TEXT NOT NULL,
  scopes TEXT[] NOT NULL,
  created_by TEXT NOT NULL,
  expires_at TIMESTAMPTZ,
  revoked_at TIMESTAMPTZ,
  last_used_at TIMESTAMPTZ,
  created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE IF NOT EXISTS mcp_audit (
  id TEXT PRIMARY KEY DEFAULT gen_random_uuid()::text,
  tenant_id TEXT NOT NULL REFERENCES tenants(id) ON DELETE CASCADE,
  token_id TEXT NOT NULL REFERENCES mcp_tokens(id) ON DELETE CASCADE,
  tool TEXT NOT NULL,
  args JSONB,
  ok BOOLEAN NOT NULL,
  error TEXT,
  created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS idx_mcp_audit_tenant ON mcp_audit(tenant_id, created_at DESC);

CREATE TABLE IF NOT EXISTS mcp_confirmations (
  id TEXT PRIMARY KEY DEFAULT gen_random_uuid()::text,
  token_id TEXT NOT NULL REFERENCES mcp_tokens(id) ON DELETE CASCADE,
  tool TEXT NOT NULL,
  args JSONB NOT NULL,
  summary TEXT NOT NULL,
  expires_at TIMESTAMPTZ NOT NULL,
  used_at TIMESTAMPTZ
);

-- ───────────────────────── Impressão térmica ─────────────────────────

CREATE TABLE IF NOT EXISTS printers (
  id TEXT PRIMARY KEY DEFAULT gen_random_uuid()::text,
  tenant_id TEXT NOT NULL REFERENCES tenants(id) ON DELETE CASCADE,
  name TEXT NOT NULL,
  sector TEXT NOT NULL CHECK (sector IN ('geral', 'cozinha', 'balcao', 'caixa')),
  kind TEXT NOT NULL CHECK (kind IN ('local', 'rede')),
  address TEXT,
  columns INTEGER NOT NULL DEFAULT 48 CHECK (columns BETWEEN 24 AND 64),
  active BOOLEAN NOT NULL DEFAULT true,
  created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE IF NOT EXISTS print_jobs (
  id TEXT PRIMARY KEY DEFAULT gen_random_uuid()::text,
  tenant_id TEXT NOT NULL REFERENCES tenants(id) ON DELETE CASCADE,
  printer_id TEXT REFERENCES printers(id) ON DELETE SET NULL,
  order_id TEXT,
  doc_type TEXT NOT NULL CHECK (doc_type IN ('pedido', 'comanda', 'cozinha', 'comprovante')),
  content TEXT NOT NULL,
  escpos_base64 TEXT NOT NULL,
  status TEXT NOT NULL CHECK (status IN ('visualizacao', 'impresso', 'falhou')),
  error TEXT,
  created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS idx_print_jobs_tenant ON print_jobs(tenant_id, created_at DESC);

-- ───────────────────────── Importação de produtos ─────────────────────────

CREATE TABLE IF NOT EXISTS import_batches (
  id TEXT PRIMARY KEY DEFAULT gen_random_uuid()::text,
  tenant_id TEXT NOT NULL REFERENCES tenants(id) ON DELETE CASCADE,
  source TEXT NOT NULL,
  filename TEXT NOT NULL,
  total INTEGER NOT NULL,
  created INTEGER NOT NULL,
  updated INTEGER NOT NULL,
  skipped INTEGER NOT NULL,
  errors JSONB NOT NULL DEFAULT '[]'::jsonb,
  created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

-- ───────────────────────── Estoque ─────────────────────────
-- Todo caminho que altera products.quantity (admin, checkout via RPC, PDV,
-- comandas, importação, MCP, cancelamento) passa a deixar rastro no ledger
-- `stock_movements` que já existia.

ALTER TABLE stock_movements ADD COLUMN IF NOT EXISTS quantity_after DOUBLE PRECISION;

CREATE OR REPLACE FUNCTION log_product_stock_change() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = loja, public AS $$
DECLARE
  v_delta DOUBLE PRECISION;
  v_reason TEXT := NULLIF(current_setting('app.stock_reason', true), '');
BEGIN
  IF TG_OP = 'INSERT' THEN
    v_delta := NEW.quantity;
    v_reason := COALESCE(v_reason, 'estoque_inicial');
  ELSE
    v_delta := NEW.quantity - OLD.quantity;
    v_reason := COALESCE(v_reason, CASE WHEN NEW.quantity < OLD.quantity THEN 'saida' ELSE 'entrada' END);
  END IF;
  IF v_delta <> 0 THEN
    INSERT INTO loja.stock_movements (id, tenant_id, entity_type, entity_id, delta, reason, quantity_after)
    VALUES (gen_random_uuid()::text, NEW.tenant_id, 'product', NEW.id, v_delta, v_reason, NEW.quantity);
  END IF;
  RETURN NEW;
END;
$$;

DROP TRIGGER IF EXISTS trg_product_stock_ledger ON products;
CREATE TRIGGER trg_product_stock_ledger
  AFTER INSERT OR UPDATE OF quantity ON products
  FOR EACH ROW EXECUTE FUNCTION log_product_stock_change();

-- ───────────────────────── Feature flags por plano ─────────────────────────

INSERT INTO features (code, name, description) VALUES
  ('integracoes', 'Integrações', '99Entrega, 99Food, Melhor Envio e pagamentos'),
  ('mcp', 'Assistente via MCP', 'Gestão da loja por assistentes compatíveis com MCP'),
  ('importacao', 'Importação de produtos', 'CSV, XLSX, TXT, XML e cadastro por IA'),
  ('impressao', 'Impressão térmica', 'Pedidos, comandas e comprovantes')
ON CONFLICT (code) DO NOTHING;

INSERT INTO plan_features (plan_id, feature_code)
SELECT p.id, f.code
FROM plans p
CROSS JOIN (VALUES ('integracoes'), ('mcp'), ('importacao'), ('impressao'), ('entrega_terceirizada')) AS f(code)
WHERE p.id IN ('plan_essential', 'plan_management', 'plan_premium', 'plan_eletronica')
ON CONFLICT DO NOTHING;

INSERT INTO plan_features (plan_id, feature_code)
SELECT p.id, f.code
FROM plans p
CROSS JOIN (VALUES ('importacao'), ('impressao')) AS f(code)
WHERE p.id = 'plan_starter'
ON CONFLICT DO NOTHING;

-- ───────────────────────── RLS (mesmo padrão de 0005/0016) ─────────────────────────

DO $$
DECLARE
  t TEXT;
BEGIN
  FOREACH t IN ARRAY ARRAY['tenant_integrations', 'integration_logs', 'whatsapp_messages', 'customer_consents',
    'campaigns', 'food99_orders', 'shipments', 'payment_transactions', 'mcp_tokens', 'mcp_audit', 'printers',
    'print_jobs', 'import_batches']
  LOOP
    EXECUTE format('ALTER TABLE %I ENABLE ROW LEVEL SECURITY', t);
    EXECUTE format('DROP POLICY IF EXISTS tenant_isolation ON %I', t);
    EXECUTE format(
      'CREATE POLICY tenant_isolation ON %I USING (tenant_id = current_setting(''app.tenant_id'', true)) WITH CHECK (tenant_id = current_setting(''app.tenant_id'', true))',
      t
    );
  END LOOP;
END $$;
ALTER TABLE platform_integrations ENABLE ROW LEVEL SECURITY;
ALTER TABLE mcp_confirmations ENABLE ROW LEVEL SECURITY;
ALTER TABLE payment_webhook_events ENABLE ROW LEVEL SECURITY;
