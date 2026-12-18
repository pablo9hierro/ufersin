-- As lojas demo são semeadas só no motor; sem a conta correspondente na
-- plataforma a vitrine responde 404 e o painel diz "loja offline". Local apenas.
INSERT INTO servitrine.subscribers
  (id, loja_nome, responsavel_nome, whatsapp, email, plan_code, status, onboarding_status, tenant_id, slug,
   vertical, layout_style, forma_pagamento, plataforma_pagamento, plataforma_credenciais, endereco,
   oferece_servicos, tem_motoboy_proprio, vender_externamente, whatsapp_habilitado)
SELECT 'local-' || t.slug, t.name, 'Demonstração', '5583999990000', t.slug || '@demo.servitrine.local',
  CASE t.slug WHEN 'demo-eletronica' THEN 'eletronica' ELSE 'premium' END, 'ativo', 'provisionado', t.id, t.slug,
  CASE t.slug WHEN 'demo-eletronica' THEN 'eletronicos' ELSE 'ecommerce' END, 'ufersin',
  'plataforma', 'mercado_pago',
  jsonb_build_object('token', 'TEST-SIMULADO-' || md5(t.id) || md5(t.slug), 'source', 'oauth', 'simulated', true),
  'João Pessoa - PB', true, t.slug = 'servitrine-demo', true, false
FROM loja.tenants t
WHERE t.slug IN ('servitrine-demo', 'demo-ecommerce', 'demo-eletronica')
ON CONFLICT (id) DO NOTHING;

UPDATE loja.tenants t SET forma_pagamento = 'plataforma', plataforma_pagamento = 'mercado_pago',
  plataforma_credenciais = s.plataforma_credenciais, onboarding_hours_done = true
FROM servitrine.subscribers s WHERE s.tenant_id = t.id AND s.id LIKE 'local-%';

INSERT INTO loja.store_hours (tenant_id, day_of_week, is_open, intervals)
SELECT t.id, d, true, '[{"opens_at":"00:00","closes_at":"24:00"}]'::jsonb
FROM loja.tenants t CROSS JOIN generate_series(0, 6) d
WHERE t.slug = 'servitrine-demo'
ON CONFLICT DO NOTHING;

INSERT INTO loja.store_status (tenant_id, manually_closed)
SELECT id, false FROM loja.tenants WHERE slug = 'servitrine-demo' ON CONFLICT DO NOTHING;
