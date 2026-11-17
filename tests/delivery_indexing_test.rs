use gossnab::catalog::scan_workspace;
use std::fs;
use tempfile::tempdir;

#[test]
fn test_scan_workspace_detects_delivery_toml_targets() {
    let ws = tempdir().unwrap();

    // Repo 1: possui .gost/delivery.toml com sites e binaries
    let repo1 = ws.path().join("matraca");
    fs::create_dir_all(repo1.join(".git")).unwrap();
    fs::create_dir_all(repo1.join(".gost")).unwrap();
    fs::write(
        repo1.join(".gost/delivery.toml"),
        r#"
[sites]
domain = "matraca.2lp.in"

[binaries]
platforms = ["x86_64-linux"]
"#,
    )
    .unwrap();

    // Repo 2: sem delivery.toml
    let repo2 = ws.path().join("legado");
    fs::create_dir_all(repo2.join(".git")).unwrap();

    let entries = scan_workspace(ws.path()).expect("scan workspace must succeed");
    assert_eq!(entries.len(), 2);

    let e1 = entries.iter().find(|e| e.slug == "matraca").unwrap();
    assert!(e1.has_delivery, "matraca deve ter has_delivery = true");
    assert!(e1.delivery_targets.contains(&"sites".to_string()));
    assert!(e1.delivery_targets.contains(&"binaries".to_string()));

    let e2 = entries.iter().find(|e| e.slug == "legado").unwrap();
    assert!(!e2.has_delivery, "legado não deve ter has_delivery");
    assert!(e2.delivery_targets.is_empty());
}

#[test]
fn test_resolve_kn_dispatch_arguments_with_delivery_toml() {
    let ws = tempdir().unwrap();
    let repo = ws.path().join("travesti");
    fs::create_dir_all(repo.join(".git")).unwrap();
    fs::create_dir_all(repo.join(".gost")).unwrap();
    fs::write(repo.join(".gost/delivery.toml"), "[sites]\n").unwrap();

    let args = gossnab::catalog::build_kn_dispatch_args(ws.path(), "travesti", "1.0.0", "stable");

    assert_eq!(args[0], "delivery");
    assert_eq!(args[1], repo.to_string_lossy());
    assert_eq!(args[2], "--channel");
    assert_eq!(args[3], "stable");
    assert_eq!(args[4], "--version");
    assert_eq!(args[5], "1.0.0");
}

#[test]
fn test_mutation_kn_dispatch_fallback_without_delivery_toml() {
    let ws = tempdir().unwrap();
    let repo = ws.path().join("legado-sem-delivery");
    fs::create_dir_all(repo.join(".git")).unwrap();

    let args = gossnab::catalog::build_kn_dispatch_args(
        ws.path(),
        "legado-sem-delivery",
        "2.0.0",
        "nightly",
    );

    assert_eq!(args[0], "dispatch");
    assert_eq!(args[1], "legado-sem-delivery");
    assert_eq!(args[2], "2.0.0");
    assert_eq!(args[3], "--channel");
    assert_eq!(args[4], "nightly");
}

#[test]
fn test_mutation_root_delivery_toml_detection() {
    let ws = tempdir().unwrap();
    let repo = ws.path().join("root-delivery-app");
    fs::create_dir_all(repo.join(".git")).unwrap();
    fs::write(repo.join("delivery.toml"), "[mobile]\n").unwrap();

    let entries = scan_workspace(ws.path()).expect("scan workspace");
    let entry = entries
        .iter()
        .find(|e| e.slug == "root-delivery-app")
        .unwrap();
    assert!(entry.has_delivery);
    assert!(entry.delivery_targets.contains(&"mobile".to_string()));
}
