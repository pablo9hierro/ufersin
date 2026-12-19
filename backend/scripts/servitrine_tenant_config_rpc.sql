-- Run against the Servitrine Supabase project (schema servitrine).
-- Storefront reads layout_style via PostgREST:
--   POST /rest/v1/rpc/get_public_tenant_config
--   Headers: Accept-Profile / Content-Profile: servitrine

ALTER TABLE IF EXISTS servitrine.subscribers
  ADD COLUMN IF NOT EXISTS instagram text,
  ADD COLUMN IF NOT EXISTS endereco_numero text,
  ADD COLUMN IF NOT EXISTS facebook text,
  ADD COLUMN IF NOT EXISTS vende_mais_18 boolean NOT NULL DEFAULT false,
  ADD COLUMN IF NOT EXISTS apenas_retirada boolean NOT NULL DEFAULT false,
  ADD COLUMN IF NOT EXISTS pagamento_na_retirada boolean NOT NULL DEFAULT false,
  ADD COLUMN IF NOT EXISTS entrega_somente_pix boolean NOT NULL DEFAULT false,
  ADD COLUMN IF NOT EXISTS pagamento_manual boolean NOT NULL DEFAULT false,
  ADD COLUMN IF NOT EXISTS coleta_gratis boolean NOT NULL DEFAULT false,
  ADD COLUMN IF NOT EXISTS entrega_reparado_gratis boolean NOT NULL DEFAULT false,
  ADD COLUMN IF NOT EXISTS landing_hero_image_url text,
  ADD COLUMN IF NOT EXISTS landing_headline text,
  ADD COLUMN IF NOT EXISTS landing_sub text,
  ADD COLUMN IF NOT EXISTS landing_badge text,
  ADD COLUMN IF NOT EXISTS landing_highlights jsonb,
  ADD COLUMN IF NOT EXISTS landing_texts jsonb,
  ADD COLUMN IF NOT EXISTS oferece_servicos boolean NOT NULL DEFAULT false,
  ADD COLUMN IF NOT EXISTS precisa_tela_cozinha boolean NOT NULL DEFAULT false,
  ADD COLUMN IF NOT EXISTS tem_motoboy_proprio boolean NOT NULL DEFAULT false,
  ADD COLUMN IF NOT EXISTS precisa_vendedor boolean NOT NULL DEFAULT false,
  ADD COLUMN IF NOT EXISTS cart_fab_style text NOT NULL DEFAULT 'sacola',
  ADD COLUMN IF NOT EXISTS cart_fab_animate boolean NOT NULL DEFAULT false,
  ADD COLUMN IF NOT EXISTS atende_domicilio boolean NOT NULL DEFAULT false;

CREATE OR REPLACE FUNCTION servitrine.get_public_tenant_config(p_slug text)
RETURNS json
LANGUAGE sql
STABLE
SECURITY DEFINER
SET search_path = servitrine, public
AS $$
  SELECT json_build_object(
    'slug', slug,
    'loja_nome', loja_nome,
    'plano', plan_code,
    'vender_externamente', vender_externamente,
    'whatsapp_habilitado', whatsapp_habilitado,
    'whatsapp', regexp_replace(coalesce(whatsapp, ''), '[^0-9]', '', 'g'),
    'forma_pagamento', forma_pagamento,
    'plataforma_pagamento', plataforma_pagamento,
    'plataforma_oauth', coalesce(plataforma_credenciais->>'source' = 'oauth', false),
    'layout_style', coalesce(nullif(layout_style, ''), 'ufersin'),
    'vertical', coalesce(nullif(vertical, ''), 'ecommerce'),
    'cor_principal', cor_principal,
    'instagram', instagram,
    'facebook', facebook,
    'endereco', endereco,
    'endereco_numero', endereco_numero,
    'vende_mais_18', coalesce(vende_mais_18, false),
    'apenas_retirada', coalesce(apenas_retirada, false),
    -- Loja de retirada não tem deslocamento pra ser cortesia — mesma
    -- normalização do endpoint Rust, pra dado legado inconsistente nunca
    -- fazer a vitrine oferecer coleta/entrega numa loja sem deslocamento.
    'coleta_gratis', NOT coalesce(apenas_retirada, false) AND coalesce(coleta_gratis, false),
    'entrega_reparado_gratis', NOT coalesce(apenas_retirada, false) AND coalesce(entrega_reparado_gratis, false),
    'pagamento_na_retirada', coalesce(pagamento_na_retirada, false),
    'entrega_somente_pix', coalesce(entrega_somente_pix, false),
    'pagamento_manual', coalesce(pagamento_manual, false),
    'landing_hero_image_url', landing_hero_image_url,
    'logo_url', logo_url,
    'landing_headline', landing_headline,
    'landing_sub', landing_sub,
    'landing_badge', landing_badge,
    'landing_highlights', coalesce(landing_highlights, 'null'::jsonb),
    'landing_texts', coalesce(landing_texts, '{}'::jsonb),
    'oferece_servicos', coalesce(oferece_servicos, false),
    'precisa_tela_cozinha', coalesce(precisa_tela_cozinha, false),
    'tem_motoboy_proprio', coalesce(tem_motoboy_proprio, false),
    'precisa_vendedor', coalesce(precisa_vendedor, false),
    'cart_fab_style', coalesce(nullif(cart_fab_style, ''), 'sacola'),
    'cart_fab_animate', coalesce(cart_fab_animate, false),
    -- Só faz sentido atender a domicílio pra quem oferece serviço.
    'atende_domicilio', coalesce(oferece_servicos, false) AND coalesce(atende_domicilio, false)
  )
  FROM servitrine.subscribers
  WHERE lower(slug) = lower(p_slug)
    AND status = 'ativo'
  LIMIT 1;
