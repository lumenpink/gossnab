//! Teste de contrato cruzado Gossnab↔Kombinat (gossnab#82).
//!
//! O Gossnab é a fonte da verdade do formato do `DeploymentEvent`
//! (spec em `docs/specs/spec-82-contrato-evento-deployment.md`, contrato
//! operacional em `docs/api-and-contracts.md` §6.2). Estes testes usam o
//! JSON cru — não a serialização da própria struct — para que o contrato
//! testado seja o que o cliente do Kombinat (lumen/kombinat#53) envia.

use axum::{
    body::to_bytes,
    http::{Request, StatusCode},
};
use gossnab::app_router_with_state;
use gossnab::models::{AppState, DeploymentEvent, StagingArtifact};
use std::sync::Arc;
use tower::ServiceExt;
use uuid::Uuid;

/// O JSON canônico, campo a campo, que o Kombinat deve enviar.
const CANONICAL_JSON: &str = r#"{
    "artifact_id": "550e8400-e29b-41d4-a716-446655440000",
    "app": "lauda",
    "version": "1.4.0",
    "channel": "stable",
    "status": "success",
    "staging_purged": true,
    "nodes_updated": ["obizero"]
}"#;

#[test]
fn canonical_json_deserializes_and_roundtrips() {
    let event: DeploymentEvent =
        serde_json::from_str(CANONICAL_JSON).expect("JSON canônico deve desserializar no Gossnab");
    assert_eq!(
        event.artifact_id.to_string(),
        "550e8400-e29b-41d4-a716-446655440000"
    );
    assert_eq!(event.app, "lauda");
    assert_eq!(event.version, "1.4.0");
    assert_eq!(event.channel, "stable");
    assert_eq!(event.status, "success");
    assert!(event.staging_purged);
    assert_eq!(event.nodes_updated, vec!["obizero".to_string()]);

    // Ida e volta: a serialização do Gossnab é o mesmo conjunto de campos,
    // sem campo a mais nem a menos — é o "vice-versa" do contrato cruzado.
    let back: serde_json::Value = serde_json::to_value(&event).unwrap();
    let original: serde_json::Value = serde_json::from_str(CANONICAL_JSON).unwrap();
    assert_eq!(back, original);
}

#[test]
fn legacy_kombinat_payload_is_rejected() {
    // Formato do cliente legado do Kombinat: `target_hosts`, sem
    // artifact_id/staging_purged/nodes_updated. Deve ser rejeitado com
    // erro explícito, nunca acomodado.
    let legacy = r#"{
        "app": "lauda",
        "version": "1.4.0",
        "channel": "stable",
        "target_hosts": ["obizero"],
        "status": "success"
    }"#;
    let res: Result<DeploymentEvent, _> = serde_json::from_str(legacy);
    let err = res.expect_err("payload legado deve ser rejeitado (fail-fast)");
    let msg = err.to_string();
    assert!(
        msg.contains("target_hosts") || msg.contains("artifact_id"),
        "erro deve nomear o problema do payload legado: {msg}"
    );
}

#[test]
fn unknown_field_is_rejected_and_named() {
    let mut value: serde_json::Value = serde_json::from_str(CANONICAL_JSON).unwrap();
    value
        .as_object_mut()
        .unwrap()
        .insert("target_hosts".to_string(), serde_json::json!(["obizero"]));
    let res: Result<DeploymentEvent, _> = serde_json::from_value(value);
    let err = res.expect_err("campo desconhecido deve ser rejeitado (deny_unknown_fields)");
    assert!(
        err.to_string().contains("target_hosts"),
        "erro deve nomear o campo desconhecido: {err}"
    );
}

#[test]
fn missing_required_field_is_rejected() {
    let mut value: serde_json::Value = serde_json::from_str(CANONICAL_JSON).unwrap();
    value.as_object_mut().unwrap().remove("nodes_updated");
    let res: Result<DeploymentEvent, _> = serde_json::from_value(value);
    assert!(
        res.is_err(),
        "campo obrigatório ausente deve ser rejeitado (fail-fast)"
    );
}

fn state_with_artifact(artifact_id: Uuid) -> Arc<AppState> {
    let state = Arc::new(AppState::default());
    state
        .staging_artifacts
        .write()
        .unwrap()
        .push(StagingArtifact {
            id: artifact_id,
            app: "lauda".to_string(),
            version: "1.4.0".to_string(),
            channel: "stable".to_string(),
            commit_sha: "a1b2c3d4e5f67890abcdef1234567890abcdef12".to_string(),
            file_name: "lauda-x86_64-linux.tar.gz".to_string(),
            sha256: "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855".to_string(),
            staging_download_url:
                "https://gambi.2lp.in/api/packages/lumen/generic/lauda/1.4.0/lauda.tar.gz"
                    .to_string(),
        });
    state
}

async fn pending_count(app: axum::Router) -> usize {
    let req = Request::builder()
        .uri("/api/v1/artifacts/pending-cd")
        .method("GET")
        .body(axum::body::Body::empty())
        .unwrap();
    let res = app.oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let bytes = to_bytes(res.into_body(), usize::MAX).await.unwrap();
    let artifacts: Vec<StagingArtifact> = serde_json::from_slice(&bytes).unwrap();
    artifacts.len()
}

