# Schema `servitrine` — estado real (levantado em 2026-08-05)

Isso é o schema literalmente chamado `servitrine` no Postgres. **Não confundir** com o
dump que você colou antes — aquele tinha políticas RLS chamadas `sunset_anon_select_*`,
ou seja, é o schema `sunset` (a loja de verdade, que está virando `loja` nesta sessão),
não este aqui.

## O que é real/ativo neste schema

- `customers`, `sessions`, `customer_password_resets` — sistema de login do cliente
  (RPC `customer_register/login/reset_password/verify_reset_code`)
- `subscribers`, `rodoletas_subscribers` — dados dos lojistas assinantes (o dashboard
  Servitrine/UFERSIN usa isso)
- `platform_admins`, `platform_plans`, `platform_content`, `platform_costs`,
  `platform_coupons`, `platform_coupon_redemptions` — superadmin da plataforma
- `contract_templates`, `contract_template_versions`, `contract_documents`,
  `contract_acceptances` — PandaDoc/contratos
- 8 funções que **também** leem/escrevem em `sunset.*` (por isso fazem parte do
  levantamento pro rename sunset→loja desta sessão): `create_order`, `get_order`,
  `track_orders_by_phone`, `estimate_shipping`, `customer_login`, `customer_register`,
  `customer_reset_password`, `customer_verify_reset_code`

## O que é legado/órfão (confirmado vazio em sessão anterior)

`products`, `categories`, `coupons`, `promotions`, `orders`, `order_items` **dentro
deste schema** (não confundir com as tabelas de mesmo nome em `sunset`) — e a grande
maioria das ~147 funções `admin_*`/`customer_*` que só operam sobre essas tabelas
locais vazias. O CRUD real de admin roda por `ecommerce/backend` (`/api/admin/*` em
Rust), não por essas funções. Ainda não auditamos uma por uma pra confirmar 100% que
nenhuma é chamada — isso segue como item pendente do backlog.

---

# Schema `servitrine` (real, live) — structure only (no data access from this role)

## Table `_sqlx_migrations`

| Name | Type | Constraints |
|------|------|-------------|
| `version` | `bigint` | Primary |
| `description` | `text` |  |
| `installed_on` | `timestamp with time zone` |  |
| `success` | `boolean` |  |
| `checksum` | `bytea` |  |
| `execution_time` | `bigint` |  |

## Table `admins`

| Name | Type | Constraints |
|------|------|-------------|
| `id` | `text` | Primary |
| `email` | `text` | Unique |
| `password_hash` | `text` |  |
| `name` | `text` |  |
| `created_at` | `text` |  |
| `tenant_id` | `text` | Unique |
| `role_code` | `text` |  |

## Table `categories`

| Name | Type | Constraints |
|------|------|-------------|
| `id` | `text` | Primary |
| `name` | `text` | Unique |
| `tenant_id` | `text` |  |

## Table `contract_acceptances`

| Name | Type | Constraints |
|------|------|-------------|
| `id` | `uuid` | Primary |
| `kind` | `text` |  |
| `template_version_id` | `uuid` | Nullable |
| `document_id` | `uuid` | Nullable |
| `subscriber_id` | `text` | Nullable |
| `tenant_slug` | `text` | Nullable |
| `order_ref` | `text` | Nullable |
| `acceptor_role` | `text` |  |
| `acceptor_email` | `text` | Nullable |
| `acceptor_name` | `text` | Nullable |
| `accepted` | `boolean` |  |
| `ip` | `inet` | Nullable |
| `user_agent` | `text` | Nullable |
| `channel` | `text` |  |
| `created_at` | `timestamp with time zone` |  |

## Table `contract_documents`

| Name | Type | Constraints |
|------|------|-------------|
| `id` | `uuid` | Primary |
| `template_version_id` | `uuid` |  |
| `kind` | `text` |  |
| `subscriber_id` | `text` | Nullable |
| `tenant_slug` | `text` | Nullable |
| `order_ref` | `text` | Nullable |
| `signer_email` | `text` | Nullable |
| `signer_name` | `text` | Nullable |
| `status` | `text` |  |
| `pandadoc_document_id` | `text` | Nullable |
| `pandadoc_share_link` | `text` | Nullable |
| `signed_at` | `timestamp with time zone` | Nullable |
| `metadata` | `jsonb` |  |
| `created_at` | `timestamp with time zone` |  |
| `updated_at` | `timestamp with time zone` |  |

## Table `contract_template_versions`

| Name | Type | Constraints |
|------|------|-------------|
| `id` | `uuid` | Primary |
| `template_id` | `uuid` | Unique |
| `version` | `integer` | Unique |
| `notes` | `text` | Nullable |
| `pandadoc_template_id` | `text` | Nullable |
| `status` | `text` |  |
| `published_at` | `timestamp with time zone` | Nullable |
| `created_at` | `timestamp with time zone` |  |

## Table `contract_templates`

| Name | Type | Constraints |
|------|------|-------------|
| `id` | `uuid` | Primary |
| `kind` | `text` | Unique |
| `title` | `text` |  |
| `description` | `text` | Nullable |
| `pandadoc_template_id` | `text` | Nullable |
| `active` | `boolean` |  |
| `created_at` | `timestamp with time zone` |  |
| `updated_at` | `timestamp with time zone` |  |

## Table `coupon_grants`

| Name | Type | Constraints |
|------|------|-------------|
| `id` | `text` | Primary |
| `coupon_id` | `text` |  |
| `customer_whatsapp` | `text` |  |
| `granted_uses` | `bigint` |  |
| `used_count` | `bigint` |  |
| `created_at` | `text` |  |
| `notified_at` | `text` | Nullable |
| `claimed_at` | `text` | Nullable |

