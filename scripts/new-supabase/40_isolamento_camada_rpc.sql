-- 40_isolamento_camada_rpc.sql -- roda depois dos patches de cliente (fase "tenant" do apply.mjs).
--
-- A camada legada de RPCs (schema `servitrine`: cupons, promoções, CRM, aparência,
-- favoritos, corrida do motoboy...) nasceu single-tenant: tabelas sem tenant_id
-- (todas as lojas enxergavam as mesmas linhas) e várias funções lendo tabelas
-- legadas VAZIAS em vez dos dados reais de `loja.*`.
--
-- Correção sem reescrever ~100 funções:
--   1. as funções passam a pertencer a um papel SEM bypass de RLS;
--   2. a loja da requisição é fixada a partir do token validado (ou, nas funções
--      públicas, do slug da vitrine);
--   3. as tabelas legadas viram visões sobre `loja.*` (as antigas são renomeadas
--      para *_legado, nada é apagado);
--   4. cada tabela própria da camada ganha tenant_id + política RLS.
-- Idempotente.

DO $$
BEGIN
  IF NOT EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'servitrine_rpc') THEN
    CREATE ROLE servitrine_rpc NOLOGIN NOBYPASSRLS;
  END IF;
END $$;
GRANT servitrine_rpc TO postgres;

-- ───────── Loja da requisição ─────────

CREATE OR REPLACE FUNCTION servitrine.current_tenant() RETURNS text
LANGUAGE plpgsql STABLE SECURITY DEFINER SET search_path = servitrine, loja, public AS $$
DECLARE
  v text := nullif(current_setting('app.tenant_id', true), '');
  h text;
BEGIN
  IF v IS NOT NULL THEN
    RETURN v;
  END IF;
  h := nullif(current_setting('request.headers', true), '');
  IF h IS NULL THEN
    RETURN NULL;
  END IF;
  SELECT id INTO v FROM loja.tenants WHERE slug = (h::json ->> 'x-tenant-slug');
  RETURN v;
END $$;

-- ───────── Colunas que só existiam no schema legado ─────────

ALTER TABLE servitrine.customers ADD COLUMN IF NOT EXISTS tenant_id text;

DO $$
DECLARE
  t text;
  r record;
BEGIN
  FOREACH t IN ARRAY ARRAY['admins', 'categories', 'motoboys', 'order_items', 'orders', 'products', 'vendedores'] LOOP
    IF (SELECT relkind FROM pg_class WHERE oid = to_regclass('servitrine.' || t)) = 'r' THEN
      FOR r IN
        SELECT a.attname, format_type(a.atttypid, a.atttypmod) AS typ, pg_get_expr(d.adbin, d.adrelid) AS def
        FROM pg_attribute a
        LEFT JOIN pg_attrdef d ON d.adrelid = a.attrelid AND d.adnum = a.attnum
        WHERE a.attrelid = to_regclass('servitrine.' || t) AND a.attnum > 0 AND NOT a.attisdropped
          AND NOT EXISTS (SELECT 1 FROM information_schema.columns c
                          WHERE c.table_schema = 'loja' AND c.table_name = t AND c.column_name = a.attname)
      LOOP
        EXECUTE format('ALTER TABLE loja.%I ADD COLUMN %I %s %s', t, r.attname, r.typ,
                       CASE WHEN r.def IS NULL THEN '' ELSE 'DEFAULT ' || r.def END);
      END LOOP;
    END IF;
  END LOOP;
END $$;

-- ───────── Tabelas legadas -> visões sobre os dados reais ─────────

DO $$
DECLARE
  t text;
  fk record;
  cols text;
