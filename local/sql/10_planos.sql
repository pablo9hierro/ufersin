-- Catálogo de planos do ambiente local (nomes, preços e textos de
-- frontend/src/lib/plans.ts). Editáveis no Super Admin; nunca sobrescreve.
-- A landing continua decidindo quais cartões mostra.
INSERT INTO servitrine.platform_plans (code, name, price_monthly, tagline, features, highlight, active, sort_order, vertical) VALUES
 ('starter', 'Starter', 29.9, 'Plano antigo (desativado)', '[]', false, false, 90, 'ecommerce'),
 ('essential', 'Essential', 60, 'Plano antigo (desativado)', '[]', false, false, 91, 'ecommerce'),
 ('management', 'Management', 250, 'Plano antigo (desativado)', '[]', false, false, 92, 'ecommerce'),
 ('premium', 'Servitrine', 97, 'Loja online completa, do catálogo à entrega', '["Catálogo de produto e serviço","Checkout com Pix e Mercado Pago Point","Nota fiscal automática","PDV com comandas e estoque","Funcionários e motoboys","Assistente de IA no WhatsApp","CRM, cupons e campanhas","Relatórios"]', true, true, 0, 'ecommerce'),
 ('eletronica', 'Assistência técnica', 97, 'Pra assistência técnica de celulares e eletrônicos', '["Ordem de serviço","Diagnóstico e orçamento","Catálogo de serviços com ficha técnica","Estoque de peças com garantia","Agenda de coleta e entrega","PDV com comandas","Pix e Mercado Pago Point","Nota fiscal automática","Assistente de IA no WhatsApp"]', false, true, 1, 'eletronicos')
ON CONFLICT (code) DO NOTHING;