## Table `coupon_product_discounts`

| Name | Type | Constraints |
|------|------|-------------|
| `id` | `text` | Primary |
| `coupon_id` | `text` |  |
| `product_id` | `text` |  |
| `discount_type` | `text` |  |
| `discount_value` | `double precision` |  |

## Table `coupons`

| Name | Type | Constraints |
|------|------|-------------|
| `id` | `text` | Primary |
| `code` | `text` | Unique |
| `kind` | `text` |  |
| `discount_type` | `text` | Nullable |
| `discount_value` | `double precision` | Nullable |
| `allow_promotion_checkout` | `bigint` |  |
| `active` | `bigint` |  |
| `expires_at` | `text` | Nullable |
| `max_uses` | `bigint` | Nullable |
| `used_count` | `bigint` |  |
| `created_at` | `text` |  |
| `notify_customers` | `bigint` |  |
| `combinable_with_public` | `bigint` |  |
| `shipping_discount_type` | `text` | Nullable |
| `shipping_discount_value` | `double precision` | Nullable |
| `starts_at` | `text` | Nullable |
| `message_template` | `text` | Nullable |
| `bday_customer_days_before` | `bigint` | Nullable |
| `bday_store_date` | `text` | Nullable |
| `bday_store_days_before` | `bigint` | Nullable |
| `description` | `text` | Nullable |

## Table `crm_campanha_extra_coupons`

| Name | Type | Constraints |
|------|------|-------------|
| `id` | `text` | Primary |
| `campanha_id` | `text` |  |
| `coupon_id` | `text` |  |
| `created_at` | `text` |  |
| `message_template` | `text` | Nullable |
| `end_criteria` | `jsonb` | Nullable |
| `schedule_delay_days` | `integer` | Nullable |
| `schedule_hour` | `integer` | Nullable |

## Table `crm_segment_coupons`

| Name | Type | Constraints |
|------|------|-------------|
| `id` | `text` | Primary |
| `segment_id` | `text` |  |
| `coupon_id` | `text` | Nullable |
| `orientation` | `text` |  |
| `trigger_criteria` | `jsonb` | Nullable |
| `message_template` | `text` |  |
| `uses_per_customer` | `bigint` |  |
| `last_fired_at` | `text` | Nullable |
| `created_at` | `text` |  |
| `active` | `bigint` |  |
| `last_synced_segment_criteria` | `jsonb` | Nullable |
| `name` | `text` |  |
| `description` | `text` | Nullable |
| `starts_at` | `text` | Nullable |
| `ends_at` | `text` | Nullable |
| `end_criteria` | `jsonb` | Nullable |
| `trigger_description` | `text` | Nullable |
| `end_description` | `text` | Nullable |
| `schedule_delay_days` | `integer` | Nullable |
| `schedule_hour` | `integer` | Nullable |

## Table `crm_segments`

| Name | Type | Constraints |
|------|------|-------------|
| `id` | `text` | Primary |
| `name` | `text` |  |
| `description` | `text` | Nullable |
| `filter_criteria` | `jsonb` |  |
| `promotion_id` | `text` | Nullable |
| `created_at` | `text` |  |

## Table `customer_favorites`

| Name | Type | Constraints |
|------|------|-------------|
| `id` | `text` | Primary |
| `customer_id` | `text` | Unique |
| `product_id` | `text` | Unique |
| `created_at` | `timestamp with time zone` |  |

## Table `customer_password_resets`

| Name | Type | Constraints |
|------|------|-------------|
| `id` | `text` | Primary |
| `customer_id` | `text` |  |
| `code` | `text` |  |
| `expires_at` | `timestamp with time zone` |  |
| `used` | `boolean` |  |
| `created_at` | `timestamp with time zone` |  |

## Table `customers`

| Name | Type | Constraints |
|------|------|-------------|
| `id` | `text` | Primary |
| `name` | `text` |  |
| `whatsapp` | `text` |  |
| `created_at` | `text` |  |
| `birthdate` | `text` | Nullable |
| `email` | `text` | Nullable |
| `password_hash` | `text` | Nullable |
| `tenant_id` | `text` |  |

## Table `feature_flags`

| Name | Type | Constraints |
|------|------|-------------|
| `id` | `text` | Primary |
| `tenant_id` | `text` | Unique |
| `feature_code` | `text` | Unique |
| `enabled` | `boolean` |  |
| `note` | `text` | Nullable |
| `created_at` | `text` |  |

## Table `features`

| Name | Type | Constraints |
|------|------|-------------|
| `code` | `text` | Primary |
| `name` | `text` |  |
| `description` | `text` | Nullable |

## Table `motoboy_runs`

| Name | Type | Constraints |
|------|------|-------------|
| `id` | `text` | Primary |
| `motoboy_id` | `text` |  |
| `order_ids` | `text[]` |  |
| `current_index` | `integer` |  |
| `status` | `text` |  |
| `motoboy_lat` | `double precision` | Nullable |
| `motoboy_lng` | `double precision` | Nullable |
| `motoboy_heading` | `double precision` | Nullable |
| `started_at` | `timestamp with time zone` |  |
| `finished_at` | `timestamp with time zone` | Nullable |
| `updated_at` | `timestamp with time zone` |  |

## Table `motoboy_settlements`

| Name | Type | Constraints |
|------|------|-------------|
| `id` | `text` | Primary |
| `motoboy_id` | `text` |  |
| `amount` | `double precision` |  |
| `payment_method` | `text` |  |
| `order_ids` | `text[]` |  |
| `paid_at` | `timestamp with time zone` |  |

## Table `motoboys`