BEGIN
  FOREACH t IN ARRAY ARRAY['admins', 'categories', 'motoboys', 'order_items', 'orders', 'products', 'vendedores',
                           'shipping_settings', 'store_hours', 'store_status'] LOOP
    IF (SELECT relkind FROM pg_class WHERE oid = to_regclass('servitrine.' || t)) = 'r' THEN
      FOR fk IN SELECT conrelid::regclass AS tbl, conname FROM pg_constraint
                WHERE contype = 'f' AND confrelid = to_regclass('servitrine.' || t) LOOP
        EXECUTE format('ALTER TABLE %s DROP CONSTRAINT %I', fk.tbl, fk.conname);
      END LOOP;
      EXECUTE format('ALTER TABLE servitrine.%I RENAME TO %I', t, t || '_legado');
      EXECUTE format('REVOKE ALL ON servitrine.%I FROM anon, authenticated', t || '_legado');
    END IF;
    IF to_regclass('servitrine.' || t) IS NULL THEN
      SELECT string_agg(format('%I', column_name), ', ' ORDER BY ordinal_position) INTO cols
      FROM information_schema.columns WHERE table_schema = 'loja' AND table_name = t;
      IF t IN ('shipping_settings', 'store_status') THEN
        cols := '1 AS id, ' || cols;
      END IF;
      EXECUTE format('CREATE VIEW servitrine.%I WITH (security_invoker = true) AS SELECT %s FROM loja.%I', t, cols, t);
    END IF;
    EXECUTE format('ALTER TABLE loja.%I ALTER COLUMN tenant_id SET DEFAULT servitrine.current_tenant()', t);
  END LOOP;
END $$;

-- ───────── tenant_id nas tabelas próprias da camada ─────────

DO $$
DECLARE
  t text;
BEGIN
  FOREACH t IN ARRAY ARRAY['coupons', 'coupon_grants', 'coupon_product_discounts', 'crm_campanha_extra_coupons',
    'crm_segment_coupons', 'crm_segments', 'customer_favorites', 'motoboy_runs', 'motoboy_settlements',
    'page_decorations', 'promotion_category_discounts', 'promotion_product_discounts', 'promotions',
    'site_settings', 'customers'] LOOP
    EXECUTE format('ALTER TABLE servitrine.%I ADD COLUMN IF NOT EXISTS tenant_id text', t);
    EXECUTE format('ALTER TABLE servitrine.%I ALTER COLUMN tenant_id SET DEFAULT servitrine.current_tenant()', t);
    EXECUTE format('ALTER TABLE servitrine.%I ENABLE ROW LEVEL SECURITY', t);
    EXECUTE format('DROP POLICY IF EXISTS rpc_tenant ON servitrine.%I', t);
    EXECUTE format('CREATE POLICY rpc_tenant ON servitrine.%I FOR ALL TO servitrine_rpc '
                   'USING (tenant_id = servitrine.current_tenant()) WITH CHECK (tenant_id = servitrine.current_tenant())', t);
  END LOOP;
END $$;

-- Códigos/chaves passam a ser únicos POR LOJA.
ALTER TABLE servitrine.coupons DROP CONSTRAINT IF EXISTS coupons_code_key;
CREATE UNIQUE INDEX IF NOT EXISTS coupons_tenant_code ON servitrine.coupons (tenant_id, code);
ALTER TABLE servitrine.page_decorations DROP CONSTRAINT IF EXISTS page_decorations_pkey;
CREATE UNIQUE INDEX IF NOT EXISTS page_decorations_tenant_key ON servitrine.page_decorations (tenant_id, page_key);
ALTER TABLE servitrine.site_settings DROP CONSTRAINT IF EXISTS site_settings_pkey;
CREATE UNIQUE INDEX IF NOT EXISTS site_settings_tenant ON servitrine.site_settings (tenant_id, id);
CREATE UNIQUE INDEX IF NOT EXISTS customers_tenant_whatsapp ON servitrine.customers (tenant_id, whatsapp);

-- Cada loja tem sua própria linha de aparência.
CREATE OR REPLACE FUNCTION servitrine._tenant_defaults() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = servitrine, public AS $$
BEGIN
  INSERT INTO servitrine.site_settings (id, tenant_id) VALUES (1, NEW.id) ON CONFLICT (tenant_id, id) DO NOTHING;
  RETURN NEW;