#[tokio::test]
async fn post_canonical_json_returns_200_and_purges_pending() {
    let artifact_id: Uuid = "550e8400-e29b-41d4-a716-446655440000".parse().unwrap();
    let app = app_router_with_state(state_with_artifact(artifact_id));
    assert_eq!(pending_count(app.clone()).await, 1);

    let req = Request::builder()
        .uri("/api/v1/events/deployment")
        .method("POST")
        .header("Content-Type", "application/json")
        .body(axum::body::Body::from(CANONICAL_JSON))
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    assert_eq!(
        pending_count(app).await,
        0,
        "evento canônico deve remover o artefato de pending-cd"
    );
}

#[tokio::test]
async fn post_unknown_field_returns_explicit_error_and_keeps_pending() {
    let artifact_id: Uuid = "550e8400-e29b-41d4-a716-446655440000".parse().unwrap();
    let app = app_router_with_state(state_with_artifact(artifact_id));

    let mut value: serde_json::Value = serde_json::from_str(CANONICAL_JSON).unwrap();
    value
        .as_object_mut()
        .unwrap()
        .insert("target_hosts".to_string(), serde_json::json!(["obizero"]));
    let req = Request::builder()
        .uri("/api/v1/events/deployment")
        .method("POST")
        .header("Content-Type", "application/json")
        .body(axum::body::Body::from(value.to_string()))
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(
        res.status(),
        StatusCode::UNPROCESSABLE_ENTITY,
        "campo desconhecido deve retornar erro explícito (422)"
    );
    let bytes = to_bytes(res.into_body(), usize::MAX).await.unwrap();
    let body = String::from_utf8(bytes.to_vec()).unwrap();
    assert!(
        body.contains("target_hosts"),
        "corpo do erro deve nomear o campo desconhecido: {body}"
    );
    assert_eq!(
        pending_count(app).await,
        1,
        "payload rejeitado não pode remover o artefato de pending-cd"
    );
}

#[test]
fn wrong_types_and_bad_uuid_are_rejected() {
    // Fronteiras que mutantes de tipo afrouxado deixariam passar.
    for (field, bad) in [
        ("staging_purged", serde_json::json!("true")),
        ("nodes_updated", serde_json::json!("obizero")),
        ("artifact_id", serde_json::json!("nao-e-uuid")),
        ("version", serde_json::json!(140)),
    ] {
        let mut value: serde_json::Value = serde_json::from_str(CANONICAL_JSON).unwrap();
        value
            .as_object_mut()
            .unwrap()
            .insert(field.to_string(), bad);
        let res: Result<DeploymentEvent, _> = serde_json::from_value(value);
        assert!(
            res.is_err(),
            "campo {field} com tipo errado deve ser rejeitado"
        );
    }
}

#[test]
fn failure_status_and_empty_nodes_are_valid() {
    // O outro valor canônico de status e a lista vazia de nós são válidos:
    // o contrato registra o fato, não exige sucesso nem nó atualizado.
    let json = r#"{
        "artifact_id": "550e8400-e29b-41d4-a716-446655440000",
        "app": "lauda",
        "version": "1.4.0",
        "channel": "dev",
        "status": "failure",
        "staging_purged": false,
        "nodes_updated": []
    }"#;
    let event: DeploymentEvent =
        serde_json::from_str(json).expect("status failure e nodes_updated vazio são válidos");
    assert_eq!(event.status, "failure");
    assert!(!event.staging_purged);
    assert!(event.nodes_updated.is_empty());
}

#[test]
fn openapi_documents_deployment_contract_with_errors() {
    let yaml = gossnab::openapi_yaml().expect("OpenAPI deve ser gerada");
    let doc: serde_yaml::Value = serde_yaml::from_str(&yaml).unwrap();

    let post = &doc["paths"]["/api/v1/events/deployment"]["post"];
    assert!(
        !post.is_null(),
        "OpenAPI deve documentar POST /api/v1/events/deployment"
    );
    let responses = &post["responses"];
    assert!(
        !responses["200"].is_null(),
        "resposta 200 deve estar documentada"
    );
    assert!(
        !responses["400"].is_null(),
        "resposta 400 (JSON inválido) deve estar documentada"
    );
    assert!(
        !responses["422"].is_null(),
        "resposta 422 (campo desconhecido/ausente/tipo errado) deve estar documentada"
    );

    let schema = &doc["components"]["schemas"]["DeploymentEvent"];
    assert_eq!(
        schema["additionalProperties"],
        serde_yaml::Value::Bool(false),
        "schema deve ser fechado (additionalProperties: false)"
    );
    let mut required: Vec<&str> = schema["required"]
        .as_sequence()
        .expect("schema deve declarar required")
        .iter()
        .map(|v| v.as_str().unwrap())
        .collect();
    required.sort_unstable();
    assert_eq!(
        required,
        vec![
            "app",
            "artifact_id",
            "channel",
            "nodes_updated",
            "staging_purged",
            "status",
            "version"
        ],
        "todos os campos do contrato são obrigatórios"
    );
    // Cada campo documentado com descrição: é o que permite ao cliente do
    // Kombinat implementar a partir do OpenAPI, sem ler o código.
    for field in [
        "artifact_id",
        "app",
        "version",
        "channel",
        "status",
        "staging_purged",
        "nodes_updated",
    ] {
        let desc = schema["properties"][field]["description"].as_str();
        assert!(
            desc.is_some_and(|d| !d.trim().is_empty()),
            "campo {field} deve ter description no OpenAPI"
        );
    }
    let status_desc = schema["properties"]["status"]["description"]
        .as_str()
        .unwrap();
    assert!(
        status_desc.contains("success") && status_desc.contains("failure"),
        "description de status deve nomear os valores canônicos: {status_desc}"
    );
}
