//! Testes da notificação explícita de CI pronta (gossnab#111 —
//! contrato em docs/api-and-contracts.md §4.2.1; autenticação OIDC
//! do gossnab#119).
//!
//! Aceite coberto: POST com token OIDC válido do GitHub Actions
//! (repo/SHA/workflow coerentes com o manifesto) gera exatamente um
//! despacho com o SHA do payload; token inválido, expirado, de outro
//! repo/SHA/workflow, replay ou ausente é recusado com o erro
//! nomeado `ERR_CI_READY_OIDC_*`, sem despacho; o HMAC antigo não é
//! aceito como fallback; SHA malformado, repo fora do catálogo e
//! manifesto vazio/malformado não geram despacho; notify duplicado
//! não duplica; a recuperação pelo manifesto publicado produz o
//! mesmo despacho único.

use axum::http::StatusCode;
use gossnab::db::Database;
use gossnab::github_webhook::{
    check_oidc_manifest_binding, decide_ci_ready_dispatch, handle_ci_ready_webhook,
    parse_ci_ready_notification, process_ci_ready_notification, recover_ci_ready_notification,
    validate_github_oidc_token, CiReadyDecision, GithubJwksCache, IgnoreReason, JwksSource,
    CI_READY_OIDC_AUDIENCE,
};
use gossnab::models::{AppState, RepoEntry};
use ring::rand::SystemRandom;
use ring::signature::{RsaKeyPair, RSA_PKCS1_SHA256};
use std::sync::Arc;
use tempfile::tempdir;

const SHA: &str = "0123456789abcdef0123456789abcdef01234567";
const DIGEST: &str = "sha256:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
/// Instante fixo dos testes OIDC (2027-01-15): os tokens são
/// cunhados em volta dele, sem relógio real.
const NOW: i64 = 1_800_000_000;
const TEST_KID: &str = "gossnab-test-key-1";
const TEST_JWKS_N: &str = "lJTeQbBF13UEDOFnGbgh-mqC_3zatIpZ0U3AvLGgnCTY_GJeZixl5yAtxzC7tYXp875ZIzG_UvhwJdfUTx6I1BtMZzT_klVNvVUFTOPz5iEOF1JPy7KQXtjYlfoLBmlQgnkaiBLthvl0WYyJcdaajPPOudGbgqpRuj7GtFzXISpjrnq_AHXy_Y0TTKl-DfVMo-sBUBCVX656-fILD6VNnh_IFVQLyadceoe7uLNgusJ0yVhWA0ITM7JGMxNoiP8FAO6YDpqMrcUSrZSnh92wPpnW5hW9E83mmKiy6rMX8ZtePSxyFgFiMi2H5VEbJiXxRomIliqaEbqYbJsjylpkCw";
/// Chave privada RSA de TESTE (PKCS#8 DER em base64), gerada só
/// pra esta suíte; o par público é o JWKS abaixo. Não protege nada.
const TEST_KEY_PKCS8_B64: &str = "MIIEowIBAAKCAQEAlJTeQbBF13UEDOFnGbgh+mqC/3zatIpZ0U3AvLGgnCTY/GJeZixl5yAtxzC7tYXp875ZIzG/UvhwJdfUTx6I1BtMZzT/klVNvVUFTOPz5iEOF1JPy7KQXtjYlfoLBmlQgnkaiBLthvl0WYyJcdaajPPOudGbgqpRuj7GtFzXISpjrnq/AHXy/Y0TTKl+DfVMo+sBUBCVX656+fILD6VNnh/IFVQLyadceoe7uLNgusJ0yVhWA0ITM7JGMxNoiP8FAO6YDpqMrcUSrZSnh92wPpnW5hW9E83mmKiy6rMX8ZtePSxyFgFiMi2H5VEbJiXxRomIliqaEbqYbJsjylpkCwIDAQABAoIBAASJC9XfNaXBZ2CUeZb8QWupNh9h8N6PIcJU8OvEyzPMKCQ9q6TtkmmpvqjHrbQ1HAnvQIH2tk/BlGtQGVBaSHQjrseOYVK9K/wcQDPEk+2pG7V4iHkEJvCsF5Dpu97z5Xmy4hxgSBDEM55Ci9/B5Sic9JPeAPCa2rmGMFzRt1T5uLIXkzkt3EIwRmejyArMmulsd2DZMBo5g69nmezj2sESIkptlMo4vqZDK3advX96RsvSeJASZu2arJa5sdvwsNfaPgMKKHVBMVQy8x4iQd5HkSbK8kClr9NJmd7uGe0hWm+S+IvxmIA4XdXcILMveNJPkWD99zhhApYQ/rJt4cECgYEAw0ODr+EB0TmD00SGRjPAPJLgIbkz7vRj7O8RQ114fDmwqD2fDnsJ96hZ2FFzrb3QyGckVzeqiTQGuXbs8uKzZExmniV3n0nuQqtN+QfaOSVP/ppCCZYieEvQIQGCND0G88q6QKdtOajfdpJFtiCGTriYrueytMWo3pAQrlEJIGECgYEAwswi9ILMh2KF2en7JP328Lxc+GI+stSiVAxZ99xdeZ1GkkC1x9UPYWqFXqG/btICUS3wppsHCzAi6aQu+/8n4AGpHurujtXjXT8Pddu6if7JHIsmsDCqPFgLVAiJ6CVsE08F6AfaCGnvY2R8v0cSM5S5fvs9jopceTw9RaCFi+sCgYAzKDMOFzM0r47cAO304oYQ2KIj87OpfRnY72Fkds6kLTEdQtezIYUg/1halixqbnqOpocc2paxT5IbcQ7vK3m4Y1PXRxWqA+KKUPsirW383suwdpWqkU0Cm0ox+4UzTnHN2WUmnza8joPNOtFMwASwByjpWga12bs+ZBwar1xmwQKBgDUahWT2y18VArxXRvncqhcSop2r2r/Rq7cR7uzdDDZ9I6H3NhcWBC1gZp9XpOJHKg6LYZFprc/k/X+IHK7h7jLpAPvGu+YAdQ0UhdhxYDcCWD0JyjA59A6jSeNMuJuqp/3Tix6oFU454uLLoB5c959MKg1t3GghW/hI7cMvcXilAoGBAI8XwmhKAINsQg75VFFGTArDZld7leCsAh0A85SXtLsgchgCEwizRZUOYFCDSO/hI/ws/3KuuzhyFq+UZmSXKqqcTWnQuhoOJZT84CKcStLS2sd7wCqSeRoGCl1w0jUugWCxJnc5w7rrhQEEqKRlHNbE+Hr9g0VsrMQxtaXdSrHd";