END $$;
DROP TRIGGER IF EXISTS trg_servitrine_tenant_defaults ON loja.tenants;
CREATE TRIGGER trg_servitrine_tenant_defaults AFTER INSERT ON loja.tenants
  FOR EACH ROW EXECUTE FUNCTION servitrine._tenant_defaults();
INSERT INTO servitrine.site_settings (id, tenant_id) SELECT 1, id FROM loja.tenants ON CONFLICT (tenant_id, id) DO NOTHING;

-- Leitura anônima direta (vitrine): só a loja do slug informado.
DO $$
DECLARE p record;
BEGIN
  FOR p IN SELECT tablename, policyname FROM pg_policies WHERE schemaname = 'servitrine' AND policyname LIKE 'sunset_anon_%' LOOP
    EXECUTE format('DROP POLICY %I ON servitrine.%I', p.policyname, p.tablename);
  END LOOP;
END $$;
DROP POLICY IF EXISTS anon_tenant ON servitrine.site_settings;
CREATE POLICY anon_tenant ON servitrine.site_settings FOR SELECT TO anon, authenticated USING (tenant_id = servitrine.current_tenant());
DROP POLICY IF EXISTS anon_tenant ON servitrine.page_decorations;
CREATE POLICY anon_tenant ON servitrine.page_decorations FOR SELECT TO anon, authenticated USING (tenant_id = servitrine.current_tenant());
GRANT SELECT ON servitrine.site_settings, servitrine.page_decorations TO anon, authenticated;

-- Sessões são buscadas pelo token secreto; códigos de recuperação seguem o cliente.
ALTER TABLE servitrine.customer_password_resets ENABLE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS rpc_tenant ON servitrine.customer_password_resets;
CREATE POLICY rpc_tenant ON servitrine.customer_password_resets FOR ALL TO servitrine_rpc
  USING (customer_id IN (SELECT id FROM servitrine.customers)) WITH CHECK (customer_id IN (SELECT id FROM servitrine.customers));
ALTER TABLE servitrine.sessions ENABLE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS rpc_all ON servitrine.sessions;
CREATE POLICY rpc_all ON servitrine.sessions FOR ALL TO servitrine_rpc USING (true) WITH CHECK (true);

-- ───────── Acesso do papel das RPCs ─────────

GRANT USAGE ON SCHEMA servitrine, loja, public, extensions TO servitrine_rpc;
GRANT USAGE ON SCHEMA servitrine TO service_role;
GRANT CREATE ON SCHEMA servitrine TO servitrine_rpc;
GRANT SELECT, INSERT, UPDATE, DELETE ON ALL TABLES IN SCHEMA servitrine TO servitrine_rpc;
GRANT USAGE ON ALL SEQUENCES IN SCHEMA servitrine TO servitrine_rpc;

DO $$
DECLARE
  t text;
BEGIN
  FOREACH t IN ARRAY ARRAY['admins', 'categories', 'motoboys', 'order_items', 'orders', 'products', 'vendedores',
                           'shipping_settings', 'store_hours', 'store_status', 'customers'] LOOP
    EXECUTE format('GRANT SELECT, INSERT, UPDATE, DELETE ON loja.%I TO servitrine_rpc', t);
    EXECUTE format('ALTER TABLE loja.%I ENABLE ROW LEVEL SECURITY', t);
    EXECUTE format('DROP POLICY IF EXISTS rpc_tenant ON loja.%I', t);
    EXECUTE format('CREATE POLICY rpc_tenant ON loja.%I FOR ALL TO servitrine_rpc '
                   'USING (tenant_id = servitrine.current_tenant()) WITH CHECK (tenant_id = servitrine.current_tenant())', t);
  END LOOP;
END $$;
GRANT SELECT ON loja.tenants TO servitrine_rpc;
DROP POLICY IF EXISTS rpc_read ON loja.tenants;
CREATE POLICY rpc_read ON loja.tenants FOR SELECT TO servitrine_rpc USING (true);

