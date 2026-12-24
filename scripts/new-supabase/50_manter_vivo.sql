-- 50_manter_vivo.sql -- evita a pausa do plano grátis do Supabase (7 dias sem uso).
--
-- servitrine.manter_vivo() faz uma escrita REAL no banco e a desfaz na mesma
-- chamada: insere uma linha e apaga em seguida. O saldo é zero dados, mas o
-- Postgres registra a atividade. Quem chama: o Worker `servitrine-keepalive`
-- (deploy/keepalive), a cada 10 minutos, pela API REST com a chave pública.
-- Idempotente.

CREATE TABLE IF NOT EXISTS servitrine._manter_vivo (
  id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
  em timestamptz NOT NULL DEFAULT now()
);
-- Sem política nenhuma: ninguém lê nem escreve direto; só a função abaixo.
ALTER TABLE servitrine._manter_vivo ENABLE ROW LEVEL SECURITY;
REVOKE ALL ON servitrine._manter_vivo FROM PUBLIC, anon, authenticated;

CREATE OR REPLACE FUNCTION servitrine.manter_vivo() RETURNS jsonb
LANGUAGE plpgsql SECURITY DEFINER SET search_path = servitrine, public AS $$
DECLARE
  v_id bigint;
BEGIN
  INSERT INTO servitrine._manter_vivo DEFAULT VALUES RETURNING id INTO v_id;
  DELETE FROM servitrine._manter_vivo WHERE id = v_id;
  -- Se uma chamada anterior morreu no meio, não deixa lixo.
  DELETE FROM servitrine._manter_vivo WHERE em < now() - interval '1 hour';
  RETURN jsonb_build_object('ok', true, 'escreveu_e_desfez', v_id, 'em', now());
END $$;

REVOKE ALL ON FUNCTION servitrine.manter_vivo() FROM PUBLIC;
GRANT EXECUTE ON FUNCTION servitrine.manter_vivo() TO anon, authenticated, service_role;

NOTIFY pgrst, 'reload schema';
