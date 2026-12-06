use clap::Parser;
use gossnab::cli::{Cli, Commands};
use gossnab::forges::{build_create_repo_payload, build_ssh_remote_url};
use gossnab::scaffold::{
    configure_git_origin, resolve_profile_url, scaffold_repository, ScaffoldOptions,
};
use tempfile::tempdir;

#[test]
fn test_scaffold_repository_gost_v3_rust_anatomy() {
    let dir = tempdir().expect("tempdir");
    let target = dir.path().join("meu-app");

    let opts = ScaffoldOptions {
        name: "meu-app".to_string(),
        lang: "rust".to_string(),
        license: "GPL-3.0".to_string(),
        target_dir: Some(target.clone()),
        profile_url: Some("lilya".to_string()),
        profile_version: Some("2.3.0".to_string()),
        desc: Some("Servico de demonstracao GOST".to_string()),
        site_type: Some("app".to_string()),
        owner: Some("lumen".to_string()),
        run_assemble: false,
        install_hooks: false,
        ..Default::default()
    };

    let path = scaffold_repository(&opts).expect("scaffold must succeed");
    assert_eq!(path, target);

    // 1. Ausência estrita de legado (.rules/ e GOSTVER)
    assert!(
        !target.join(".rules").exists(),
        ".rules legado não deve existir"
    );
    assert!(
        !target.join("GOSTVER").exists(),
        "GOSTVER legado não deve existir"
    );

    // 2. Presença dos artefatos GOST v3 e Lilya 2.3.0
    for rel in [
        ".git",
        ".gost/profile.toml",
        ".gost/metadata.json",
        ".gost/delivery.toml",
        ".cccprc",
        "VERSION",
        "CHANGELOG.md",
        "LICENSE",
        ".editorconfig",
        ".gitignore",
        "README.md",
        "site/_headers",
        "site/index.html",
        ".forgejo/workflows/ci.yml",
        "Cargo.toml",
        "src/lib.rs",
    ] {
        assert!(target.join(rel).exists(), "{} deve existir", rel);
    }

    // 3. Validar .gost/profile.toml (chaves na raiz, sem [profile])
    let prof_raw = std::fs::read_to_string(target.join(".gost/profile.toml")).unwrap();
    assert!(
        !prof_raw.contains("[profile]"),
        "não deve conter seção [profile]"
    );
    let prof_toml: toml::Value = toml::from_str(&prof_raw).expect("profile.toml válido");
    assert_eq!(
        prof_toml.get("url").and_then(|v| v.as_str()),
        Some("https://lilya.2lp.in")
    );
    assert_eq!(
        prof_toml.get("version").and_then(|v| v.as_str()),
        Some("2.3.0")
    );
    let langs = prof_toml
        .get("languages")
        .and_then(|v| v.as_array())
        .expect("languages array");
    assert_eq!(langs.len(), 1);
    assert_eq!(langs[0].as_str(), Some("rust"));

    // 4. Validar .gost/metadata.json
    let meta_raw = std::fs::read_to_string(target.join(".gost/metadata.json")).unwrap();
    let meta: serde_json::Value = serde_json::from_str(&meta_raw).expect("metadata.json válido");
    assert_eq!(
        meta.get("schema_version").and_then(|v| v.as_str()),
        Some("1.0.0")
    );
    assert_eq!(meta.get("slug").and_then(|v| v.as_str()), Some("meu-app"));
    assert_eq!(meta.get("site_type").and_then(|v| v.as_str()), Some("app"));
    assert!(meta.get("tags").and_then(|v| v.as_array()).is_some());

    // 5. Validar .gost/delivery.toml (presença ativa)
    let delivery = std::fs::read_to_string(target.join(".gost/delivery.toml")).unwrap();
    assert!(delivery.contains("[sites]"));
    assert!(!delivery.contains("\n[binaries]"));

    // 6. Validar .cccprc
    let cccprc = std::fs::read_to_string(target.join(".cccprc")).unwrap();
    assert!(cccprc.contains("primary_forge_domain = gambi.2lp.in"));
    assert!(cccprc.contains("primary_repo = meu-app"));

    // 7. Validar VERSION (sem prefixo 'v')
    let version = std::fs::read_to_string(target.join("VERSION")).unwrap();
    assert_eq!(version, "0.1.0-dev.1\n");
    assert!(!version.starts_with('v'));

    // 8. Validar README.md (<= 50 linhas e identidade transfeminista)
    let readme = std::fs::read_to_string(target.join("README.md")).unwrap();
    assert!(
        readme.lines().count() <= 50,
        "README.md excedeu 50 linhas: {}",
        readme.lines().count()
    );
    assert!(readme.contains("travesti"));
    assert!(readme.contains("lumen.pink"));

    // 9. Validar LICENSE (SPDX completo)
    let license = std::fs::read_to_string(target.join("LICENSE")).unwrap();
    assert!(license.contains("GNU GENERAL PUBLIC LICENSE"));

    // 10. Validar .gitignore Rust (não ignorar Cargo.lock)
    let gitignore = std::fs::read_to_string(target.join(".gitignore")).unwrap();
    assert!(!gitignore.contains("Cargo.lock"));
    assert!(gitignore.contains("/target/"));
    assert!(gitignore.contains(".antigravity/"));

    // 11. Validar Cargo.toml e src/lib.rs
    let cargo = std::fs::read_to_string(target.join("Cargo.toml")).unwrap();
    assert!(cargo.contains("edition = \"2024\""));
    assert!(cargo.contains("[profile.release]"));
    assert!(cargo.contains("license = \"GPL-3.0\""));
    let lib_rs = std::fs::read_to_string(target.join("src/lib.rs")).unwrap();
    assert!(lib_rs.contains("pub const VERSION: &str = env!(\"CARGO_PKG_VERSION\");"));

    // 12. Validar site/_headers e site/index.html
    let headers = std::fs::read_to_string(target.join("site/_headers")).unwrap();
    assert!(headers.contains("X-Frame-Options: DENY"));
    assert!(headers.contains("X-Content-Type-Options: nosniff"));
    let index_html = std::fs::read_to_string(target.join("site/index.html")).unwrap();
    assert!(index_html.contains("travesti.2lp.in"));
    assert!(index_html.contains("lumen.pink"));

    // 13. Validar .forgejo/workflows/ci.yml
    let ci = std::fs::read_to_string(target.join(".forgejo/workflows/ci.yml")).unwrap();
    assert!(ci.contains("cancel-in-progress: true"));
    assert!(ci.contains("fmt --check"));
    assert!(ci.contains("-D warnings"));
    assert!(!ci.contains("https://github.com/"));
}

