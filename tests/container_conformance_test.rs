use axum::http::{Request, StatusCode};
use gossnab::app_router;
use std::fs;
use tower::ServiceExt;

#[test]
fn test_dockerfile_and_compose_manifest_conformance() {
    let dockerfile =
        fs::read_to_string("Dockerfile").expect("Dockerfile deve existir na raiz do repositorio");
    assert!(
        dockerfile.contains("AS builder"),
        "Dockerfile deve ser multi-stage"
    );
    assert!(
        dockerfile.contains("debian:bookworm-slim"),
        "Dockerfile deve utilizar debian:bookworm-slim na imagem de producao"
    );
    assert!(
        dockerfile.contains("rust:slim-bookworm AS builder"),
        "Dockerfile deve utilizar rust:slim-bookworm no estagio de builder"
    );
    assert!(
        dockerfile.contains("USER 1000:1000"),
        "Dockerfile deve exigir usuario 1000:1000 nao-root"
    );
    assert!(
        dockerfile.contains("openssh-client"),
        "Dockerfile deve instalar openssh-client para deploy SSH"
    );
    assert!(
        dockerfile.contains("ca-certificates"),
        "Dockerfile deve conter ca-certificates para TLS seguro"
    );
    assert!(
        dockerfile.contains("/usr/local/bin/kn"),
        "Dockerfile deve incluir o binario kn do Kombinat"
    );
    assert!(
        !dockerfile.contains("COPY --from=builder /app/target/release/gossnab /usr/local/bin/kn"),
        "Dockerfile nao deve mascarar o proprio binario gossnab como /usr/local/bin/kn"
    );
    assert!(
        !dockerfile.contains("api/packages/lumen/generic/kombinat/nightly/kn"),
        "Dockerfile nao deve baixar kn da rota aposentada Generic Packages da Gambi (gossnab#128)"
    );
    assert!(
        dockerfile.contains("ARG KN_REPO=lumenpink/kombinat")
            && dockerfile.contains("ARG KN_VERSION=v0.1.3")
            && dockerfile.contains("ARG KN_URL=")
            && dockerfile.contains("releases/download/"),
        "Dockerfile deve parametrizar e baixar o kn da release ancorada v0.1.3 do kombinat (gossnab#144)"
    );
    assert!(
        dockerfile.contains("ERR_ZIPALIGN_MISSING")
            && dockerfile.contains("/usr/local/bin/kn --version"),
        "Dockerfile deve executar /usr/local/bin/kn --version e falhar o build se ERR_ZIPALIGN_MISSING (kombinat#75) estiver ausente (gossnab#128)"
    );
    // Contrato gossnab#129 (kombinat#75): o kn alinha e assina o APK
    // dentro do contêiner na delivery mobile; zipalign, aapt2 e
    // apksigner explícitos na imagem, nunca resíduo da camada gravável.
    assert!(
        dockerfile.contains("zipalign aapt"),
        "Dockerfile deve instalar zipalign e aapt (aapt2) na linha de pacotes da imagem (kombinat#75)"
    );
    // E no estágio de produção, que é onde o kn roda — instalar só no
    // builder não entrega a ferramenta à delivery.
    let production_stage = dockerfile
        .split("FROM debian:bookworm-slim")
        .nth(1)
        .expect("Dockerfile deve ter o estagio de producao debian:bookworm-slim");
    assert!(
        production_stage.contains("zipalign aapt"),
        "zipalign e aapt devem estar instalados no estagio de producao, onde o kn roda (kombinat#75)"
    );
    // Contrato gossnab#139 (kombinat#97): a curadoria da Banca roda
    // a receita em python (scripts/banca_pipeline.py) de dentro do
    // kn — sem python3 no estágio de produção, o spawn morre em
    // ENOENT e a curadoria nunca fecha limpa.
    assert!(
        production_stage.contains("aapt python3"),
        "python3 deve estar instalado no estagio de producao, onde o kn roda a curadoria (gossnab#139)"
    );
    // Contrato gossnab#147 (banca#145, kombinat#110): o kn assina o
    // index-v1.jar da Pratilera com jarsigner dentro do contêiner.
    // jarsigner só existe no JDK — o JRE headless traz só java e
    // keytool; sem ele, a assinatura cai no fallback simulado do
    // kombinat e o jar é publicado sem assinar.
    assert!(
        production_stage.contains("git openjdk-17-jdk-headless build-essential"),
        "Dockerfile deve instalar openjdk-17-jdk-headless na linha de pacotes do estagio de producao: e o JDK que entrega o jarsigner da assinatura do index-v1.jar da Pratilera (gossnab#147)"
    );
    assert!(
        !production_stage.contains("openjdk-17-jre-headless"),
        "Dockerfile nao deve instalar openjdk-17-jre-headless no estagio de producao: o JRE nao traz jarsigner e a assinatura da Pratilera cai no fallback simulado (gossnab#147)"
    );
    assert!(
        production_stage.contains("ARG KN_SHA256=\"e3420ca84d3b1d8401c38a1d66f3173c01b342577fd5f6dc9656d4a28fe43fed\"")
            && production_stage.contains("curl -fsSL \"${KN_URL}\" -o /usr/local/bin/kn")
            && production_stage.contains("grep -qaF \"ERR_ZIPALIGN_MISSING\" /usr/local/bin/kn")
            && production_stage.contains("exit 1")
            && production_stage.contains("sha256sum -c"),
        "Aquisicao, guarda ERR_ZIPALIGN_MISSING (fail-closed) e verificacao SHA-256 do kn v0.1.3 devem rodar no estagio de producao (gossnab#144)"
    );
    assert!(
        dockerfile.contains("apksigner.jar") && dockerfile.contains("/usr/local/bin/apksigner"),
        "Dockerfile deve declarar o apksigner (jar + wrapper) da delivery mobile (kombinat#75)"
    );

    let compose = fs::read_to_string("compose.yaml")
        .expect("compose.yaml deve existir na raiz do repositorio");
    assert!(
        compose.contains("user: \"1000:1000\""),
        "compose.yaml deve declarar usuario 1000:1000"
    );
    assert!(
        compose.contains("/data"),
        "compose.yaml deve mapear volume /data para persistencia SQLite"
    );
    assert!(
        compose.contains(":ro"),
        "compose.yaml deve mapear chaves com protecao somente-leitura"
    );
    assert!(
        compose.contains("healthcheck:"),
        "compose.yaml deve configurar healthcheck"
    );
    assert!(
        compose.contains("/healthz"),
        "compose.yaml deve verificar a rota /healthz"
    );

    // Mutação: ENTRYPOINT deve apontar para gossnabd
    assert!(
        dockerfile.contains("ENTRYPOINT [\"/usr/local/bin/gossnabd\"]"),
        "Container deve executar gossnabd como ENTRYPOINT primario"
    );
    // Mutação: compose.yaml não deve conter segredos inline
    assert!(
        !compose.contains("TOKEN="),
        "compose.yaml não deve vazar tokens no manifesto"
    );
}