fn crate_manifest() -> serde_json::Value {
    serde_json::json!({
        "repo": "lumenpink/cccp",
        "sha": SHA,
        "artifacts": [
            {"type": "crate", "name": "cccp", "version": "3.2.2",
             "location": "https://gambi.2lp.in/api/packages/lumen/cargo/package/cccp/3.2.2",
             "digest": DIGEST}
        ]
    })
}

fn delivery_manifest() -> serde_json::Value {
    serde_json::json!({
        "repo": "lumenpink/cccp",
        "sha": SHA,
        "artifacts": [
            {"type": "apk", "name": "cccp", "version": "0.4.0",
             "location": "https://artifacts.2lp.in/cccp/cccp-0.4.0.apk",
             "digest": DIGEST},
            {"type": "binary", "name": "cccp", "version": "0.4.0",
             "location": "https://artifacts.2lp.in/cccp/cccp-0.4.0-linux.tar.gz",
             "digest": DIGEST}
        ]
    })
}

// ---------- Fixtures OIDC ----------

fn b64_decode(s: &str) -> Vec<u8> {
    let mut vals = Vec::new();
    for c in s.chars() {
        let v = match c {
            'A'..='Z' => c as u32 - 'A' as u32,
            'a'..='z' => c as u32 - 'a' as u32 + 26,
            '0'..='9' => c as u32 - '0' as u32 + 52,
            '+' | '-' => 62,
            '/' | '_' => 63,
            '=' => break,
            _ => continue,
        };
        vals.push(v);
    }
    let mut out = Vec::new();
    for chunk in vals.chunks(4) {
        if chunk.len() < 2 {
            break;
        }
        let n = chunk.iter().fold(0u32, |acc, &v| (acc << 6) | v);
        let n = n << (6 * (4 - chunk.len()));
        out.push((n >> 16) as u8);
        if chunk.len() > 2 {
            out.push((n >> 8) as u8);
        }
        if chunk.len() > 3 {
            out.push(n as u8);
        }
    }
    out
}

fn b64url_encode(data: &[u8]) -> String {
    const ALPHA: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::new();
    for chunk in data.chunks(3) {
        let b = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        let n = ((b[0] as u32) << 16) | ((b[1] as u32) << 8) | b[2] as u32;
        out.push(ALPHA[(n >> 18) as usize & 63] as char);
        out.push(ALPHA[(n >> 12) as usize & 63] as char);
        if chunk.len() > 1 {
            out.push(ALPHA[(n >> 6) as usize & 63] as char);
        }
        if chunk.len() > 2 {
            out.push(ALPHA[n as usize & 63] as char);
        }
    }
    out
}

fn test_key_pair() -> RsaKeyPair {
    let der = b64_decode(TEST_KEY_PKCS8_B64);
    RsaKeyPair::from_der(&der).expect("chave de teste válida")
}

fn test_jwks() -> serde_json::Value {
    serde_json::json!({
        "keys": [{
            "kty": "RSA", "kid": TEST_KID, "use": "sig", "alg": "RS256",
            "n": TEST_JWKS_N, "e": "AQAB"
        }]
    })
}

/// Fonte de JWKS de teste: devolve sempre o mesmo documento.
struct StaticJwks(serde_json::Value);

impl JwksSource for StaticJwks {
    fn jwks(&self, _force_refresh: bool) -> Result<serde_json::Value, String> {
        Ok(self.0.clone())
    }
}

/// Fonte de JWKS fora do ar: o receptor não valida o que não lê.
struct FailingJwks;

impl JwksSource for FailingJwks {
    fn jwks(&self, _force_refresh: bool) -> Result<serde_json::Value, String> {
        Err("rede indisponível".to_string())
    }
}

fn mint_token(claims: &serde_json::Value) -> String {
    mint_token_with_kid(claims, TEST_KID)
}

fn mint_token_with_kid(claims: &serde_json::Value, kid: &str) -> String {
    let header = serde_json::json!({"alg": "RS256", "typ": "JWT", "kid": kid});
    let signing_input = format!(
        "{}.{}",
        b64url_encode(&serde_json::to_vec(&header).unwrap()),
        b64url_encode(&serde_json::to_vec(claims).unwrap())
    );
    let key = test_key_pair();
    let rng = SystemRandom::new();
    let mut sig = vec![0u8; key.public().modulus_len()];
    key.sign(&RSA_PKCS1_SHA256, &rng, signing_input.as_bytes(), &mut sig)
        .expect("assina");
    format!("{}.{}", signing_input, b64url_encode(&sig))
}

