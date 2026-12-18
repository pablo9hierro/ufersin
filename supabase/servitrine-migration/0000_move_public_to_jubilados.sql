-- =====================================================================
-- Isola o app Jubilados NF-e (já existente neste projeto Supabase) no
-- schema `jubilados`, fora do schema `servitrine` (motor Ufersin).
-- Projeto: servitrine / migkkrwzykpzrakbfij
--
-- Rode ANTES do 0001_bootstrap_servitrine_schema.sql.
-- Não mexe em auth/storage/realtime/extensions — só objetos em `public`
-- que pertencem ao app NF-e.
-- =====================================================================

CREATE SCHEMA IF NOT EXISTS jubilados;

-- Move tabelas de public → jubilados (exceto tabelas de sistema do
-- PostgREST/Supabase que eventualmente residam em public — filtramos
-- pelos nomes internos comuns).
DO $$
DECLARE
  r record;
BEGIN
  FOR r IN
    SELECT c.relname AS name
    FROM pg_class c
    JOIN pg_namespace n ON n.oid = c.relnamespace
    WHERE n.nspname = 'public'
      AND c.relkind = 'r'  -- ordinary tables
      AND c.relname NOT IN ('schema_migrations')
  LOOP
    EXECUTE format('ALTER TABLE public.%I SET SCHEMA jubilados', r.name);
    RAISE NOTICE 'moved table public.% → jubilados.%', r.name, r.name;
  END LOOP;
END $$;

-- Views
DO $$
DECLARE
  r record;
BEGIN
  FOR r IN
    SELECT c.relname AS name
    FROM pg_class c
    JOIN pg_namespace n ON n.oid = c.relnamespace
    WHERE n.nspname = 'public' AND c.relkind = 'v'
  LOOP
    EXECUTE format('ALTER VIEW public.%I SET SCHEMA jubilados', r.name);
    RAISE NOTICE 'moved view public.% → jubilados.%', r.name, r.name;
  END LOOP;
END $$;

-- Sequences órfãs (as serial/identity costumam seguir a tabela; isto
-- pega sequences soltas ainda em public)
DO $$
DECLARE
  r record;
BEGIN
  FOR r IN
    SELECT c.relname AS name
    FROM pg_class c
    JOIN pg_namespace n ON n.oid = c.relnamespace
    WHERE n.nspname = 'public' AND c.relkind = 'S'
  LOOP
    EXECUTE format('ALTER SEQUENCE public.%I SET SCHEMA jubilados', r.name);
    RAISE NOTICE 'moved sequence public.% → jubilados.%', r.name, r.name;
  END LOOP;
END $$;

-- Funções em public (exceto as do PostgREST/extensões comuns)
DO $$
DECLARE
  r record;
BEGIN
  FOR r IN
    SELECT p.proname AS name,
           pg_get_function_identity_arguments(p.oid) AS args
    FROM pg_proc p
    JOIN pg_namespace n ON n.oid = p.pronamespace
    WHERE n.nspname = 'public'
      AND p.proname NOT IN ('graphql', 'graphql_public')
  LOOP
    BEGIN
      EXECUTE format('ALTER FUNCTION public.%I(%s) SET SCHEMA jubilados', r.name, r.args);
      RAISE NOTICE 'moved function public.%(%) → jubilados', r.name, r.args;
    EXCEPTION WHEN OTHERS THEN
      RAISE NOTICE 'skip function public.%(%): %', r.name, r.args, SQLERRM;
    END;
  END LOOP;
END $$;

GRANT USAGE ON SCHEMA jubilados TO anon, authenticated, service_role;
GRANT ALL ON ALL TABLES IN SCHEMA jubilados TO service_role;
GRANT ALL ON ALL SEQUENCES IN SCHEMA jubilados TO service_role;
GRANT ALL ON ALL FUNCTIONS IN SCHEMA jubilados TO service_role;
-- Ajuste fino de SELECT/INSERT por role fica a cargo do app Jubilados
-- (RLS/policies dele). Aqui só garantimos que o schema existe e está
-- endereçável pela Data API depois de expô-lo no dashboard.

NOTIFY pgrst, 'reload schema';
