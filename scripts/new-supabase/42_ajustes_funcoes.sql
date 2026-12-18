-- 42_ajustes_funcoes.sql -- correções pontuais em funções legadas, aplicadas sobre
-- a definição atual (falha alto se o trecho esperado não existir). Idempotente.

CREATE OR REPLACE FUNCTION servitrine._patch_function(p_name text, p_marker text, p_old text, p_new text)
RETURNS void LANGUAGE plpgsql AS $$
DECLARE
  f record;
  def text;
  found boolean := false;
BEGIN
  FOR f IN SELECT oid FROM pg_proc WHERE pronamespace = 'servitrine'::regnamespace AND proname = p_name LOOP
    def := pg_get_functiondef(f.oid);
    IF position(p_marker IN def) > 0 THEN
      found := true;
    ELSIF position(p_old IN def) > 0 THEN
      EXECUTE replace(def, p_old, p_new);
      found := true;
    END IF;
  END LOOP;
  IF NOT found THEN
    RAISE EXCEPTION 'trecho não encontrado em servitrine.%', p_name;
  END IF;
END $$;

-- CRM: os clientes reais (quem comprou) estão em loja.customers; a conta de
-- login (servitrine.customers) só complementa com aniversário.
SELECT servitrine._patch_function('admin_crm_customers', 'FROM loja.customers l',
  'FROM servitrine.customers c',
  'FROM (SELECT l.id, l.name, l.whatsapp, a.birthdate FROM loja.customers l LEFT JOIN servitrine.customers a ON a.whatsapp = l.whatsapp AND a.tenant_id = l.tenant_id WHERE l.tenant_id = servitrine.current_tenant()) c');
GRANT SELECT ON loja.customers TO servitrine_rpc;

-- Loja sem localização definida (0,0) não pode calcular frete de meio planeta.
SELECT servitrine._patch_function('create_order', 'defina a localização da loja',
  'v_km := servitrine._distance_km(v_settings.store_lat',
  'IF v_settings.store_lat = 0 AND v_settings.store_lng = 0 THEN RAISE EXCEPTION ''a loja ainda não configurou entregas (defina a localização da loja em Frete)''; END IF;
    v_km := servitrine._distance_km(v_settings.store_lat');
SELECT servitrine._patch_function('estimate_shipping', 'defina a localização da loja',
  'v_km := servitrine._distance_km(v_settings.store_lat',
  'IF v_settings.store_lat = 0 AND v_settings.store_lng = 0 THEN RAISE EXCEPTION ''a loja ainda não configurou entregas (defina a localização da loja em Frete)''; END IF;
  v_km := servitrine._distance_km(v_settings.store_lat');

-- Histórico de cupons do cliente: o pedido precisa lembrar o cupom usado.
SELECT servitrine._patch_function('create_order', 'SET coupon_code = v_coupon_code',
  'RETURN jsonb_build_object(''id'', v_order_id',
  'UPDATE loja.orders SET coupon_code = v_coupon_code, shipping_discount = v_shipping_discount, promotion_id = p_promotion_id WHERE id = v_order_id;

  RETURN jsonb_build_object(''id'', v_order_id');

-- Série do financeiro: `date - bigint` não existe no Postgres (quebrava Relatórios).
SELECT servitrine._patch_function('admin_financeiro_timeseries', 'v_days integer :=', 'v_days bigint :=', 'v_days integer :=');

DROP FUNCTION servitrine._patch_function(text, text, text, text);

NOTIFY pgrst, 'reload schema';
