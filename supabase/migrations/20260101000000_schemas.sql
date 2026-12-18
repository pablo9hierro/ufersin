-- Precisa existir antes do PostgREST subir (ele expõe o schema `resolutoo`).
-- As tabelas vêm do kit em scripts/new-supabase e das migrations dos backends.
CREATE SCHEMA IF NOT EXISTS resolutoo;
CREATE SCHEMA IF NOT EXISTS loja;
GRANT USAGE ON SCHEMA resolutoo TO anon, authenticated, service_role;