#[test]
fn test_scaffold_supports_python_ts_and_shell_stacks() {
    let dir = tempdir().expect("tempdir");

    // Python
    let py_dir = dir.path().join("py-app");
    scaffold_repository(&ScaffoldOptions {
        name: "py-app".to_string(),
        lang: "python".to_string(),
        target_dir: Some(py_dir.clone()),
        run_assemble: false,
        install_hooks: false,
        ..Default::default()
    })
    .expect("python scaffold");
    assert!(py_dir.join("pyproject.toml").is_file());
    assert!(py_dir.join("src/py_app/__init__.py").is_file());

    // TypeScript
    let ts_dir = dir.path().join("ts-app");
    scaffold_repository(&ScaffoldOptions {
        name: "ts-app".to_string(),
        lang: "ts".to_string(),
        target_dir: Some(ts_dir.clone()),
        run_assemble: false,
        install_hooks: false,
        ..Default::default()
    })
    .expect("ts scaffold");
    assert!(ts_dir.join("package.json").is_file());
    assert!(ts_dir.join("src/index.ts").is_file());

    // Shell
    let sh_dir = dir.path().join("sh-app");
    scaffold_repository(&ScaffoldOptions {
        name: "sh-app".to_string(),
        lang: "shell".to_string(),
        target_dir: Some(sh_dir.clone()),
        run_assemble: false,
        install_hooks: false,
        ..Default::default()
    })
    .expect("shell scaffold");
    assert!(sh_dir.join("bin/sh-app.sh").is_file());
}

