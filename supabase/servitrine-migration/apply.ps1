# Aplica a migracao no projeto Supabase servitrine (migkkrwzykpzrakbfij).
# Uso (PowerShell):
#   $env:SERVITRINE_DATABASE_URL = "postgresql://postgres.migkkrwzykpzrakbfij:[SENHA]@aws-0-sa-east-1.pooler.supabase.com:5432/postgres?sslmode=require"
#   ./supabase/servitrine-migration/apply.ps1
#
# Connection string:
#   Supabase → servitrine → Project Settings → Database → Connection string
#   Mode: Session (pooler). Nao use a conexao direta IPv6-only.

$ErrorActionPreference = "Stop"

if (-not $env:SERVITRINE_DATABASE_URL) {
  Write-Error "Defina SERVITRINE_DATABASE_URL com a connection string do Session Pooler."
  exit 1
}

$dir = Split-Path -Parent $MyInvocation.MyCommand.Path
$files = @(
  "0000_move_public_to_jubilados.sql",
  "0001_bootstrap_servitrine_schema.sql",
  "0002_rodoletas_subscribers.sql"
)

foreach ($f in $files) {
  $path = Join-Path $dir $f
  Write-Host "→ Applying $f ..."
  Get-Content -Raw -Path $path | docker run --rm -i postgres:16 `
    psql $env:SERVITRINE_DATABASE_URL -v ON_ERROR_STOP=1 -f -
  if ($LASTEXITCODE -ne 0) {
    Write-Error "Falhou em $f (exit $LASTEXITCODE)"
    exit $LASTEXITCODE
  }
  Write-Host "✓ $f"
}

Write-Host ""
Write-Host "Migracao OK. Configure Data API conforme as instrucoes no chat."