/// Claims íntegros de um run do Actions pro manifesto de teste.
fn oidc_claims() -> serde_json::Value {
    serde_json::json!({
        "iss": "https://token.actions.githubusercontent.com",
        "aud": CI_READY_OIDC_AUDIENCE,
        "iat": NOW - 60,
        "exp": NOW + 600,
        "jti": "jti-teste-1",
        "repository": "lumenpink/cccp",
        "repository_owner": "lumenpink",
        "sha": SHA,
        "ref": "refs/heads/main",
        "ref_type": "branch",
        "event_name": "push",
        "workflow_ref": "lumenpink/cccp/.github/workflows/ci.yml@refs/heads/main",
        "job_workflow_ref": "lumenpink/cccp/.github/workflows/ci.yml@refs/heads/main",
        "sub": "repo:lumenpink/cccp:ref:refs/heads/main"
    })
}

fn bearer(claims: &serde_json::Value) -> String {
    format!("Bearer {}", mint_token(claims))
}

fn body_of(payload: &serde_json::Value) -> Vec<u8> {
    serde_json::to_vec(payload).expect("json")
}

// ---------- Parse / validação na borda ----------

#[test]
fn parse_valid_manifests() {
    let f = parse_ci_ready_notification(&crate_manifest()).expect("manifesto de crate válido");
    assert_eq!(f.repo_full_name, "lumenpink/cccp");
    assert_eq!(f.owner, "lumenpink");
    assert_eq!(f.repo, "cccp");
    assert_eq!(f.sha, SHA);
    assert_eq!(f.artifacts.len(), 1);
    assert!(f.has_crate());
    assert_eq!(f.delivery_version(), None);

    let f = parse_ci_ready_notification(&delivery_manifest()).expect("manifesto de entrega válido");
    assert!(!f.has_crate());
    assert_eq!(f.delivery_version(), Some("0.4.0"));
}

#[test]
fn parse_rejects_with_named_errors() {
    let mut bad = crate_manifest();
    bad["repo"] = serde_json::json!("sem-barra");
    assert_eq!(
        parse_ci_ready_notification(&bad).unwrap_err(),
        "ERR_CI_READY_REPO_INVALID"
    );

    // Cada condição da validação de repo isolada.
    for repo in [
        "dono/",
        "/repo",
        "dono/repo/extra",
        "do no/repo",
        "dono/re po",
    ] {
        let mut bad = crate_manifest();
        bad["repo"] = serde_json::json!(repo);
        assert_eq!(
            parse_ci_ready_notification(&bad).unwrap_err(),
            "ERR_CI_READY_REPO_INVALID",
            "repo {:?}",
            repo
        );
    }

    let mut bad = crate_manifest();
    bad["sha"] = serde_json::json!("0123456");
    assert_eq!(
        parse_ci_ready_notification(&bad).unwrap_err(),
        "ERR_CI_READY_SHA_INVALID"
    );

    let mut bad = crate_manifest();
    bad["artifacts"] = serde_json::json!([]);
    assert_eq!(
        parse_ci_ready_notification(&bad).unwrap_err(),
        "ERR_CI_READY_MANIFEST_EMPTY"
    );

    // Tipo desconhecido.
    let mut bad = crate_manifest();
    bad["artifacts"][0]["type"] = serde_json::json!("iso");
    let err = parse_ci_ready_notification(&bad).unwrap_err();
    assert!(
        err.starts_with("ERR_CI_READY_ARTIFACT_INVALID"),
        "erro nomeado: {}",
        err
    );

    // Digest fora da forma sha256:<64 hex>.
    let mut bad = crate_manifest();
    bad["artifacts"][0]["digest"] = serde_json::json!("abc123");
    let err = parse_ci_ready_notification(&bad).unwrap_err();
    assert!(err.starts_with("ERR_CI_READY_ARTIFACT_INVALID"), "{}", err);

    // Digest com o comprimento certo mas sem ser hexadecimal.
    let mut bad = crate_manifest();
    bad["artifacts"][0]["digest"] = serde_json::json!(format!("sha256:{}", "g".repeat(64)));
    let err = parse_ci_ready_notification(&bad).unwrap_err();
    assert!(err.starts_with("ERR_CI_READY_ARTIFACT_INVALID"), "{}", err);

    // Digest hexadecimal mas curto demais.
    let mut bad = crate_manifest();
    bad["artifacts"][0]["digest"] = serde_json::json!(format!("sha256:{}", "a".repeat(32)));
    let err = parse_ci_ready_notification(&bad).unwrap_err();
    assert!(err.starts_with("ERR_CI_READY_ARTIFACT_INVALID"), "{}", err);

    // Location que não é URL http(s).
    let mut bad = crate_manifest();
    bad["artifacts"][0]["location"] = serde_json::json!("arquivo-local.apk");
    let err = parse_ci_ready_notification(&bad).unwrap_err();
    assert!(err.starts_with("ERR_CI_READY_ARTIFACT_INVALID"), "{}", err);

    // Versões de entrega divergentes na mesma notificação.
    let mut bad = delivery_manifest();
    bad["artifacts"][1]["version"] = serde_json::json!("0.5.0");
    let err = parse_ci_ready_notification(&bad).unwrap_err();
    assert!(err.starts_with("ERR_CI_READY_ARTIFACT_INVALID"), "{}", err);
}

// ---------- Decisão pura ----------

#[test]
fn decide_matrix_ci_ready() {
    let f = parse_ci_ready_notification(&crate_manifest()).unwrap();
    match decide_ci_ready_dispatch(&f, true, false) {
        CiReadyDecision::Dispatch { app, kind, kn_args } => {
            assert_eq!(app, "cccp");
            assert_eq!(kind, "publish-dev");
            assert_eq!(
                kn_args,
                vec![
                    "publish".to_string(),
                    "crate".to_string(),
                    "--repo".to_string(),
                    "lumenpink/cccp".to_string(),
                    "--sha".to_string(),
                    SHA.to_string(),
                ]
            );
        }
        other => panic!("esperava Dispatch, veio {:?}", other),
    }
    assert_eq!(
        decide_ci_ready_dispatch(&f, false, false),
        CiReadyDecision::Ignore(IgnoreReason::UnknownRepo)
    );
    assert_eq!(
        decide_ci_ready_dispatch(&f, true, true),
        CiReadyDecision::Ignore(IgnoreReason::AlreadyDispatched)
    );

    let f = parse_ci_ready_notification(&delivery_manifest()).unwrap();
    match decide_ci_ready_dispatch(&f, true, false) {
        CiReadyDecision::Dispatch { app, kind, kn_args } => {
            assert_eq!(app, "cccp");
            assert_eq!(kind, "cd");
            assert_eq!(
                kn_args,
                vec![
                    "delivery".to_string(),
                    "--app".to_string(),
                    "cccp".to_string(),
                    "--channel".to_string(),
                    "dev".to_string(),
                    "--version".to_string(),
                    "0.4.0".to_string(),
                ]
            );
        }
        other => panic!("esperava Dispatch, veio {:?}", other),
    }
}

