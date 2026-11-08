use std::fs;

#[test]
fn test_openapi_schema_generation_and_export() {
    let spec_yaml = gossnab::openapi_yaml().expect("Deve gerar YAML da OpenAPI com sucesso");
    assert!(
        spec_yaml.contains("openapi: 3."),
        "OpenAPI deve ser versão 3.x"
    );
    assert!(
        spec_yaml.contains("/api/v1/queue"),
        "Deve conter rota /api/v1/queue"
    );
    assert!(
        spec_yaml.contains("/api/v1/artifacts/pending-cd"),
        "Deve conter rota /pending-cd"
    );
    assert!(
        spec_yaml.contains("/api/v1/events/deployment"),
        "Deve conter rota /events/deployment"
    );
    assert!(
        spec_yaml.contains("StagingArtifact"),
        "Deve conter schema StagingArtifact"
    );

    // Valida paridade com o arquivo gravado em docs/openapi.yaml
    let disk_yaml = fs::read_to_string("docs/openapi.yaml")
        .expect("docs/openapi.yaml deve existir no repositório");
    assert_eq!(
        spec_yaml.trim(),
        disk_yaml.trim(),
        "docs/openapi.yaml deve estar em estrita paridade com o código"
    );
}

#[test]
fn test_fail_fast_unknown_fields_rejection() {
    // Valida que campos desconhecidos em StagingArtifact são sumariamente rejeitados
    let bad_json = r#"{
        "id": "550e8400-e29b-41d4-a716-446655440000",
        "app": "lauda",
        "version": "1.4.0",
        "channel": "stable",
        "commit_sha": "a1b2c3d4e5f67890abcdef1234567890abcdef12",
        "file_name": "lauda.tar.gz",
        "sha256": "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855",
        "staging_download_url": "https://gambi.2lp.in/pkg.tar.gz",
        "campo_desconhecido_hacker": "invalido"
    }"#;
    let res: Result<gossnab::models::StagingArtifact, _> = serde_json::from_str(bad_json);
    assert!(
        res.is_err(),
        "Deve rejeitar payloads com campos desconhecidos (fail-fast)"
    );
}
