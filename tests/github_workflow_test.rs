use std::fs;
use std::path::Path;

// Contrato: docs/dev/ci-e-espelho-github.md
// O GitHub e o executor unico da CI: checks + publicacao da imagem no
// GHCR do proprio repo. O .forgejo/workflows/ foi removido (gossnab#110)
// e a publicacao nasce desacoplada (decisao 2026-12-21): nome de imagem
// derivado do contexto do repo, nenhum endereco da infra da dona.

#[test]
fn test_github_workflow_is_the_only_workflow() {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));

    assert!(
        manifest_dir.join(".github/workflows/ci.yml").is_file(),
        ".github/workflows/ci.yml deve existir (workflow unico de CI)"
    );
    assert!(
        !manifest_dir.join(".forgejo/workflows/ci.yml").exists(),
        ".forgejo/workflows/ci.yml nao deve existir: a CI roda so no GitHub"
    );
}

#[test]
fn test_github_workflow_checks_and_publish_contract() {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let content = fs::read_to_string(manifest_dir.join(".github/workflows/ci.yml"))
        .expect("ler .github/workflows/ci.yml");

    assert!(
        content.contains("runs-on: ubuntu-latest"),
        "workflow do GitHub deve usar 'runs-on: ubuntu-latest'"
    );
    assert!(
        content.contains("github.server_url == 'https://github.com'"),
        "jobs devem ter guarda de server_url pra serem no-op se a Forgejo ler o arquivo"
    );

    // Checks canonicos, no workflow unico.
    for cmd in [
        "cargo fmt --check",
        "cargo clippy --all-targets -- -D warnings",
        "cargo test --all-targets",
        "cccp check --strict",
    ] {
        assert!(
            content.contains(cmd),
            "workflow deve conter o comando de check '{cmd}'"
        );
    }

    // Publicacao desacoplada: imagem derivada do proprio repo, GHCR,
    // autenticacao com o token do run, so a partir de main/tag.
    for needle in [
        "build-and-publish-image:",
        "docker build",
        "docker push",
        "ghcr.io/${{ github.repository }}",
        "packages: write",
        "secrets.GITHUB_TOKEN",
        "refs/heads/main",
    ] {
        assert!(
            content.contains(needle),
            "workflow deve conter '{needle}'"
        );
    }

    // Nenhum endereco da infra dela, nenhum segredo alem do GITHUB_TOKEN,
    // nenhum caminho de publicacao antigo (registro interno, marker).
    for forbidden in [
        "gambi.2lp.in",
        "crates.2lp.in",
        "GAMBI",
        "GIT_2LP_TOKEN",
        "cargo publish",
        "release.json",
    ] {
        assert!(
            !content.contains(forbidden),
            "workflow do GitHub nao deve conter '{forbidden}'"
        );
    }
    assert_eq!(
        content.matches("secrets.").count(),
        content.matches("secrets.GITHUB_TOKEN").count(),
        "o unico segredo referenciado deve ser o GITHUB_TOKEN do run"
    );
}