// ---------- Validação OIDC (pura, sobre o JWKS injetado) ----------

#[test]
fn oidc_valid_token_yields_claims() {
    let token = mint_token(&oidc_claims());
    let claims = validate_github_oidc_token(&token, &test_jwks(), CI_READY_OIDC_AUDIENCE, NOW)
        .expect("válido");
    assert_eq!(claims.repository, "lumenpink/cccp");
    assert_eq!(claims.sha, SHA);
    assert_eq!(claims.jti, "jti-teste-1");
    assert_eq!(claims.event_name, "push");
    assert_eq!(claims.exp, NOW + 600);
}

#[test]
fn oidc_validation_refusals_are_named() {
    let jwks = test_jwks();
    let validate = |claims: &serde_json::Value| {
        validate_github_oidc_token(&mint_token(claims), &jwks, CI_READY_OIDC_AUDIENCE, NOW)
            .unwrap_err()
    };

    // Emissor errado.
    let mut c = oidc_claims();
    c["iss"] = serde_json::json!("https://example.com");
    assert_eq!(validate(&c), "ERR_CI_READY_OIDC_ISSUER_INVALID");

    // Audiência errada.
    let mut c = oidc_claims();
    c["aud"] = serde_json::json!("outra.2lp.in");
    assert_eq!(validate(&c), "ERR_CI_READY_OIDC_AUDIENCE_INVALID");

    // Expirado.
    let mut c = oidc_claims();
    c["exp"] = serde_json::json!(NOW - 1);
    assert_eq!(validate(&c), "ERR_CI_READY_OIDC_EXPIRED");

    // iat no futuro (token ainda não válido).
    let mut c = oidc_claims();
    c["iat"] = serde_json::json!(NOW + 3600);
    c["exp"] = serde_json::json!(NOW + 7200);
    assert_eq!(validate(&c), "ERR_CI_READY_OIDC_EXPIRED");

    // kid desconhecido do JWKS.
    let token = mint_token_with_kid(&oidc_claims(), "kid-que-nao-existe");
    assert_eq!(
        validate_github_oidc_token(&token, &jwks, CI_READY_OIDC_AUDIENCE, NOW).unwrap_err(),
        "ERR_CI_READY_OIDC_UNKNOWN_KID"
    );

    // Payload adulterado depois da assinatura.
    let token = mint_token(&oidc_claims());
    let mut parts: Vec<&str> = token.split('.').collect();
    let mut forged = oidc_claims();
    forged["repository"] = serde_json::json!("lumenpink/invasor");
    let forged_payload = b64url_encode(&serde_json::to_vec(&forged).unwrap());
    let tampered = {
        parts[1] = &forged_payload;
        parts.join(".")
    };
    assert_eq!(
        validate_github_oidc_token(&tampered, &jwks, CI_READY_OIDC_AUDIENCE, NOW).unwrap_err(),
        "ERR_CI_READY_OIDC_SIGNATURE_INVALID"
    );

    // Formas malformadas: sem 3 partes, header sem alg RS256.
    assert_eq!(
        validate_github_oidc_token("nao-e-jwt", &jwks, CI_READY_OIDC_AUDIENCE, NOW).unwrap_err(),
        "ERR_CI_READY_OIDC_MALFORMED"
    );
    let header = serde_json::json!({"alg": "HS256", "typ": "JWT", "kid": TEST_KID});
    let hs = format!(
        "{}.{}.{}",
        b64url_encode(&serde_json::to_vec(&header).unwrap()),
        b64url_encode(&serde_json::to_vec(&oidc_claims()).unwrap()),
        b64url_encode(b"assinatura-qualquer")
    );
    assert_eq!(
        validate_github_oidc_token(&hs, &jwks, CI_READY_OIDC_AUDIENCE, NOW).unwrap_err(),
        "ERR_CI_READY_OIDC_MALFORMED"
    );
}