| Name | Type | Constraints |
|------|------|-------------|
| `id` | `text` | Primary |
| `name` | `text` |  |
| `phone` | `text` |  |
| `email` | `text` | Unique |
| `password_hash` | `text` |  |
| `active` | `bigint` |  |
| `created_at` | `text` |  |
| `whatsapp` | `text` | Nullable |
| `password_plain` | `text` | Nullable |
| `tenant_id` | `text` | Unique |

## Table `order_items`

| Name | Type | Constraints |
|------|------|-------------|
| `id` | `text` | Primary |
| `order_id` | `text` |  |
| `product_id` | `text` |  |
| `product_name` | `text` |  |
| `unit_price` | `double precision` |  |
| `quantity` | `bigint` |  |
| `tenant_id` | `text` |  |

## Table `orders`

| Name | Type | Constraints |
|------|------|-------------|
| `id` | `text` | Primary |
| `customer_id` | `text` |  |
| `customer_name` | `text` |  |
| `customer_whatsapp` | `text` |  |
| `delivery_type` | `text` |  |
| `neighborhood` | `text` | Nullable |
| `address` | `text` | Nullable |
| `payment_method` | `text` |  |
| `payment_status` | `text` |  |
| `status` | `text` |  |
| `shipping_price` | `double precision` |  |
| `total` | `double precision` |  |
| `motoboy_id` | `text` | Nullable |
| `pix_payment_id` | `text` | Nullable |
| `pix_qr_base64` | `text` | Nullable |
| `pix_copia_cola` | `text` | Nullable |
| `created_at` | `text` |  |
| `updated_at` | `text` |  |
| `customer_lat` | `double precision` | Nullable |
| `customer_lng` | `double precision` | Nullable |
| `reference_point` | `text` | Nullable |
| `motoboy_paid_at` | `timestamp with time zone` | Nullable |
| `delivery_started_at` | `timestamp with time zone` | Nullable |
| `delivered_at` | `timestamp with time zone` | Nullable |
| `sold_by_role` | `text` | Nullable |
| `sold_by_id` | `text` | Nullable |
| `discount_amount` | `double precision` |  |
| `shipping_discount` | `double precision` |  |
| `coupon_code` | `text` | Nullable |
| `promotion_id` | `text` | Nullable |
| `tenant_id` | `text` |  |

## Table `organizations`

| Name | Type | Constraints |
|------|------|-------------|
| `id` | `text` | Primary |
| `name` | `text` |  |
| `email` | `text` |  |
| `phone` | `text` | Nullable |
| `document` | `text` | Nullable |
| `created_at` | `text` |  |

## Table `page_decorations`

| Name | Type | Constraints |
|------|------|-------------|
| `page_key` | `text` | Primary |
| `background_image_url` | `text` | Nullable |
| `elements` | `jsonb` |  |
| `updated_at` | `timestamp with time zone` |  |

## Table `permissions`

| Name | Type | Constraints |
|------|------|-------------|
| `code` | `text` | Primary |
| `name` | `text` |  |

## Table `plan_features`

| Name | Type | Constraints |
|------|------|-------------|
| `plan_id` | `text` | Primary |
| `feature_code` | `text` | Primary |

## Table `plans`

| Name | Type | Constraints |
|------|------|-------------|
| `id` | `text` | Primary |
| `code` | `text` | Unique |
| `name` | `text` |  |
| `price_cents` | `bigint` |  |
| `created_at` | `text` |  |

## Table `platform_admins`

| Name | Type | Constraints |
|------|------|-------------|
| `user_id` | `text` | Primary |
| `email` | `text` | Unique |
| `created_at` | `timestamp with time zone` |  |

## Table `platform_content`

| Name | Type | Constraints |
|------|------|-------------|
| `key` | `text` | Primary |
| `value` | `text` |  |
| `updated_at` | `timestamp with time zone` |  |

## Table `platform_costs`

| Name | Type | Constraints |
|------|------|-------------|
| `id` | `text` | Primary |
| `label` | `text` |  |
| `amount_monthly` | `double precision` |  |
| `notes` | `text` |  |
| `active` | `boolean` |  |
| `created_at` | `timestamp with time zone` |  |
| `updated_at` | `timestamp with time zone` |  |

## Table `platform_coupon_redemptions`

| Name | Type | Constraints |
|------|------|-------------|
| `id` | `text` | Primary |
| `coupon_id` | `text` | Unique |
| `subscriber_id` | `text` | Unique |
| `plan_code_at` | `text` |  |
| `revoked` | `boolean` |  |
| `revoke_reason` | `text` | Nullable |
| `created_at` | `timestamp with time zone` |  |

## Table `platform_coupons`

| Name | Type | Constraints |
|------|------|-------------|
| `id` | `text` | Primary |
| `code` | `text` | Unique |
| `discount_type` | `text` |  |
| `discount_value` | `double precision` |  |
| `duration_kind` | `text` |  |
| `duration_days` | `integer` | Nullable |
| `max_redemptions` | `integer` | Nullable |
| `redemptions` | `integer` |  |
| `active` | `boolean` |  |
| `notes` | `text` |  |
| `created_at` | `timestamp with time zone` |  |
| `updated_at` | `timestamp with time zone` |  |

## Table `platform_plans`

| Name | Type | Constraints |
|------|------|-------------|
| `code` | `text` | Primary |
| `name` | `text` |  |
| `price_monthly` | `double precision` |  |
| `tagline` | `text` |  |
| `features` | `jsonb` |  |
| `highlight` | `boolean` |  |
| `active` | `boolean` |  |
| `sort_order` | `integer` |  |
| `updated_at` | `timestamp with time zone` |  |

## Table `products`

