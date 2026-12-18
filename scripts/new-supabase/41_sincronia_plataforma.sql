-- 41_sincronia_plataforma.sql -- dados que as RPCs da vitrine leem em loja.* mas
-- que só são editados na plataforma. Idempotente.

-- "Loja vende para maiores de 18": create_order/customer_register exigem a coluna.
ALTER TABLE loja.tenants ADD COLUMN IF NOT EXISTS vende_mais_18 boolean NOT NULL DEFAULT false;

CREATE OR REPLACE FUNCTION servitrine._sync_vende_mais_18() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = servitrine, loja, public AS $$
BEGIN
  IF NEW.tenant_id IS NOT NULL THEN
    UPDATE loja.tenants SET vende_mais_18 = COALESCE(NEW.vende_mais_18, false) WHERE id = NEW.tenant_id;
  END IF;
  RETURN NEW;
END $$;
DROP TRIGGER IF EXISTS trg_sync_vende_mais_18 ON servitrine.subscribers;
CREATE TRIGGER trg_sync_vende_mais_18 AFTER INSERT OR UPDATE OF vende_mais_18, tenant_id ON servitrine.subscribers
  FOR EACH ROW EXECUTE FUNCTION servitrine._sync_vende_mais_18();
UPDATE loja.tenants t SET vende_mais_18 = COALESCE(s.vende_mais_18, false) FROM servitrine.subscribers s WHERE s.tenant_id = t.id;

-- Gatilhos rodam como o dono das tabelas, nunca como o papel restrito das RPCs.
ALTER FUNCTION servitrine._sync_vende_mais_18() OWNER TO postgres;

NOTIFY pgrst, 'reload schema';