#[test]
fn oidc_binding_refusals_are_named() {
    let facts = parse_ci_ready_notification(&crate_manifest()).unwrap();
    let valid = validate_github_oidc_token(
        &mint_token(&oidc_claims()),
        &test_jwks(),
        CI_READY_OIDC_AUDIENCE,
        NOW,
    )
    .unwrap();
    assert!(check_oidc_manifest_binding(&valid, &facts).is_ok());

    let bind = |claims: &serde_json::Value| {
        let c = validate_github_oidc_token(
            &mint_token(claims),
            &test_jwks(),
            CI_READY_OIDC_AUDIENCE,
            NOW,
        )
        .unwrap();
        check_oidc_manifest_binding(&c, &facts).unwrap_err()
    };

    // Repo do token diverge do repo do manifesto.
    let mut c = oidc_claims();
    c["repository"] = serde_json::json!("lumenpink/outro");
    c["workflow_ref"] =
        serde_json::json!("lumenpink/outro/.github/workflows/ci.yml@refs/heads/main");
    c["job_workflow_ref"] = c["workflow_ref"].clone();
    assert_eq!(bind(&c), "ERR_CI_READY_OIDC_REPO_MISMATCH");

    // SHA do token diverge do SHA do manifesto.
    let mut c = oidc_claims();
    c["sha"] = serde_json::json!("ffffffffffffffffffffffffffffffffffffffff");
    assert_eq!(bind(&c), "ERR_CI_READY_OIDC_SHA_MISMATCH");

    // Workflow que não é o ci.yml do repo.
    let mut c = oidc_claims();
    c["workflow_ref"] =
        serde_json::json!("lumenpink/cccp/.github/workflows/deploy.yml@refs/heads/main");
    c["job_workflow_ref"] = c["workflow_ref"].clone();
    assert_eq!(bind(&c), "ERR_CI_READY_OIDC_WORKFLOW_MISMATCH");

    // job_workflow_ref divergente, mesmo com workflow_ref certo.
    let mut c = oidc_claims();
    c["job_workflow_ref"] =
        serde_json::json!("lumenpink/cccp/.github/workflows/deploy.yml@refs/heads/main");
    assert_eq!(bind(&c), "ERR_CI_READY_OIDC_WORKFLOW_MISMATCH");

    // Evento incompatível com o notify (só push; tag é push).
    let mut c = oidc_claims();
    c["event_name"] = serde_json::json!("pull_request");
    assert_eq!(bind(&c), "ERR_CI_READY_OIDC_EVENT_MISMATCH");
}

// ---------- Ponta a ponta com estado ----------

fn state_with_catalog() -> (Arc<AppState>, Arc<Database>, tempfile::TempDir) {
    let dir = tempdir().expect("tempdir");
    let db = Arc::new(Database::open(&dir.path().join("t.db")).expect("db"));
    db.upsert_repos(&[RepoEntry {
        name: "cccp".to_string(),
        forge: "gambi".to_string(),
        slug: "lumen/cccp".to_string(),
        aliases: vec!["gambi:lumen/cccp".to_string()],
        description: String::new(),
        topics: vec![],
        license: "GPL-3.0".to_string(),
        website: String::new(),
        is_upstream: true,
        is_mirror: false,
        open_tickets: None,
        ci_status: vec![],
        canonical_url: None,
        server_host: Some("gambi.2lp.in".to_string()),
    }])
    .expect("catálogo");
    let state = Arc::new(AppState {
        db: Some(db.clone()),
        ..Default::default()
    });
    (state, db, dir)
}

fn dispatches_of_kind(db: &Database, kind: &str) -> Vec<gossnab::models::DispatchRecord> {
    db.list_dispatches(None, None, Some(kind), 50)
        .expect("lista dispatches")
}

#[tokio::test]
async fn notify_dispatches_exactly_once() {
    let (state, db, _dir) = state_with_catalog();
    let jwks = StaticJwks(test_jwks());
    let body = body_of(&crate_manifest());
    let auth = bearer(&oidc_claims());

    let (status, decision, err) = handle_ci_ready_webhook(&state, Some(&auth), &body, &jwks, NOW);
    assert_eq!(status, StatusCode::ACCEPTED);
    assert!(err.is_none());
    assert!(
        matches!(decision, Some(CiReadyDecision::Dispatch { .. })),
        "primeira notificação despacha: {:?}",
        decision
    );
    let records = dispatches_of_kind(&db, "publish-dev");
    assert_eq!(records.len(), 1, "exatamente um despacho");
    assert_eq!(records[0].app, "cccp");
    assert_eq!(records[0].version, SHA);

    // Notify duplicado com token NOVO (outro run): a idempotência
    // por (repo, SHA) segura — nenhum segundo despacho.
    let mut claims2 = oidc_claims();
    claims2["jti"] = serde_json::json!("jti-teste-2");
    let auth2 = bearer(&claims2);
    let (_s, decision, _e) = handle_ci_ready_webhook(&state, Some(&auth2), &body, &jwks, NOW);
    assert_eq!(
        decision,
        Some(CiReadyDecision::Ignore(IgnoreReason::AlreadyDispatched))
    );
    assert_eq!(dispatches_of_kind(&db, "publish-dev").len(), 1);
}

#[tokio::test]
async fn notify_replay_of_same_token_is_refused() {
    let (state, db, _dir) = state_with_catalog();
    let jwks = StaticJwks(test_jwks());
    let body = body_of(&crate_manifest());
    let auth = bearer(&oidc_claims());

    let (status, _d, _e) = handle_ci_ready_webhook(&state, Some(&auth), &body, &jwks, NOW);
    assert_eq!(status, StatusCode::ACCEPTED);
    assert_eq!(dispatches_of_kind(&db, "publish-dev").len(), 1);

    // O MESMO token de novo: replay dentro da validade → 401 nomeado.
    let (status, decision, err) = handle_ci_ready_webhook(&state, Some(&auth), &body, &jwks, NOW);
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert!(decision.is_none());
    assert_eq!(err.as_deref(), Some("ERR_CI_READY_OIDC_REPLAY"));
    assert_eq!(dispatches_of_kind(&db, "publish-dev").len(), 1);
}

#[tokio::test]
async fn notify_delivery_manifest_creates_one_cd_dispatch() {
    let (state, db, _dir) = state_with_catalog();
    let jwks = StaticJwks(test_jwks());
    let body = body_of(&delivery_manifest());
    let auth = bearer(&oidc_claims());

    let (status, decision, _err) = handle_ci_ready_webhook(&state, Some(&auth), &body, &jwks, NOW);
    assert_eq!(status, StatusCode::ACCEPTED);
    assert!(matches!(decision, Some(CiReadyDecision::Dispatch { .. })));
    let records = dispatches_of_kind(&db, "cd");
    assert_eq!(records.len(), 1, "exatamente um despacho de CD");
    assert_eq!(records[0].version, SHA, "a chave do registro é o SHA");
    let command = records[0].command.clone().unwrap_or_default();
    assert!(
        command.contains("delivery")
            && command.contains("--app cccp")
            && command.contains("--version 0.4.0"),
        "comando de entrega do contrato: {}",
        command
    );
    assert!(dispatches_of_kind(&db, "publish-dev").is_empty());
}