| Name | Type | Constraints |
|------|------|-------------|
| `id` | `text` | Primary |
| `name` | `text` |  |
| `description` | `text` | Nullable |
| `price` | `double precision` |  |
| `quantity` | `bigint` |  |
| `image_url` | `text` | Nullable |
| `category_id` | `text` | Nullable |
| `active` | `bigint` |  |
| `created_at` | `text` |  |
| `cost_price` | `double precision` | Nullable |
| `low_stock_threshold` | `bigint` | Nullable |
| `barcode` | `text` | Nullable |
| `tenant_id` | `text` |  |

## Table `promotion_category_discounts`

| Name | Type | Constraints |
|------|------|-------------|
| `id` | `text` | Primary |
| `promotion_id` | `text` |  |
| `category_id` | `text` |  |
| `discount_type` | `text` |  |
| `discount_value` | `double precision` |  |

## Table `promotion_product_discounts`

| Name | Type | Constraints |
|------|------|-------------|
| `id` | `text` | Primary |
| `promotion_id` | `text` |  |
| `product_id` | `text` |  |
| `discount_type` | `text` |  |
| `discount_value` | `double precision` |  |

## Table `promotions`

| Name | Type | Constraints |
|------|------|-------------|
| `id` | `text` | Primary |
| `title` | `text` |  |
| `image_url` | `text` |  |
| `product_ids` | `text[]` |  |
| `discount_type` | `text` | Nullable |
| `discount_value` | `double precision` | Nullable |
| `active` | `bigint` |  |
| `starts_at` | `text` | Nullable |
| `expires_at` | `text` | Nullable |
| `created_at` | `text` |  |
| `shipping_discount_type` | `text` | Nullable |
| `shipping_discount_value` | `double precision` | Nullable |
| `promotion_type` | `text` |  |
| `subtitle` | `text` | Nullable |

## Table `rodoletas_subscribers`

| Name | Type | Constraints |
|------|------|-------------|
| `id` | `text` | Primary |
| `loja_nome` | `text` |  |
| `responsavel_nome` | `text` |  |
| `whatsapp` | `text` |  |
| `email` | `text` |  |
| `password_hash` | `text` | Nullable |
| `plan_code` | `text` | Nullable |
| `valor_mensal` | `double precision` | Nullable |
| `gateway` | `text` | Nullable |
| `mp_preapproval_id` | `text` | Nullable |
| `status` | `text` |  |
| `onboarding_status` | `text` |  |
| `tenant_id` | `text` | Nullable |
| `categoria` | `text` | Nullable |
| `endereco` | `text` | Nullable |
| `logo_url` | `text` | Nullable |
| `cor_principal` | `text` | Nullable |
| `banner_url` | `text` | Nullable |
| `slug` | `text` | Nullable |
| `documento` | `text` | Nullable |
| `tipo_documento` | `text` | Nullable |
| `vender_externamente` | `boolean` |  |
| `whatsapp_habilitado` | `boolean` |  |
| `forma_pagamento` | `text` |  |
| `plataforma_pagamento` | `text` | Nullable |
| `plataforma_credenciais` | `jsonb` | Nullable |
| `created_at` | `timestamp with time zone` |  |
| `updated_at` | `timestamp with time zone` |  |

## Table `role_permissions`

| Name | Type | Constraints |
|------|------|-------------|
| `role_code` | `text` | Primary |
| `permission_code` | `text` | Primary |

## Table `roles`

| Name | Type | Constraints |
|------|------|-------------|
| `code` | `text` | Primary |
| `name` | `text` |  |

## Table `sessions`

| Name | Type | Constraints |
|------|------|-------------|
| `token` | `text` | Primary |
| `role` | `text` |  |
| `subject_id` | `text` |  |
| `expires_at` | `timestamp with time zone` |  |
| `created_at` | `timestamp with time zone` |  |

## Table `shipping_settings`

| Name | Type | Constraints |
|------|------|-------------|
| `id` | `integer` | Primary |
| `price_per_km` | `double precision` |  |
| `store_lat` | `double precision` |  |
| `store_lng` | `double precision` |  |
| `max_km` | `double precision` | Nullable |

## Table `site_settings`

| Name | Type | Constraints |
|------|------|-------------|
| `id` | `integer` | Primary |
| `hero_image_url` | `text` | Nullable |
| `bg_mode` | `text` |  |
| `bg_image_url` | `text` | Nullable |
| `bg_scale` | `numeric` |  |
| `bg_x` | `numeric` |  |
| `bg_y` | `numeric` |  |
| `bg_fit` | `text` |  |
| `smoke_speed` | `numeric` |  |
| `smoke_count` | `integer` |  |
| `smoke_width` | `numeric` |  |
| `smoke_height` | `numeric` |  |
| `badges` | `jsonb` |  |
| `badges_layout` | `text` |  |
| `badges_gap` | `numeric` |  |
| `badges_offset_y` | `numeric` |  |
| `carousel_style` | `text` |  |

## Table `store_hours`

| Name | Type | Constraints |
|------|------|-------------|
| `day_of_week` | `smallint` | Primary |
| `is_open` | `boolean` |  |
| `intervals` | `jsonb` |  |

## Table `store_status`

| Name | Type | Constraints |
|------|------|-------------|
| `id` | `integer` | Primary |
| `manually_closed` | `boolean` |  |
| `manual_closed_reason` | `text` | Nullable |

## Table `subscribers`

