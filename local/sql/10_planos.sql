-- Catálogo de planos do ambiente local (nomes, preços e textos de
-- frontend/src/lib/plans.ts). Editáveis no Super Admin; nunca sobrescreve.
-- A landing continua decidindo quais cartões mostra.
INSERT INTO servitrine.platform_plans (code, name, price_monthly, tagline, features, highlight, active, sort_order, vertical) VALUES
 ('starter', 'Starter', 29.9, 'Pra testar a loja online sem compromisso', '["Catálogo de produto e serviço","Checkout","Pix e Mercado Pago Point","Pedidos"]', false, true, 0, 'ecommerce'),
 ('essential', 'Essential', 60, 'Pra começar a vender online', '["Catálogo de produto e serviço","Catálogo de serviços com ficha técnica","Checkout","Pix e Mercado Pago Point","Nota fiscal automática","PDV com comandas e estoque","Assistente de IA no WhatsApp","Pedidos"]', false, true, 1, 'ecommerce'),
 ('management', 'Management', 250, 'Pra quem já tem equipe e entrega', '["Tudo do Essential","Funcionários","Motoboy","Banner promocional","Comissões"]', true, true, 2, 'ecommerce'),
 ('premium', 'Premium', 350, 'Pra escalar com CRM e campanhas', '["Tudo do Management","Mercado Pago Point","CRM completo","Segmentações","Automações","Cupons","Campanhas","Relatórios"]', false, true, 3, 'ecommerce'),
 ('eletronica', 'Eletrônica', 250, 'Pra assistência técnica de celulares e eletrônicos', '["Ordem de serviço","Diagnóstico e orçamento","Catálogo de serviços com ficha técnica","Estoque de peças com garantia","Agenda de coleta e entrega","PDV com comandas","Pix e Mercado Pago Point","Nota fiscal automática","Assistente de IA no WhatsApp"]', false, true, 4, 'eletronicos')
ON CONFLICT (code) DO NOTHING;
