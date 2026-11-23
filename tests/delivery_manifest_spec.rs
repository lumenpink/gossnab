use std::fs;
use std::path::Path;

#[test]
fn test_gossnab_delivery_manifest_exists_and_declares_targets() {
    let manifest_path = Path::new(".gost/delivery.toml");
    assert!(manifest_path.exists(), ".gost/delivery.toml deve existir");

    let content = fs::read_to_string(manifest_path).unwrap();
    assert!(
        !content.contains("[binaries]"),
        ".gost/delivery.toml nao deve conter a seção [binaries] para servicos puros"
    );
    assert!(
        content.contains("[services]"),
        ".gost/delivery.toml deve conter a seção [services]"
    );
}

#[test]
fn test_mutation_gossnab_delivery_manifest_fields() {
    let manifest_path = Path::new(".gost/delivery.toml");
    let content = fs::read_to_string(manifest_path).unwrap();
    assert!(content.contains("stack = \"gossnab\""));
    assert!(content.contains("node = \"obizero\""));
    assert!(content.contains("healthz = \"http://127.0.0.1:8080/api/v1/healthz\""));
}