| Name | Type | Constraints |
|------|------|-------------|
| `id` | `text` | Primary |
| `loja_nome` | `text` |  |
| `responsavel_nome` | `text` |  |
| `whatsapp` | `text` |  |
| `email` | `text` |  |
| `plano` | `text` |  |
| `valor_mensal` | `double precision` | Nullable |
| `mp_preapproval_id` | `text` | Nullable |
| `status` | `text` |  |
| `created_at` | `timestamp with time zone` |  |
| `updated_at` | `timestamp with time zone` |  |
| `password_hash` | `text` | Nullable |
| `plan_code` | `text` | Nullable |
| `gateway` | `text` | Nullable |
| `categoria` | `text` | Nullable |
| `endereco` | `text` | Nullable |
| `logo_url` | `text` | Nullable |
| `cor_principal` | `text` | Nullable |
| `banner_url` | `text` | Nullable |
| `slug` | `text` | Unique Nullable |
| `onboarding_status` | `text` |  |
| `tenant_id` | `text` | Nullable |
| `documento` | `text` | Nullable |
| `tipo_documento` | `text` | Nullable |
| `vender_externamente` | `boolean` |  |
| `whatsapp_habilitado` | `boolean` |  |
| `forma_pagamento` | `text` |  |
| `plataforma_pagamento` | `text` | Nullable |
| `plataforma_credenciais` | `jsonb` | Nullable |
| `billing_cycle` | `text` |  |
| `layout_style` | `text` |  |
| `instagram` | `text` | Nullable |
| `endereco_numero` | `text` | Nullable |
| `facebook` | `text` | Nullable |
| `coupon_code` | `text` | Nullable |
| `coupon_kind` | `text` | Nullable |
| `discount_amount` | `double precision` | Nullable |
| `discount_percent` | `double precision` | Nullable |
| `coupon_expires_at` | `timestamp with time zone` | Nullable |
| `coupon_plan_locked` | `text` | Nullable |
| `vende_mais_18` | `boolean` |  |
| `landing_headline` | `text` | Nullable |
| `landing_sub` | `text` | Nullable |
| `landing_badge` | `text` | Nullable |
| `cart_fab_style` | `text` |  |
| `cart_fab_animate` | `boolean` |  |
| `apenas_retirada` | `boolean` |  |
| `pagamento_na_retirada` | `boolean` |  |
| `entrega_somente_pix` | `boolean` |  |
| `landing_hero_image_url` | `text` | Nullable |
| `pagamento_manual` | `boolean` |  |
| `cancel_reasons` | `jsonb` | Nullable |
| `cancel_note` | `text` | Nullable |
| `cancelled_at` | `timestamp with time zone` | Nullable |
| `cancel_refund_status` | `text` | Nullable |
| `cancel_refund_id` | `text` | Nullable |

## Table `subscriptions`

| Name | Type | Constraints |
|------|------|-------------|
| `id` | `text` | Primary |
| `tenant_id` | `text` |  |
| `plan_id` | `text` |  |
| `status` | `text` |  |
| `gateway` | `text` | Nullable |
| `gateway_subscription_id` | `text` | Nullable |
| `current_period_start` | `text` | Nullable |
| `current_period_end` | `text` | Nullable |
| `canceled_at` | `text` | Nullable |
| `created_at` | `text` |  |
| `updated_at` | `text` |  |

## Table `tenants`

| Name | Type | Constraints |
|------|------|-------------|
| `id` | `text` | Primary |
| `organization_id` | `text` |  |
| `slug` | `text` | Unique |
| `name` | `text` |  |
| `status` | `text` |  |
| `theme_primary_color` | `text` |  |
| `custom_domain` | `text` | Nullable |
| `whatsapp_instance` | `text` |  |
| `pickup_address` | `text` |  |
| `created_at` | `text` |  |
| `updated_at` | `text` |  |

## Table `vendedores`

| Name | Type | Constraints |
|------|------|-------------|
| `id` | `text` | Primary |
| `name` | `text` |  |
| `email` | `text` | Unique |
| `password_hash` | `text` |  |
| `active` | `bigint` |  |
| `created_at` | `text` |  |
| `commission_active` | `bigint` |  |
| `commission_percent` | `double precision` | Nullable |
| `password_plain` | `text` | Nullable |

## Functions (155)