#[tokio::test]
async fn notify_refusals_dispatch_nothing() {
    let (state, db, _dir) = state_with_catalog();
    let jwks = StaticJwks(test_jwks());
    let body = body_of(&crate_manifest());

    // Sem header de autorização → 401 OIDC_MISSING.
    let (status, _d, err) = handle_ci_ready_webhook(&state, None, &body, &jwks, NOW);
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(err.as_deref(), Some("ERR_CI_READY_OIDC_MISSING"));

    // Esquema que não é Bearer → 401 OIDC_MALFORMED.
    let (status, _d, err) = handle_ci_ready_webhook(&state, Some("Basic abc"), &body, &jwks, NOW);
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(err.as_deref(), Some("ERR_CI_READY_OIDC_MALFORMED"));

    // Estilo antigo (HMAC do #111): sem Authorization, o receptor
    // não tem fallback — 401 OIDC_MISSING.
    let (status, _d, err) = handle_ci_ready_webhook(&state, Some(""), &body, &jwks, NOW);
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(err.as_deref(), Some("ERR_CI_READY_OIDC_MISSING"));

    // JWKS indisponível → 503, nada é aceito sem validar.
    let auth = bearer(&oidc_claims());
    let (status, _d, err) = handle_ci_ready_webhook(&state, Some(&auth), &body, &FailingJwks, NOW);
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(err.as_deref(), Some("ERR_CI_READY_OIDC_JWKS_UNAVAILABLE"));

    // Manifesto malformado com token válido → 400 com erro nomeado.
    let mut bad = crate_manifest();
    bad["artifacts"] = serde_json::json!([]);
    let (status, _d, err) =
        handle_ci_ready_webhook(&state, Some(&auth), &body_of(&bad), &jwks, NOW);
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(err.as_deref(), Some("ERR_CI_READY_MANIFEST_EMPTY"));

    // Corpo que não é JSON → 400.
    let (status, _d, err) = handle_ci_ready_webhook(&state, Some(&auth), b"nao-json", &jwks, NOW);
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(err.as_deref(), Some("ERR_CI_READY_PAYLOAD_INVALID"));

    // Repo fora do catálogo, com token coerente com o manifesto →
    // 202 sem despacho.
    let mut unknown = crate_manifest();
    unknown["repo"] = serde_json::json!("lumenpink/fantasma");
    let mut uclaims = oidc_claims();
    uclaims["repository"] = serde_json::json!("lumenpink/fantasma");
    uclaims["workflow_ref"] =
        serde_json::json!("lumenpink/fantasma/.github/workflows/ci.yml@refs/heads/main");
    uclaims["job_workflow_ref"] = uclaims["workflow_ref"].clone();
    uclaims["jti"] = serde_json::json!("jti-fantasma");
    let (status, decision, _e) = handle_ci_ready_webhook(
        &state,
        Some(&bearer(&uclaims)),
        &body_of(&unknown),
        &jwks,
        NOW,
    );
    assert_eq!(status, StatusCode::ACCEPTED);
    assert_eq!(
        decision,
        Some(CiReadyDecision::Ignore(IgnoreReason::UnknownRepo))
    );

    assert!(dispatches_of_kind(&db, "publish-dev").is_empty());
    assert!(dispatches_of_kind(&db, "cd").is_empty());
}

// ---------- Recuperação pelo manifesto publicado ----------

#[tokio::test]
async fn recovery_produces_the_same_single_dispatch() {
    let (state, db, _dir) = state_with_catalog();
    let manifest = serde_json::to_string(&crate_manifest()).expect("json");
    let fetch = move |_url: &str| Ok(manifest.clone());

    let decision =
        recover_ci_ready_notification(&state, "https://artifacts.2lp.in/cccp/latest.json", &fetch)
            .expect("recuperação válida");
    assert!(matches!(decision, CiReadyDecision::Dispatch { .. }));
    assert_eq!(dispatches_of_kind(&db, "publish-dev").len(), 1);

    // Depois da recuperação, o notify não duplica — e vice-versa.
    let jwks = StaticJwks(test_jwks());
    let (_s, decision, _e) = handle_ci_ready_webhook(
        &state,
        Some(&bearer(&oidc_claims())),
        &body_of(&crate_manifest()),
        &jwks,
        NOW,
    );
    assert_eq!(
        decision,
        Some(CiReadyDecision::Ignore(IgnoreReason::AlreadyDispatched))
    );
    assert_eq!(dispatches_of_kind(&db, "publish-dev").len(), 1);
}

#[tokio::test]
async fn recovery_failures_are_named_and_dispatch_nothing() {
    let (state, db, _dir) = state_with_catalog();

    let fetch_err = |_url: &str| Err("sem rede".to_string());
    let err = recover_ci_ready_notification(&state, "https://x/latest.json", &fetch_err)
        .expect_err("falha de busca é erro");
    assert!(
        err.starts_with("ERR_CI_READY_MANIFEST_FETCH"),
        "erro nomeado: {}",
        err
    );

    let fetch_bad = |_url: &str| Ok("{\"repo\": 42}".to_string());
    let err = recover_ci_ready_notification(&state, "https://x/latest.json", &fetch_bad)
        .expect_err("manifesto inválido é erro");
    assert!(
        err.starts_with("ERR_CI_READY_"),
        "a validação é a mesma do notify: {}",
        err
    );

    assert!(dispatches_of_kind(&db, "publish-dev").is_empty());
    assert!(dispatches_of_kind(&db, "cd").is_empty());
}