#[tokio::test]
async fn test_healthz_endpoint() {
    let app = app_router();
    let req = Request::builder()
        .uri("/healthz")
        .method("GET")
        .body(axum::body::Body::empty())
        .unwrap();

    let res = app.oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
}

#[test]
fn test_ci_docker_pipeline_conformance() {
    // Contrato novo (gossnab#110): a CI roda so no GitHub e a imagem e
    // publicada no GHCR do proprio repo; o workflow da forja nao existe.
    assert!(
        !std::path::Path::new(".forgejo/workflows/ci.yml").exists(),
        ".forgejo/workflows/ci.yml nao deve existir: a CI roda so no GitHub"
    );
    let ci_yaml = fs::read_to_string(".github/workflows/ci.yml")
        .expect(".github/workflows/ci.yml deve existir");

    assert!(
        ci_yaml.contains("build-and-publish-image:"),
        "Workflow deve conter o job build-and-publish-image"
    );
    assert!(
        ci_yaml.contains("ghcr.io/${{ github.repository }}"),
        "Workflow deve publicar a imagem no GHCR derivado do proprio repo"
    );
    assert!(
        ci_yaml.contains("docker build") && ci_yaml.contains("docker push"),
        "Workflow deve buildar e publicar a imagem"
    );
    assert!(
        !ci_yaml.contains("gambi.2lp.in"),
        "Workflow nao deve referenciar a infra da dona: publicacao e no GHCR do repo"
    );
    assert!(
        ci_yaml.contains("refs/heads/main"),
        "Workflow deve disparar em refs/heads/main"
    );
    assert!(
        !ci_yaml.contains("docker compose pull") && !ci_yaml.contains("id_obizero"),
        "Workflow não deve executar reset SSH direto de container (orquestração delegada ao Kombinat)"
    );
    let delivery =
        fs::read_to_string(".gost/delivery.toml").expect(".gost/delivery.toml deve existir");
    assert!(
        delivery.contains("[services]") && delivery.contains("obizero"),
        ".gost/delivery.toml deve declarar [services] com nó obizero para o Kombinat"
    );
}