-- ───────── Autenticação das RPCs fixa a loja ─────────

CREATE OR REPLACE FUNCTION servitrine._bind_tenant(p_token text) RETURNS void
LANGUAGE plpgsql SECURITY DEFINER SET search_path = servitrine, loja, public AS $$
DECLARE v text;
BEGIN
  SELECT tenant_id INTO v FROM loja.sessions WHERE token = p_token AND expires_at > now();
  IF v IS NULL THEN
    SELECT c.tenant_id INTO v FROM servitrine.sessions s JOIN servitrine.customers c ON c.id = s.subject_id
    WHERE s.token = p_token AND s.role = 'customer' AND s.expires_at > now();
  END IF;
  IF v IS NULL THEN
    RAISE EXCEPTION 'unauthorized';
  END IF;
  PERFORM set_config('app.tenant_id', v, true);
END $$;

CREATE OR REPLACE FUNCTION servitrine._bind_slug(p_slug text) RETURNS void
LANGUAGE plpgsql SECURITY DEFINER SET search_path = servitrine, loja, public AS $$
DECLARE v text;
BEGIN
  SELECT id INTO v FROM loja.tenants WHERE slug = p_slug;
  IF v IS NOT NULL THEN
    PERFORM set_config('app.tenant_id', v, true);
  END IF;
END $$;

CREATE OR REPLACE FUNCTION servitrine._require_role(p_token text, p_roles text[]) RETURNS TABLE (subject_id text, role text)
LANGUAGE plpgsql SECURITY DEFINER SET search_path = servitrine, public, extensions AS $$
#variable_conflict use_column
BEGIN
  IF NOT EXISTS (SELECT 1 FROM servitrine.sessions s WHERE s.token = p_token AND s.role = ANY (p_roles) AND s.expires_at > now()) THEN
    RAISE EXCEPTION 'unauthorized';
  END IF;
  PERFORM servitrine._bind_tenant(p_token);
  RETURN QUERY SELECT s.subject_id, s.role FROM servitrine.sessions s WHERE s.token = p_token;
END $$;

CREATE OR REPLACE FUNCTION servitrine._require_admin(p_token text) RETURNS text
LANGUAGE sql SECURITY DEFINER SET search_path = servitrine, public, extensions AS $$
  SELECT subject_id FROM servitrine._require_role(p_token, ARRAY['admin'])
$$;
CREATE OR REPLACE FUNCTION servitrine._require_motoboy(p_token text) RETURNS text
LANGUAGE sql SECURITY DEFINER SET search_path = servitrine, public, extensions AS $$
  SELECT subject_id FROM servitrine._require_role(p_token, ARRAY['motoboy'])
$$;
CREATE OR REPLACE FUNCTION servitrine._require_customer(p_token text) RETURNS text
LANGUAGE sql SECURITY DEFINER SET search_path = servitrine, public, extensions AS $$
  SELECT subject_id FROM servitrine._require_role(p_token, ARRAY['customer'])
$$;
DO $$
BEGIN
  -- Mantém a assinatura original (nomes das colunas de saída).
  EXECUTE (
    SELECT format(
      'CREATE OR REPLACE FUNCTION servitrine._require_admin_or_vendedor(p_token text) RETURNS %s '
      'LANGUAGE sql SECURITY DEFINER SET search_path = servitrine, public, extensions AS '
      '$f$ SELECT subject_id, role FROM servitrine._require_role(p_token, ARRAY[''admin'', ''vendedor'']) $f$',
      pg_get_function_result(oid))
    FROM pg_proc WHERE pronamespace = 'servitrine'::regnamespace AND proname = '_require_admin_or_vendedor');
END $$;