#[tokio::test]
async fn process_entry_point_matches_handler_decision() {
    let (state, _db, _dir) = state_with_catalog();
    let facts = parse_ci_ready_notification(&crate_manifest()).unwrap();
    let decision = process_ci_ready_notification(&state, &facts);
    assert!(matches!(decision, CiReadyDecision::Dispatch { .. }));
}

// ---------- Handler HTTP da recuperação (superfície fina) ----------

use axum::extract::State;
use axum::Json;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::atomic::{AtomicBool, Ordering};

struct ManifestServer {
    url: String,
    stop: Arc<AtomicBool>,
    handle: Option<std::thread::JoinHandle<()>>,
}

impl ManifestServer {
    fn start(body: String) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind manifest server");
        listener.set_nonblocking(true).expect("nonblocking");
        let port = listener.local_addr().unwrap().port();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_c = Arc::clone(&stop);
        let handle = std::thread::spawn(move || {
            while !stop_c.load(Ordering::SeqCst) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        stream
                            .set_read_timeout(Some(std::time::Duration::from_secs(5)))
                            .ok();
                        let mut buf = [0u8; 4096];
                        let _ = stream.read(&mut buf);
                        let resp = format!(
                            "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{}",
                            body.len(),
                            body
                        );
                        let _ = stream.write_all(resp.as_bytes());
                        let _ = stream.flush();
                    }
                    Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(std::time::Duration::from_millis(10));
                    }
                    Err(_) => break,
                }
            }
        });
        Self {
            url: format!("http://127.0.0.1:{}/latest.json", port),
            stop,
            handle: Some(handle),
        }
    }
}

impl Drop for ManifestServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

#[tokio::test]
async fn recover_handler_validates_and_dispatches() {
    let (state, db, _dir) = state_with_catalog();

    // Sem manifest_url → 400 com o erro nomeado, nenhum despacho.
    let (status, err) =
        gossnab::post_github_webhook_recover(State(state.clone()), Json(serde_json::json!({})))
            .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(err, "ERR_CI_READY_MANIFEST_URL_MISSING");
    assert!(dispatches_of_kind(&db, "publish-dev").is_empty());

    // Com a URL do manifesto publicado → 202 e o despacho único;
    // repetir o disparo não duplica.
    let server = ManifestServer::start(serde_json::to_string(&crate_manifest()).unwrap());
    let payload = serde_json::json!({ "manifest_url": server.url });
    let (status, _e) =
        gossnab::post_github_webhook_recover(State(state.clone()), Json(payload.clone())).await;
    assert_eq!(status, StatusCode::ACCEPTED);
    assert_eq!(dispatches_of_kind(&db, "publish-dev").len(), 1);
    let (status, _e) =
        gossnab::post_github_webhook_recover(State(state.clone()), Json(payload)).await;
    assert_eq!(status, StatusCode::ACCEPTED);
    assert_eq!(dispatches_of_kind(&db, "publish-dev").len(), 1);
}

#[tokio::test]
async fn catalog_fallback_matches_by_name_or_by_full_name() {
    // Sem banco, o catálogo em memória decide: basta a chave ser o
    // nome do repo OU o nome completo (a mutação || → && neste
    // fallback escapou da primeira rodada da fase 7).
    let entry = RepoEntry {
        name: "cccp".to_string(),
        forge: "gambi".to_string(),
        slug: "lumen/cccp".to_string(),
        aliases: vec![],
        description: String::new(),
        topics: vec![],
        license: "GPL-3.0".to_string(),
        website: String::new(),
        is_upstream: true,
        is_mirror: false,
        open_tickets: None,
        ci_status: vec![],
        canonical_url: None,
        server_host: Some("gambi.2lp.in".to_string()),
    };
    let facts = parse_ci_ready_notification(&crate_manifest()).unwrap();
    for key in ["cccp", "lumenpink/cccp"] {
        let state = AppState::default();
        state
            .catalog_repos
            .write()
            .unwrap()
            .insert(key.to_string(), entry.clone());
        let decision = process_ci_ready_notification(&Arc::new(state), &facts);
        assert!(
            matches!(decision, CiReadyDecision::Dispatch { .. }),
            "chave {:?} no catálogo em memória despacha: {:?}",
            key,
            decision
        );
    }
}

