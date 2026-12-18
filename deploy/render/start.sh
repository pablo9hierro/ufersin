#!/bin/sh
# Sobe os 2 backends + Caddy. Se qualquer um cair, o container sai e o Render reinicia.
# Variáveis por backend usam prefixo: U_*  (backend) e E_* (ecommerce), copiadas p/ o nome real.
set -e
run_with_prefix() { # $1=PREFIX $2=bin $3=port
  (
    for v in $(env | grep "^$1" | cut -d= -f1); do
      name="${v#$1}"; eval "export $name=\"\$$v\""
    done
    PORT="$3" exec "$2"
  ) &
}
run_with_prefix U_ ufersin_backend 8081
run_with_prefix E_ sonset_backend 8082
caddy run --config /etc/caddy/Caddyfile --adapter caddyfile &
wait -n
exit 1
