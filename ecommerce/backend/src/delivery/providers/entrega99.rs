//! 99Entrega.
//!
//! A 99 não publica documentação aberta da API da 99Entrega: o acesso exige
//! cadastro e aprovação comercial no Portal Empresas. Por isso este adaptador
//! NÃO inventa endpoints. Em modo `simulado` o ciclo completo funciona
//! (cotação, corrida, entregador, rastreio, cancelamento) e fica persistido.
//! Em modo `real` ele recusa com uma mensagem explícita até o contrato oficial
//! ser entregue pela 99 — aí basta implementar as 4 funções abaixo.

use serde_json::{json, Value};

use crate::delivery::{
    DeliveryCreateRequest, DeliveryHandle, DeliveryQuote, DeliveryQuoteRequest, DeliveryStatus, ProviderCode,
};
use crate::error::AppError;
use crate::integrations::{self, Integration, Mode};

pub struct Entrega99Provider {
    pool: sqlx::PgPool,
    tenant_id: String,
    integration: Integration,
}

const REAL_UNAVAILABLE: &str = "99Entrega em modo real indisponível: a 99 só libera a documentação da API após aprovação comercial (99app.com/99-entrega). Use o modo simulado até receber o contrato.";

impl Entrega99Provider {
    pub fn new(pool: sqlx::PgPool, tenant_id: &str, integration: Integration) -> Self {
        Self { pool, tenant_id: tenant_id.to_string(), integration }
    }

    fn ensure_simulated(&self) -> Result<(), AppError> {
        if self.integration.mode == Mode::Real {
            return Err(AppError::BadRequest(REAL_UNAVAILABLE.to_string()));
        }
        if self.integration.setting("simular_falha").as_deref() == Some("true") {
            return Err(AppError::BadRequest("99Entrega (simulado): falha forçada pela configuração".to_string()));
        }
        Ok(())
    }

    async fn record(&self, operation: &str, request: Value, response: &Value) {
        integrations::log(&self.pool, Some(&self.tenant_id), &self.integration, "out", operation, request, Ok(response)).await;
    }

    pub async fn quote(&self, req: &DeliveryQuoteRequest) -> Result<DeliveryQuote, AppError> {
        self.ensure_simulated()?;
        let km = match (req.pickup.lat, req.pickup.lng, req.dropoff.lat, req.dropoff.lng) {
            (Some(a), Some(b), Some(c), Some(d)) if (a, b) != (0.0, 0.0) && (c, d) != (0.0, 0.0) => {
                integrations::distance_km((a, b), (c, d)) * 1.3
            }
            // Sem coordenada: distância estável derivada do endereço de destino.
            _ => 2.0 + (req.dropoff.address.len() % 9) as f64,
        };
        let amount = ((6.5 + 1.85 * km) * 100.0).round() / 100.0;
        let quote = DeliveryQuote {
            provider: ProviderCode::Entrega99,
            external_quote_id: Some(integrations::short_code("99Q-SIM")),
            amount,
            eta_minutes: Some((12.0 + km * 3.0).round() as i32),
        };
        self.record(
            "cotacao",
            json!({ "origem": req.pickup.address, "destino": req.dropoff.address, "pedido": req.order_reference }),
            &json!({ "valor": quote.amount, "eta_min": quote.eta_minutes, "distancia_km": (km * 10.0).round() / 10.0 }),
        )
        .await;
        Ok(quote)
    }

    pub async fn create(&self, req: &DeliveryCreateRequest) -> Result<DeliveryHandle, AppError> {
        self.ensure_simulated()?;
        let external_id = integrations::short_code("99E-SIM");
        let raw = json!({ "simulado": true, "id": external_id, "valor": req.quote.amount });
        self.record(
            "criar_corrida",
            json!({ "origem": req.pickup.address, "destino": req.dropoff.address, "pedido": req.order_reference }),
            &raw,
        )
        .await;
        Ok(DeliveryHandle {
            external_delivery_id: external_id,
            status: DeliveryStatus::Created,
            tracking_url: None,
            provider_cost: Some(req.quote.amount),
            raw,
        })
    }

    pub async fn get(&self, external_id: &str) -> Result<DeliveryHandle, AppError> {
        self.ensure_simulated()?;
        let row: Option<(String, Option<f64>)> = sqlx::query_as(
            "SELECT d.status, a.provider_cost FROM delivery_attempts a JOIN deliveries d ON d.id = a.delivery_id \
             WHERE a.external_delivery_id = $1 AND d.tenant_id = $2",
        )
        .bind(external_id)
        .bind(&self.tenant_id)
        .fetch_optional(&self.pool)
        .await?;
        let (status, cost) = row.ok_or_else(|| AppError::NotFound("corrida não encontrada".to_string()))?;
        Ok(DeliveryHandle {
            external_delivery_id: external_id.to_string(),
            status: DeliveryStatus::parse(&status).unwrap_or(DeliveryStatus::Created),
            tracking_url: None,
            provider_cost: cost,
            raw: json!({ "simulado": true }),
        })
    }

    pub async fn cancel(&self, external_id: &str) -> Result<(), AppError> {
        self.ensure_simulated()?;
        self.record("cancelar", json!({ "id": external_id }), &json!({ "cancelado": true })).await;
        Ok(())
    }
}

/// Próximo estado do ciclo simulado + entregador fictício (claramente marcado).
pub fn next_simulated_status(current: DeliveryStatus) -> Option<DeliveryStatus> {
    use DeliveryStatus::*;
    match current {
        QuoteRequested | Created => Some(CourierAssigned),
        CourierAssigned => Some(EnRouteToPickup),
        EnRouteToPickup => Some(PickedUp),
        PickedUp => Some(EnRouteToDropoff),
        EnRouteToDropoff => Some(Delivered),
        Delivered | Cancelled | Failed => None,
    }
}

pub fn simulated_courier() -> Value {
    json!({ "nome": "Entregador Simulado", "veiculo": "Moto", "placa": "SIM-0000", "telefone": "5500000000000", "simulado": true })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn simulated_cycle_ends_delivered() {
        let mut s = DeliveryStatus::Created;
        let mut steps = 0;
        while let Some(n) = next_simulated_status(s) {
            s = n;
            steps += 1;
        }
        assert_eq!(s, DeliveryStatus::Delivered);
        assert_eq!(steps, 5);
    }
}