- `_admin_apply_transition(p_current_status text, p_target_status text, p_delivery_type text, p_payment_method text, p_payment_status text, p_payment_confirmed boolean)`
- `_avg_delivery_minutes(p_motoboy_id text)`
- `_campanha_coupon_json(p_id text)`
- `_confirm_payment_if_needed(p_payment_method text, p_payment_status text, p_payment_confirmed boolean)`
- `_coupon_json(p_id text)`
- `_create_customer_reset_code(p_whatsapp text, p_tenant_id text)`
- `_cron_check_pending_pix()`
- `_customer_json(p_id text)`
- `_distance_km(lat1 double precision, lng1 double precision, lat2 double precision, lng2 double precision)`
- `_get_order_admin(p_order_id text)`
- `_motoboy_apply_transition(p_current_status text, p_target_status text, p_payment_method text, p_payment_status text, p_payment_confirmed boolean)`
- `_motoboy_json(p_id text)`
- `_motoboy_pending(p_motoboy_id text)`
- `_notify_pix_paid()`
- `_optimize_route(p_order_ids text[])`
- `_product_json(p_id text)`
- `_products_category_promo_sync_trigger()`
- `_promotion_json(p_id text)`
- `_require_admin(p_token text)`
- `_require_admin_or_vendedor(p_token text)`
- `_require_customer(p_token text)`
- `_require_motoboy(p_token text)`
- `_run_json(p_id text)`
- `_segment_json(p_id text)`
- `_sync_promotion_category_products(p_category_id text)`
- `_vendedor_json(p_id text)`
- `admin_check_birthday_coupons(p_token text)`
- `admin_create_campanha(p_token text, p_segment_id text, p_orientation text, p_name text, p_description text, p_starts_at text, p_ends_at text)`
- `admin_create_campanha_coupon(p_token text, p_segment_id text, p_orientation text, p_message_template text, p_code text, p_customer_whatsapps text[], p_trigger_criteria jsonb, p_uses_per_customer bigint, p_combinable_with_public boolean, p_allow_promotion_checkout boolean, p_expires_at text, p_max_uses bigint, p_discount_type text, p_discount_value double precision, p_shipping_discount_type text, p_shipping_discount_value double precision, p_product_discounts jsonb)`
- `admin_create_campanha_extra_coupon(p_token text, p_campanha_id text, p_code text, p_message_template text, p_uses_per_customer bigint, p_combinable_with_public boolean, p_allow_promotion_checkout boolean, p_starts_at text, p_expires_at text, p_max_uses bigint, p_discount_type text, p_discount_value double precision, p_shipping_discount_type text, p_shipping_discount_value double precision, p_product_discounts jsonb, p_customer_whatsapps text[])`
- `admin_create_campanha_extra_coupon(p_token text, p_campanha_id text, p_code text, p_message_template text, p_uses_per_customer bigint, p_combinable_with_public boolean, p_allow_promotion_checkout boolean, p_starts_at text, p_expires_at text, p_max_uses bigint, p_discount_type text, p_discount_value double precision, p_shipping_discount_type text, p_shipping_discount_value double precision, p_product_discounts jsonb, p_customer_whatsapps text[], p_description text)`
- `admin_create_category(p_token text, p_name text)`
- `admin_create_coupon(p_token text, p_code text, p_discount_type text, p_discount_value double precision, p_shipping_discount_type text, p_shipping_discount_value double precision, p_allow_promotion_checkout boolean, p_combinable_with_public boolean, p_starts_at text, p_expires_at text, p_max_uses bigint, p_product_discounts jsonb, p_message_template text, p_bday_customer_days_before bigint, p_bday_store_date text, p_bday_store_days_before bigint)`
- `admin_create_coupon(p_token text, p_code text, p_discount_type text, p_discount_value double precision, p_shipping_discount_type text, p_shipping_discount_value double precision, p_allow_promotion_checkout boolean, p_combinable_with_public boolean, p_starts_at text, p_expires_at text, p_max_uses bigint, p_product_discounts jsonb, p_message_template text, p_bday_customer_days_before bigint, p_bday_store_date text, p_bday_store_days_before bigint, p_description text)`
- `admin_create_motoboy(p_token text, p_name text, p_phone text, p_email text, p_password text, p_whatsapp text)`
- `admin_create_product(p_token text, p_name text, p_description text, p_price double precision, p_quantity bigint, p_image_url text, p_category_id text, p_active boolean, p_cost_price double precision, p_low_stock_threshold bigint)`
- `admin_create_product(p_token text, p_name text, p_description text, p_price double precision, p_quantity bigint, p_image_url text, p_category_id text, p_active boolean, p_barcode text)`
- `admin_create_promotion(p_token text, p_title text, p_image_url text, p_product_ids text[], p_promotion_type text, p_discount_type text, p_discount_value double precision, p_shipping_discount_type text, p_shipping_discount_value double precision, p_starts_at text, p_expires_at text, p_product_discounts jsonb, p_category_discounts jsonb)`
- `admin_create_promotion(p_token text, p_title text, p_image_url text, p_product_ids text[], p_promotion_type text, p_discount_type text, p_discount_value double precision, p_shipping_discount_type text, p_shipping_discount_value double precision, p_starts_at text, p_expires_at text, p_product_discounts jsonb, p_category_discounts jsonb, p_subtitle text)`
- `admin_create_promotion(p_token text, p_title text, p_image_url text, p_product_ids text[], p_promotion_type text, p_discount_type text, p_discount_value double precision, p_shipping_discount_type text, p_shipping_discount_value double precision, p_starts_at text, p_expires_at text, p_product_discounts jsonb)`
- `admin_create_segment(p_token text, p_name text, p_description text, p_filter_criteria jsonb)`
- `admin_create_targeted_coupon(p_token text, p_code text, p_customer_whatsapps text[], p_uses_per_customer bigint, p_notify_customers boolean, p_custom_message text, p_combinable_with_public boolean, p_allow_promotion_checkout boolean, p_expires_at text, p_max_uses bigint, p_discount_type text, p_discount_value double precision, p_shipping_discount_type text, p_shipping_discount_value double precision, p_product_discounts jsonb)`
- `admin_create_vendedor(p_token text, p_name text, p_email text, p_password text, p_commission_active boolean, p_commission_percent double precision)`
- `admin_crm_customers(p_token text)`
- `admin_deactivate_campanha_extra_coupon(p_token text, p_id text)`
- `admin_delete_campanha_coupon(p_token text, p_id text)`
- `admin_delete_campanha_extra_coupon(p_token text, p_id text)`
- `admin_delete_campanha_primary_coupon(p_token text, p_id text)`
- `admin_delete_category(p_token text, p_id text)`
- `admin_delete_coupon(p_token text, p_id text)`
- `admin_delete_motoboy(p_token text, p_id text)`
- `admin_delete_product(p_token text, p_id text)`
- `admin_delete_promotion(p_token text, p_id text)`
- `admin_delete_segment(p_token text, p_id text)`
- `admin_delete_vendedor(p_token text, p_id text)`
- `admin_dispatch_scheduled_coupon_notifications(p_token text)`
- `admin_financeiro(p_token text)`
- `admin_financeiro_timeseries(p_token text, p_days bigint)`
- `admin_fire_campanha_event(p_token text, p_id text, p_customer_whatsapps text[])`
- `admin_get_motoboy_password(p_token text, p_id text)`
- `admin_get_product(p_token text, p_id text)`
- `admin_get_vendedor_password(p_token text, p_id text)`
- `admin_list_campanha_coupons(p_token text, p_segment_id text)`
- `admin_list_categories(p_token text)`
- `admin_list_coupon_grants(p_token text, p_coupon_id text)`
- `admin_list_coupons(p_token text)`
- `admin_list_motoboys(p_token text)`
- `admin_list_orders(p_token text, p_status text)`
- `admin_list_products(p_token text)`
- `admin_list_promotions(p_token text)`
- `admin_list_segments(p_token text)`
- `admin_list_vendedores(p_token text)`
- `admin_login(p_email text, p_password text)`
- `admin_motoboy_pending(p_token text, p_id text)`
- `admin_pay_motoboy(p_token text, p_motoboy_id text, p_payment_method text)`
- `admin_ping(p_token text)`
- `admin_save_page_decoration(p_token text, p_page_key text, p_background_image_url text, p_elements jsonb)`
- `admin_set_campanha_coupon_schedule(p_token text, p_id text, p_delay_days integer, p_hour integer)`
- `admin_set_campanha_end_criteria(p_token text, p_id text, p_end_criteria jsonb, p_end_description text)`
- `admin_set_campanha_end_criteria(p_token text, p_id text, p_end_criteria jsonb)`
- `admin_set_campanha_gatilho(p_token text, p_id text, p_trigger_criteria jsonb)`
- `admin_set_campanha_gatilho(p_token text, p_id text, p_trigger_criteria jsonb, p_trigger_description text)`
- `admin_set_extra_coupon_end_criteria(p_token text, p_id text, p_end_criteria jsonb)`
- `admin_set_extra_coupon_schedule(p_token text, p_id text, p_delay_days integer, p_hour integer)`
- `admin_set_password(p_token text, p_new_password text)`
- `admin_set_store_hours(p_token text, p_hours jsonb)`
- `admin_set_store_manual_status(p_token text, p_manually_closed boolean, p_reason text)`
- `admin_toggle_campanha_coupon(p_token text, p_id text, p_active boolean)`
- `admin_update_badges(p_token text, p_badges jsonb, p_layout text, p_gap numeric, p_offset_y numeric)`
- `admin_update_bg_settings(p_token text, p_bg_mode text, p_bg_image_url text, p_bg_scale numeric, p_bg_x numeric, p_bg_y numeric, p_bg_fit text)`
- `admin_update_campanha_cadastro(p_token text, p_id text, p_name text, p_description text, p_starts_at text, p_ends_at text)`
- `admin_update_campanha_coupon(p_token text, p_id text, p_message_template text, p_uses_per_customer bigint, p_combinable_with_public boolean, p_allow_promotion_checkout boolean, p_starts_at text, p_expires_at text, p_max_uses bigint, p_discount_type text, p_discount_value double precision, p_shipping_discount_type text, p_shipping_discount_value double precision, p_product_discounts jsonb, p_description text)`
- `admin_update_campanha_coupon(p_token text, p_id text, p_message_template text, p_uses_per_customer bigint, p_combinable_with_public boolean, p_allow_promotion_checkout boolean, p_expires_at text, p_max_uses bigint, p_discount_type text, p_discount_value double precision, p_shipping_discount_type text, p_shipping_discount_value double precision, p_product_discounts jsonb, p_trigger_criteria jsonb)`
- `admin_update_campanha_coupon(p_token text, p_id text, p_message_template text, p_uses_per_customer bigint, p_combinable_with_public boolean, p_allow_promotion_checkout boolean, p_starts_at text, p_expires_at text, p_max_uses bigint, p_discount_type text, p_discount_value double precision, p_shipping_discount_type text, p_shipping_discount_value double precision, p_product_discounts jsonb)`
- `admin_update_campanha_extra_coupon(p_token text, p_id text, p_message_template text, p_uses_per_customer bigint, p_combinable_with_public boolean, p_allow_promotion_checkout boolean, p_starts_at text, p_expires_at text, p_max_uses bigint, p_discount_type text, p_discount_value double precision, p_shipping_discount_type text, p_shipping_discount_value double precision, p_product_discounts jsonb)`
- `admin_update_campanha_extra_coupon(p_token text, p_id text, p_message_template text, p_uses_per_customer bigint, p_combinable_with_public boolean, p_allow_promotion_checkout boolean, p_starts_at text, p_expires_at text, p_max_uses bigint, p_discount_type text, p_discount_value double precision, p_shipping_discount_type text, p_shipping_discount_value double precision, p_product_discounts jsonb, p_description text)`
- `admin_update_carousel_style(p_token text, p_style text)`
- `admin_update_category(p_token text, p_id text, p_name text)`
- `admin_update_coupon(p_token text, p_id text, p_active boolean, p_discount_type text, p_discount_value double precision, p_shipping_discount_type text, p_shipping_discount_value double precision, p_allow_promotion_checkout boolean, p_combinable_with_public boolean, p_starts_at text, p_expires_at text, p_max_uses bigint, p_product_discounts jsonb, p_message_template text, p_bday_customer_days_before bigint, p_bday_store_date text, p_bday_store_days_before bigint)`
- `admin_update_coupon(p_token text, p_id text, p_active boolean, p_discount_type text, p_discount_value double precision, p_shipping_discount_type text, p_shipping_discount_value double precision, p_allow_promotion_checkout boolean, p_combinable_with_public boolean, p_starts_at text, p_expires_at text, p_max_uses bigint, p_product_discounts jsonb, p_message_template text, p_bday_customer_days_before bigint, p_bday_store_date text, p_bday_store_days_before bigint, p_description text)`
- `admin_update_hero_image(p_token text, p_image_url text)`
- `admin_update_motoboy(p_token text, p_id text, p_name text, p_phone text, p_email text, p_password text, p_active boolean, p_whatsapp text)`
- `admin_update_order_status(p_token text, p_order_id text, p_status text, p_payment_confirmed boolean)`
- `admin_update_product(p_token text, p_id text, p_name text, p_description text, p_price double precision, p_quantity bigint, p_image_url text, p_category_id text, p_active boolean, p_barcode text)`
- `admin_update_product(p_token text, p_id text, p_name text, p_description text, p_price double precision, p_quantity bigint, p_image_url text, p_category_id text, p_active boolean, p_cost_price double precision, p_low_stock_threshold bigint)`
- `admin_update_promotion(p_token text, p_id text, p_title text, p_image_url text, p_product_ids text[], p_promotion_type text, p_discount_type text, p_discount_value double precision, p_shipping_discount_type text, p_shipping_discount_value double precision, p_active boolean, p_starts_at text, p_expires_at text, p_product_discounts jsonb)`
- `admin_update_promotion(p_token text, p_id text, p_title text, p_image_url text, p_product_ids text[], p_promotion_type text, p_discount_type text, p_discount_value double precision, p_shipping_discount_type text, p_shipping_discount_value double precision, p_active boolean, p_starts_at text, p_expires_at text, p_product_discounts jsonb, p_category_discounts jsonb)`
- `admin_update_promotion(p_token text, p_id text, p_title text, p_image_url text, p_product_ids text[], p_promotion_type text, p_discount_type text, p_discount_value double precision, p_shipping_discount_type text, p_shipping_discount_value double precision, p_active boolean, p_starts_at text, p_expires_at text, p_product_discounts jsonb, p_category_discounts jsonb, p_subtitle text)`
- `admin_update_segment(p_token text, p_id text, p_name text, p_description text, p_filter_criteria jsonb)`
- `admin_update_shipping_settings(p_token text, p_price_per_km double precision, p_max_km double precision)`
- `admin_update_smoke_settings(p_token text, p_speed numeric, p_count integer, p_width numeric, p_height numeric)`
- `admin_update_targeted_coupon(p_token text, p_id text, p_active boolean, p_uses_per_customer bigint, p_combinable_with_public boolean, p_allow_promotion_checkout boolean, p_expires_at text, p_max_uses bigint, p_discount_type text, p_discount_value double precision, p_shipping_discount_type text, p_shipping_discount_value double precision, p_product_discounts jsonb)`
- `admin_update_vendedor(p_token text, p_id text, p_name text, p_email text, p_active boolean, p_password text, p_commission_active boolean, p_commission_percent double precision)`
- `confirm_pix_payment(p_order_id text)`
- `create_order(p_customer_name text, p_customer_whatsapp text, p_delivery_type text, p_payment_method text, p_neighborhood text, p_address text, p_items jsonb, p_customer_lat double precision, p_customer_lng double precision, p_reference_point text, p_customer_birthdate text, p_coupon_code text, p_promotion_id text, p_tenant_slug text)`
- `customer_claim_coupon(p_token text)`
- `customer_has_claimable_coupon(p_token text)`
- `customer_list_coupons(p_token text)`
- `customer_list_favorites(p_token text)`
- `customer_list_orders(p_token text)`
- `customer_login(p_whatsapp text, p_password text, p_tenant_slug text)`
- `customer_me(p_token text)`
- `customer_peek_claimable_coupon(p_token text)`
- `customer_register(p_whatsapp text, p_password text, p_name text, p_email text, p_birthdate text, p_tenant_slug text)`
- `customer_reset_password(p_whatsapp text, p_code text, p_new_password text, p_tenant_slug text)`
- `customer_toggle_favorite(p_token text, p_product_id text)`
- `customer_verify_reset_code(p_whatsapp text, p_code text, p_tenant_slug text)`
- `estimate_shipping(p_lat double precision, p_lng double precision, p_tenant_slug text)`
- `get_order(p_order_id text)`
- `get_promotion(p_id text)`
- `get_public_tenant_config(p_slug text)`
- `list_active_promotions()`
- `list_customer_coupons(p_customer_whatsapp text)`
- `list_promotional_products()`
- `logout(p_token text)`
- `motoboy_active_run(p_token text)`
- `motoboy_complete_current_delivery(p_token text, p_payment_confirmed boolean)`
- `motoboy_financeiro(p_token text)`
- `motoboy_list_orders(p_token text, p_status text)`
- `motoboy_login(p_email text, p_password text)`
- `motoboy_order_counts(p_token text)`
- `motoboy_request_location(p_token text, p_order_ids text[])`
- `motoboy_start_run(p_token text, p_order_ids text[], p_precomputed_order text[])`
- `motoboy_update_order_status(p_token text, p_order_id text, p_status text, p_payment_confirmed boolean)`
- `motoboy_update_run_position(p_token text, p_lat double precision, p_lng double precision, p_heading double precision)`
- `pdv_create_sale(p_token text, p_items jsonb, p_payment_method text, p_customer_name text, p_customer_whatsapp text, p_discount_type text, p_discount_value double precision)`
- `product_sales_counts()`
- `set_my_layout_style(p_style text)`
- `set_my_sale_prefs(p_apenas_retirada boolean, p_vende_mais_18 boolean, p_vender_externamente boolean, p_pagamento_na_retirada boolean, p_entrega_somente_pix boolean, p_pagamento_manual boolean)`
- `set_pix_charge(p_order_id text, p_payment_id text, p_qr_base64 text, p_copia_cola text)`
- `track_delivery_position(p_order_id text)`
- `track_orders_by_phone(p_whatsapp text)`
- `validate_coupon(p_code text, p_promotion_id text, p_customer_birthdate text, p_customer_whatsapp text)`
- `vendedor_login(p_email text, p_password text)`
- `vendedor_relatorio(p_token text)`