/// Fase 7 do #119 — teste dirigido ao mutante sobrevivente de
/// `src/lib.rs` (`post_github_webhook -> StatusCode` por
/// `Default::default()`): a rota real, via `app_router_with_state`,
/// responde 401 a um `ci_ready` sem token OIDC — nunca o 200 do
/// mutante. Sem header Authorization a recusa é anterior ao JWKS,
/// então o teste é hermético.
#[tokio::test]
async fn router_rejects_ci_ready_without_oidc_token_with_401() {
    use axum::body::Body;
    use axum::http::Request;
    use tower::ServiceExt;

    let app = gossnab::app_router_with_state(Arc::new(AppState::default()));
    let response = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/webhooks/github")
                .header("x-github-event", "ci_ready")
                .header("content-type", "application/json")
                .body(Body::from(
                    serde_json::to_string(&crate_manifest()).unwrap(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
}

// ---------- Política do cache JWKS de produção (fase 7 do #119) ----------
//
// A varredura de mutação deixou três sobreviventes no
// `GithubJwksCache` (a fonte de produção): dois eram a política de
// cache em si, mortos aqui com a busca injetada e contável; o
// terceiro é o corpo do GET (`fetch` → documento vazio), que é a
// fronteira HTTP — coberto pela prova viva contra o JWKS real,
// registrado no laudo.

static JWKS_FETCH_COUNT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

fn counting_jwks_fetcher() -> Result<serde_json::Value, String> {
    JWKS_FETCH_COUNT.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    Ok(serde_json::json!({"keys": [{"kid": "chave-contavel"}]}))
}

fn failing_jwks_fetcher() -> Result<serde_json::Value, String> {
    Err("ERR_CI_READY_OIDC_JWKS_UNAVAILABLE: busca injetada falhou".to_string())
}

#[test]
fn jwks_cache_serves_fresh_document_without_refetching() {
    JWKS_FETCH_COUNT.store(0, std::sync::atomic::Ordering::SeqCst);
    let cache = GithubJwksCache::with_fetcher(counting_jwks_fetcher);
    let first = cache.jwks(false).expect("primeira busca");
    assert_eq!(
        first["keys"][0]["kid"], "chave-contavel",
        "o documento servido é o buscado, não um default"
    );
    let second = cache.jwks(false).expect("segunda leitura");
    assert_eq!(first, second);
    assert_eq!(
        JWKS_FETCH_COUNT.load(std::sync::atomic::Ordering::SeqCst),
        1,
        "dentro do TTL o cache serve sem rebuscar"
    );
    let third = cache.jwks(true).expect("rebusca forçada");
    assert_eq!(third, first);
    assert_eq!(
        JWKS_FETCH_COUNT.load(std::sync::atomic::Ordering::SeqCst),
        2,
        "force_refresh ignora o cache (rotação de chaves)"
    );
}

#[test]
fn jwks_cache_propagates_fetch_failure() {
    let cache = GithubJwksCache::with_fetcher(failing_jwks_fetcher);
    assert!(
        cache.jwks(false).is_err(),
        "falha da busca é erro nomeado, nunca documento vazio"
    );
}

// ---------- Sobreviventes dirigidos da varredura (fase 7 do #119) ----------

#[test]
fn production_jwks_source_is_a_shared_singleton() {
    // Mutante dirigido: trocar o OnceLock por um vazamento de uma
    // instância nova a cada chamada manteria cada validação
    // correta, mas destruiria o cache compartilhado — toda
    // requisição rebuscaria o JWKS. A identidade é o contrato.
    let a = gossnab::github_webhook::production_jwks_source();
    let b = gossnab::github_webhook::production_jwks_source();
    assert!(
        std::ptr::eq(a, b),
        "a fonte de produção é uma instância única compartilhada"
    );
}

#[test]
fn token_with_padded_signature_segment_validates() {
    // Mutante dirigido: sem o braço '=' do decoder, o padding
    // reprova o segmento em vez de encerrar a leitura — e o
    // contrato do decoder é tolerar o padding (RFC 4648 §5).
    let token = mint_token(&oidc_claims());
    let mut parts: Vec<String> = token.split('.').map(str::to_string).collect();
    while !parts[2].len().is_multiple_of(4) {
        parts[2].push('=');
    }
    let padded = parts.join(".");
    let claims = validate_github_oidc_token(&padded, &test_jwks(), CI_READY_OIDC_AUDIENCE, NOW)
        .expect("o decoder tolera o padding do segmento da assinatura");
    assert_eq!(claims.sha, SHA);
}

#[test]
fn signature_segment_with_impossible_length_is_malformed() {
    // Mutante dirigido: sem a guarda de comprimento (% 4 == 1 é
    // impossível em base64), o segmento decodifica lixo e a recusa
    // sai como assinatura inválida — o nome certo é MALFORMED.
    let token = mint_token(&oidc_claims());
    let mut parts: Vec<&str> = token.split('.').collect();
    parts[2] = "AAAAA";
    let token = parts.join(".");
    let err = validate_github_oidc_token(&token, &test_jwks(), CI_READY_OIDC_AUDIENCE, NOW)
        .expect_err("comprimento impossível é malformado");
    assert!(
        err.contains("ERR_CI_READY_OIDC_MALFORMED"),
        "o erro nomeia a malformação: {}",
        err
    );
}

#[tokio::test]
async fn ci_ready_dispatches_new_version_even_after_three_failures_on_previous_version() {
    let (state, db, _dir) = state_with_catalog();
    db.upsert_repos(&[RepoEntry {
        name: "lacraia".to_string(),
        forge: "gambi".to_string(),
        slug: "lumen/lacraia".to_string(),
        aliases: vec![],
        description: String::new(),
        topics: vec![],
        license: "GPL-3.0".to_string(),
        website: String::new(),
        is_upstream: false,
        is_mirror: false,
        open_tickets: None,
        ci_status: vec![],
        canonical_url: None,
        server_host: Some("gambi.2lp.in".to_string()),
    }])
    .expect("catálogo lacraia");
    for i in 1..=3 {
        db.insert_dispatch(&gossnab::models::DispatchRecord {
            id: format!("disp-fail-{}", i),
            app: "lacraia".to_string(),
            version: "0.2.0-dev.390".to_string(),
            channel: "nightly".to_string(),
            kind: "cd".to_string(),
            command: None,
            status: "failed".to_string(),
            error_message: Some("ERR_ZIPALIGN_MISSING".to_string()),
            log_output: None,
            duration_ms: None,
            created_at: "2026-12-23T17:00:00Z".to_string(),
            updated_at: "2026-12-23T17:01:00Z".to_string(),
        })
        .unwrap();
    }

    let payload = serde_json::json!({
        "repo": "lumenpink/lacraia",
        "sha": "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
        "artifacts": [
            {
                "type": "apk",
                "name": "lacraia-0.2.0-dev.430.apk",
                "version": "0.2.0-dev.430",
                "location": "https://gambi.2lp.in/api/packages/lumen/generic/lacraia/0.2.0-dev.430/lacraia-0.2.0-dev.430.apk",
                "digest": "sha256:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef"
            }
        ]
    });
    let facts = parse_ci_ready_notification(&payload).unwrap();
    let decision = process_ci_ready_notification(&state, &facts);
    assert!(matches!(decision, CiReadyDecision::Dispatch { .. }));
}