$$;

-- Espelha auth.uid() sem depender de USAGE na schema `auth` -- o dono das
-- funções SECURITY DEFINER abaixo (servitrine_svc) não tem esse privilégio
-- (não é dono/superuser do projeto Supabase, GRANT USAGE ON SCHEMA auth
-- falha "permission denied for schema auth"). auth.uid() é só isso por
-- baixo dos panos: lê o claim "sub" do JWT decodificado pelo PostgREST.
CREATE OR REPLACE FUNCTION servitrine.current_uid()
RETURNS uuid
LANGUAGE sql
STABLE
AS $$
  SELECT nullif(current_setting('request.jwt.claims', true)::json->>'sub', '')::uuid
$$;

CREATE OR REPLACE FUNCTION servitrine.set_my_layout_style(p_style text)
RETURNS json
LANGUAGE plpgsql
SECURITY DEFINER
SET search_path = servitrine, public
AS $$
DECLARE
  v_slug text;
  v_style text;
BEGIN
  IF servitrine.current_uid() IS NULL THEN
    RAISE EXCEPTION 'não autenticado';
  END IF;
  IF p_style IS NULL OR p_style NOT IN ('ufersin', 'burgerbite', 'burgerhouse', 'editorial') THEN
    RAISE EXCEPTION 'layout_style inválido';
  END IF;
  UPDATE servitrine.subscribers
  SET layout_style = p_style, updated_at = now()
  WHERE id = servitrine.current_uid()::text
  RETURNING slug, layout_style INTO v_slug, v_style;
  IF NOT FOUND THEN
    RAISE EXCEPTION 'assinante não encontrado';
  END IF;
  RETURN json_build_object('slug', v_slug, 'layout_style', v_style, 'updated', true);
END;
$$;

CREATE OR REPLACE FUNCTION servitrine.set_my_sale_prefs(
  p_apenas_retirada boolean DEFAULT NULL,
  p_vende_mais_18 boolean DEFAULT NULL,
  p_vender_externamente boolean DEFAULT NULL,
  p_pagamento_na_retirada boolean DEFAULT NULL,
  p_entrega_somente_pix boolean DEFAULT NULL,
  p_pagamento_manual boolean DEFAULT NULL,
  p_coleta_gratis boolean DEFAULT NULL,
  p_entrega_reparado_gratis boolean DEFAULT NULL,
  p_atende_domicilio boolean DEFAULT NULL
)
RETURNS json
LANGUAGE plpgsql
SECURITY DEFINER
SET search_path = servitrine, public
AS $$
DECLARE
  v_slug text;
  v_apenas boolean;
  v_mais18 boolean;
  v_ext boolean;
  v_pag_ret boolean;
  v_ent_pix boolean;
  v_pag_man boolean;
  v_coleta_gratis boolean;
  v_entrega_gratis boolean;
  v_domicilio boolean;