-- Upsert de decoração agora é por loja.
DO $$
DECLARE f record;
BEGIN
  FOR f IN SELECT oid FROM pg_proc WHERE pronamespace = 'servitrine'::regnamespace AND prosrc ILIKE '%ON CONFLICT (page_key)%' LOOP
    EXECUTE replace(pg_get_functiondef(f.oid), 'ON CONFLICT (page_key)', 'ON CONFLICT (tenant_id, page_key)');
  END LOOP;
END $$;

-- Funções que recebem o slug da vitrine fixam a loja por ele.
DO $$
DECLARE f record;
BEGIN
  FOR f IN SELECT p.oid FROM pg_proc p JOIN pg_language l ON l.oid = p.prolang
           WHERE p.pronamespace = 'servitrine'::regnamespace AND l.lanname = 'plpgsql'
             AND 'p_tenant_slug' = ANY (p.proargnames) AND p.prosrc NOT LIKE '%_bind_slug%' LOOP
    EXECUTE regexp_replace(pg_get_functiondef(f.oid), '\nBEGIN\s*\n', E'\nBEGIN\n  PERFORM servitrine._bind_slug(p_tenant_slug);\n');
  END LOOP;
END $$;

-- Remove as sobrecargas antigas (sem loja) que os patches substituíram.
DO $$
DECLARE f record;
BEGIN
  FOR f IN SELECT p.oid::regprocedure AS sig FROM pg_proc p
           WHERE p.pronamespace = 'servitrine'::regnamespace
             AND ((p.proname IN ('customer_register', 'customer_login', 'customer_verify_reset_code', 'customer_reset_password')
                   AND NOT ('p_tenant_slug' = ANY (p.proargnames)))
               OR (p.proname = '_create_customer_reset_code' AND NOT ('p_tenant_id' = ANY (p.proargnames)))) LOOP
    EXECUTE format('DROP FUNCTION %s', f.sig);
  END LOOP;
END $$;

-- ───────── Troca de dono ─────────
-- Ficam com `postgres`: os resolvedores de loja, as funções que o backend chama
-- com o tenant já resolvido e a consulta de pedido por id (link de capacidade).
DO $$
DECLARE f record;
BEGIN
  FOR f IN SELECT p.oid::regprocedure AS sig FROM pg_proc p
           WHERE p.pronamespace = 'servitrine'::regnamespace AND p.prokind = 'f'
             AND p.prorettype <> 'trigger'::regtype
             AND p.proname NOT IN ('current_tenant', '_bind_tenant', '_bind_slug', '_tenant_defaults',
                                   '_create_customer_login_code', '_create_customer_reset_code',
                                   'get_order', 'track_delivery_position',
                                   '_attempts_blocked', '_attempt_failed',
                                   -- falam com tabelas da plataforma
                                   'get_public_tenant_config', 'current_uid', 'set_my_layout_style', 'set_my_sale_prefs') LOOP
    EXECUTE format('ALTER FUNCTION %s OWNER TO servitrine_rpc', f.sig);
  END LOOP;
END $$;
GRANT EXECUTE ON FUNCTION servitrine.current_tenant() TO anon, authenticated, servitrine_rpc;
REVOKE EXECUTE ON FUNCTION servitrine._bind_tenant(text), servitrine._bind_slug(text) FROM PUBLIC, anon, authenticated;
GRANT EXECUTE ON FUNCTION servitrine._bind_tenant(text), servitrine._bind_slug(text) TO servitrine_rpc;
DO $$
DECLARE f record;
BEGIN
  FOR f IN SELECT p.oid::regprocedure AS sig FROM pg_proc p
           WHERE p.pronamespace = 'servitrine'::regnamespace AND p.proname IN ('_create_customer_login_code', '_create_customer_reset_code') LOOP
    EXECUTE format('REVOKE EXECUTE ON FUNCTION %s FROM PUBLIC, anon, authenticated', f.sig);
    EXECUTE format('GRANT EXECUTE ON FUNCTION %s TO service_role', f.sig);
  END LOOP;
END $$;

NOTIFY pgrst, 'reload schema';
