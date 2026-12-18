-- Precisa existir antes do PostgREST subir (ele expõe o schema `servitrine`).
-- As tabelas vêm do kit em scripts/new-supabase e das migrations dos backends.
CREATE SCHEMA IF NOT EXISTS servitrine;
CREATE SCHEMA IF NOT EXISTS loja;
GRANT USAGE ON SCHEMA servitrine TO anon, authenticated, service_role;
