use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(untagged)]
pub enum WebhookPayload {
    Forgejo(serde_json::Value),
    GitHub(serde_json::Value),
    SourceHut(serde_json::Value),
}
