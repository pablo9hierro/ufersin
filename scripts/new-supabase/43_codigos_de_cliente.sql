-- 43_codigos_de_cliente.sql -- alinha os códigos ao que as telas pedem e limita
-- tentativas. Roda ao fim da fase "tenant".
--   login por WhatsApp: código de 4 dígitos (CustomerAuthModal / uiux*)
--   recuperação: código de 3 dígitos + senha nova de 6 dígitos (RecuperarSenha)

DO $$
DECLARE
  f record;
  def text;
BEGIN
  FOR f IN SELECT oid, proname FROM pg_proc WHERE pronamespace = 'servitrine'::regnamespace
           AND proname IN ('_create_customer_login_code', 'customer_reset_password') LOOP
    def := pg_get_functiondef(f.oid);
    IF f.proname = '_create_customer_login_code' THEN
      def := replace(def, 'random() * 1000000)::int::text, 6,', 'random() * 10000)::int::text, 4,');
    ELSE
      def := replace(replace(def, '^[0-9]{4}$', '^[0-9]{6}$'), 'exactly 4 digits', 'exactly 6 digits');
    END IF;
    EXECUTE def;
  END LOOP;
END $$;

-- Códigos curtos sem limite seriam adivinháveis por força bruta: 5 erros em 10
-- minutos bloqueiam aquele WhatsApp naquela loja.
CREATE TABLE IF NOT EXISTS servitrine._auth_attempts (
  key text NOT NULL,
  at timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS _auth_attempts_key ON servitrine._auth_attempts (key, at);
ALTER TABLE servitrine._auth_attempts ENABLE ROW LEVEL SECURITY;

-- Devolve a mensagem quando bloqueado; NULL quando pode tentar.
CREATE OR REPLACE FUNCTION servitrine._attempts_blocked(p_key text) RETURNS jsonb
LANGUAGE plpgsql SECURITY DEFINER SET search_path = servitrine, public AS $$
BEGIN
  DELETE FROM servitrine._auth_attempts WHERE at < now() - interval '1 day';
  IF (SELECT count(*) FROM servitrine._auth_attempts WHERE key = p_key AND at > now() - interval '10 minutes') >= 5 THEN
    PERFORM set_config('response.status', '429', true);
    RETURN jsonb_build_object('message', 'muitas tentativas — aguarde 10 minutos e peça um novo código');
  END IF;
  RETURN NULL;
END $$;

-- Registra o erro SEM abortar a transação (um RAISE desfaria o próprio registro).
CREATE OR REPLACE FUNCTION servitrine._attempt_failed(p_key text, p_message text) RETURNS jsonb
LANGUAGE plpgsql SECURITY DEFINER SET search_path = servitrine, public AS $$
BEGIN
  INSERT INTO servitrine._auth_attempts (key) VALUES (p_key);
  PERFORM set_config('response.status', '400', true);
  RETURN jsonb_build_object('message', p_message, 'code', 'P0001');
END $$;

ALTER FUNCTION servitrine.customer_verify_login_code(text, text, text) RENAME TO _inner_verify_login_code;
ALTER FUNCTION servitrine.customer_verify_reset_code(text, text, text) RENAME TO _inner_verify_reset_code;
ALTER FUNCTION servitrine.customer_reset_password(text, text, text, text) RENAME TO _inner_reset_password;

CREATE FUNCTION servitrine.customer_verify_login_code(p_whatsapp text, p_code text, p_tenant_slug text) RETURNS jsonb
LANGUAGE plpgsql SECURITY DEFINER SET search_path = servitrine, public, extensions AS $$
DECLARE
  k text := p_tenant_slug || '|' || right(regexp_replace(p_whatsapp, '\D', '', 'g'), 8);
  blocked jsonb := servitrine._attempts_blocked(k);
  result jsonb;
BEGIN
  IF blocked IS NOT NULL THEN RETURN blocked; END IF;
  BEGIN
    SELECT to_jsonb(servitrine._inner_verify_login_code(p_whatsapp, p_code, p_tenant_slug)) INTO result;
    RETURN result;
  EXCEPTION WHEN raise_exception THEN
    RETURN servitrine._attempt_failed(k, SQLERRM);
  END;
END $$;

CREATE FUNCTION servitrine.customer_verify_reset_code(p_whatsapp text, p_code text, p_tenant_slug text) RETURNS jsonb
LANGUAGE plpgsql SECURITY DEFINER SET search_path = servitrine, public, extensions AS $$
DECLARE
  k text := p_tenant_slug || '|' || right(regexp_replace(p_whatsapp, '\D', '', 'g'), 8);
  blocked jsonb := servitrine._attempts_blocked(k);
BEGIN
  IF blocked IS NOT NULL THEN RETURN blocked; END IF;
  BEGIN
    PERFORM servitrine._inner_verify_reset_code(p_whatsapp, p_code, p_tenant_slug);
    RETURN NULL;
  EXCEPTION WHEN raise_exception THEN
    RETURN servitrine._attempt_failed(k, SQLERRM);
  END;
END $$;

CREATE FUNCTION servitrine.customer_reset_password(p_whatsapp text, p_code text, p_new_password text, p_tenant_slug text) RETURNS jsonb
LANGUAGE plpgsql SECURITY DEFINER SET search_path = servitrine, public, extensions AS $$
DECLARE
  k text := p_tenant_slug || '|' || right(regexp_replace(p_whatsapp, '\D', '', 'g'), 8);
  blocked jsonb := servitrine._attempts_blocked(k);
BEGIN
  IF blocked IS NOT NULL THEN RETURN blocked; END IF;
  BEGIN
    PERFORM servitrine._inner_reset_password(p_whatsapp, p_code, p_new_password, p_tenant_slug);
    RETURN NULL;
  EXCEPTION WHEN raise_exception THEN
    RETURN servitrine._attempt_failed(k, SQLERRM);
  END;
END $$;

-- As internas não são chamáveis pelo navegador.
REVOKE EXECUTE ON FUNCTION servitrine._inner_verify_login_code(text, text, text),
  servitrine._inner_verify_reset_code(text, text, text), servitrine._inner_reset_password(text, text, text, text),
  servitrine._attempts_blocked(text), servitrine._attempt_failed(text, text) FROM PUBLIC, anon, authenticated;
GRANT EXECUTE ON FUNCTION servitrine._inner_verify_login_code(text, text, text),
  servitrine._inner_verify_reset_code(text, text, text), servitrine._inner_reset_password(text, text, text, text),
  servitrine._attempts_blocked(text), servitrine._attempt_failed(text, text) TO servitrine_rpc;

ALTER FUNCTION servitrine.customer_verify_login_code(text, text, text) OWNER TO servitrine_rpc;
ALTER FUNCTION servitrine.customer_verify_reset_code(text, text, text) OWNER TO servitrine_rpc;
ALTER FUNCTION servitrine.customer_reset_password(text, text, text, text) OWNER TO servitrine_rpc;
GRANT EXECUTE ON FUNCTION servitrine.customer_verify_login_code(text, text, text),
  servitrine.customer_verify_reset_code(text, text, text), servitrine.customer_reset_password(text, text, text, text) TO anon, authenticated;

NOTIFY pgrst, 'reload schema';