#[test]
fn test_cli_parsing_new_and_init_extended_flags() {
    let cli = Cli::try_parse_from([
        "gossnab",
        "new",
        "projeto-x",
        "-l",
        "python",
        "--license",
        "Apache-2.0",
        "--desc",
        "Projeto de teste",
        "--profile",
        "kollontai",
        "--profile-version",
        "2.2.0",
        "--owner",
        "lumen",
        "--no-assemble",
        "--no-hooks",
    ])
    .expect("parse new");
    match cli.command {
        Some(Commands::New(n)) => {
            assert_eq!(n.name, "projeto-x");
            assert_eq!(n.lang, "python");
            assert_eq!(n.license, "Apache-2.0");
            assert_eq!(n.desc.as_deref(), Some("Projeto de teste"));
            assert_eq!(n.profile.as_deref(), Some("kollontai"));
            assert_eq!(n.profile_version.as_deref(), Some("2.2.0"));
            assert_eq!(n.owner.as_deref(), Some("lumen"));
            assert!(n.no_assemble);
            assert!(n.no_hooks);
        }
        _ => panic!("Expected Commands::New"),
    }

    let cli_init = Cli::try_parse_from(["gossnab", "init", "projeto-y"]).expect("parse init");
    match cli_init.command {
        Some(Commands::New(n)) => {
            assert_eq!(n.name, "projeto-y");
            assert_eq!(n.lang, "rust");
            assert_eq!(n.license, "GPL-3.0");
            assert!(!n.no_assemble);
            assert!(!n.no_hooks);
        }
        _ => panic!("Expected Commands::New from alias init"),
    }
}

#[test]
fn test_mutation_scaffold_rejects_non_empty_dir() {
    let dir = tempdir().expect("tempdir");
    let target = dir.path().join("ocupado");
    std::fs::create_dir_all(&target).unwrap();
    std::fs::write(target.join("README.md"), "ocupado").unwrap();

    let res = scaffold_repository(&ScaffoldOptions {
        name: "ocupado".to_string(),
        target_dir: Some(target),
        run_assemble: false,
        install_hooks: false,
        ..Default::default()
    });
    assert!(
        res.is_err(),
        "deve falhar quando diretório destino não está vazio"
    );
}

#[test]
fn test_mutation_profile_alias_resolution() {
    assert_eq!(resolve_profile_url("lilya"), "https://lilya.2lp.in");
    assert_eq!(resolve_profile_url("lumen"), "https://lilya.2lp.in");
    assert_eq!(resolve_profile_url("kollontai"), "https://kollontai.2lp.in");
    assert_eq!(
        resolve_profile_url("https://lilya.2lp.in/profile.md"),
        "https://lilya.2lp.in"
    );
}

#[test]
fn test_cli_parses_remote_and_private_flags_and_helpers() {
    let cli = Cli::try_parse_from(["gossnab", "new", "demo", "--remote", "--private"])
        .expect("parse --remote --private");
    match cli.command {
        Some(Commands::New(n)) => {
            assert_eq!(n.name, "demo");
            assert!(n.remote);
            assert!(n.private);
        }
        _ => panic!("Expected Commands::New"),
    }

    let payload = build_create_repo_payload("demo", "desc", true);
    assert_eq!(payload["name"], "demo");
    assert_eq!(payload["description"], "desc");
    assert_eq!(payload["private"], true);
    assert_eq!(payload["auto_init"], false);

    assert_eq!(
        build_ssh_remote_url("gambi.2lp.in", "lumen", "demo"),
        "git@gambi.2lp.in:lumen/demo.git"
    );
}

#[test]
fn test_configure_git_origin_sets_and_updates_idempotently() {
    let dir = tempdir().expect("tempdir");
    let root = dir.path().join("remote-origin-repo");
    std::fs::create_dir_all(&root).unwrap();
    let status = std::process::Command::new("git")
        .args(["init", "-q"])
        .current_dir(&root)
        .status()
        .unwrap();
    assert!(status.success());

    configure_git_origin(&root, "git@gambi.2lp.in:lumen/demo.git").unwrap();
    let first = std::process::Command::new("git")
        .args(["remote", "get-url", "origin"])
        .current_dir(&root)
        .output()
        .unwrap();
    assert_eq!(
        String::from_utf8_lossy(&first.stdout).trim(),
        "git@gambi.2lp.in:lumen/demo.git"
    );

    configure_git_origin(&root, "git@gambi.2lp.in:lumen/demo-v2.git").unwrap();
    let second = std::process::Command::new("git")
        .args(["remote", "get-url", "origin"])
        .current_dir(&root)
        .output()
        .unwrap();
    assert_eq!(
        String::from_utf8_lossy(&second.stdout).trim(),
        "git@gambi.2lp.in:lumen/demo-v2.git"
    );
}