BEGIN
  IF servitrine.current_uid() IS NULL THEN
    RAISE EXCEPTION 'não autenticado';
  END IF;
  UPDATE servitrine.subscribers
  SET
    apenas_retirada = COALESCE(p_apenas_retirada, apenas_retirada),
    vende_mais_18 = COALESCE(p_vende_mais_18, vende_mais_18),
    vender_externamente = COALESCE(p_vender_externamente, vender_externamente),
    pagamento_na_retirada = COALESCE(p_pagamento_na_retirada, pagamento_na_retirada),
    entrega_somente_pix = COALESCE(p_entrega_somente_pix, entrega_somente_pix),
    pagamento_manual = COALESCE(p_pagamento_manual, pagamento_manual),
    -- Marcar "apenas retirada" aqui zera as cortesias de deslocamento (não
    -- há deslocamento pra ser cortesia) — mesma regra do PATCH em Rust.
    coleta_gratis = CASE WHEN COALESCE(p_apenas_retirada, apenas_retirada)
      THEN false ELSE COALESCE(p_coleta_gratis, coleta_gratis) END,
    entrega_reparado_gratis = CASE WHEN COALESCE(p_apenas_retirada, apenas_retirada)
      THEN false ELSE COALESCE(p_entrega_reparado_gratis, entrega_reparado_gratis) END,
    atende_domicilio = COALESCE(p_atende_domicilio, atende_domicilio),
    updated_at = now()
  WHERE id = servitrine.current_uid()::text
  RETURNING slug, apenas_retirada, vende_mais_18, vender_externamente, pagamento_na_retirada,
            entrega_somente_pix, pagamento_manual, coleta_gratis, entrega_reparado_gratis, atende_domicilio
    INTO v_slug, v_apenas, v_mais18, v_ext, v_pag_ret, v_ent_pix, v_pag_man,
         v_coleta_gratis, v_entrega_gratis, v_domicilio;
  IF NOT FOUND THEN
    RAISE EXCEPTION 'assinante não encontrado';
  END IF;
  -- slug may still be NULL mid-onboarding; prefs are stored on the subscriber row anyway.
  RETURN json_build_object(
    'slug', v_slug,
    'apenas_retirada', v_apenas,
    'vende_mais_18', v_mais18,
    'vender_externamente', v_ext,
    'pagamento_na_retirada', v_pag_ret,
    'entrega_somente_pix', v_ent_pix,
    'pagamento_manual', v_pag_man,
    'coleta_gratis', v_coleta_gratis,
    'entrega_reparado_gratis', v_entrega_gratis,
    'atende_domicilio', v_domicilio,
    'updated', true
  );
END;
$$;

GRANT USAGE ON SCHEMA servitrine TO anon, authenticated, service_role;
GRANT EXECUTE ON FUNCTION servitrine.current_uid() TO anon, authenticated, service_role;
GRANT EXECUTE ON FUNCTION servitrine.get_public_tenant_config(text) TO anon, authenticated, service_role;
GRANT EXECUTE ON FUNCTION servitrine.set_my_layout_style(text) TO authenticated, service_role;
-- Drop prior overloads, then grant current signature.
DROP FUNCTION IF EXISTS servitrine.set_my_sale_prefs(boolean, boolean, boolean);
DROP FUNCTION IF EXISTS servitrine.set_my_sale_prefs(boolean, boolean, boolean, boolean);
DROP FUNCTION IF EXISTS servitrine.set_my_sale_prefs(boolean, boolean, boolean, boolean, boolean);
DROP FUNCTION IF EXISTS servitrine.set_my_sale_prefs(boolean, boolean, boolean, boolean, boolean, boolean);
DROP FUNCTION IF EXISTS servitrine.set_my_sale_prefs(boolean, boolean, boolean, boolean, boolean, boolean, boolean);
DROP FUNCTION IF EXISTS servitrine.set_my_sale_prefs(boolean, boolean, boolean, boolean, boolean, boolean, boolean, boolean);
GRANT EXECUTE ON FUNCTION servitrine.set_my_sale_prefs(boolean, boolean, boolean, boolean, boolean, boolean, boolean, boolean, boolean) TO authenticated, service_role;
