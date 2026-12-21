//! Contrato do molde do notify no Dia Zero (Ticket #112, fase 4;
//! autenticação OIDC do Ticket #120).
//!
//! O job `notify` gerado pelo `gossnab new` é canônico: última
//! fase, `if: success()`, manifesto montado dos descritores dos
//! jobs, o mesmo arquivo publicado na release `latest` e enviado
//! ao receptor do #111 com o token OIDC efêmero do run — sem
//! segredo de notify em repo nenhum — contrato permanente em
//! docs/api-and-contracts.md §4.2.2.

use gossnab::scaffold::{notify_job_yaml, scaffold_repository, ScaffoldOptions};
use tempfile::tempdir;

fn opts(target: std::path::PathBuf) -> ScaffoldOptions {
    ScaffoldOptions {
        name: "meu-app".to_string(),
        lang: "rust".to_string(),
        license: "GPL-3.0".to_string(),
        target_dir: Some(target),
        profile_url: Some("lilya".to_string()),
        profile_version: Some("2.3.0".to_string()),
        desc: Some("Servico de demonstracao GOST".to_string()),
        site_type: Some("app".to_string()),
        owner: Some("lumen".to_string()),
        run_assemble: false,
        install_hooks: false,
        ..Default::default()
    }
}

#[test]
fn notify_snippet_is_the_last_phase_gated_on_success() {
    let yaml = notify_job_yaml(&["check"]);
    assert!(yaml.contains("notify:"), "o job notify existe:\n{}", yaml);
    assert!(
        yaml.contains("needs: [check]"),
        "needs cobre os demais jobs:\n{}",
        yaml
    );
    assert!(
        yaml.contains("if: success()"),
        "só com a CI verde inteira:\n{}",
        yaml
    );
}

#[test]
fn notify_snippet_needs_include_version_bump_when_present() {
    // Interação com o gossnab#109: existindo o job version-bump,
    // ele entra no needs e o notify segue sendo a última fase.
    let yaml = notify_job_yaml(&["check", "version-bump"]);
    assert!(
        yaml.contains("version-bump"),
        "version-bump no needs:\n{}",
        yaml
    );
    assert!(yaml.contains("needs: [check, version-bump]"));
}

#[test]
fn notify_snippet_builds_manifest_from_descriptors() {
    let yaml = notify_job_yaml(&["check"]);
    assert!(
        yaml.contains("download-artifact"),
        "baixa os descritores dos jobs:\n{}",
        yaml
    );
    assert!(
        yaml.contains("descriptor-"),
        "padrão de nome dos descritores:\n{}",
        yaml
    );
    assert!(
        yaml.contains("ci-manifest.json"),
        "monta o manifesto:\n{}",
        yaml
    );
    assert!(
        yaml.contains("github.repository") && yaml.contains("github.sha"),
        "repo e sha vêm do contexto do run:\n{}",
        yaml
    );
}

#[test]
fn notify_snippet_publishes_then_sends_the_same_file_with_oidc() {
    let yaml = notify_job_yaml(&["check"]);
    let publish_at = yaml
        .find("release upload latest")
        .expect("publica o manifesto na release latest");
    let send_at = yaml
        .find("api/v1/webhooks/github")
        .expect("envia ao endpoint do receptor");
    assert!(
        publish_at < send_at,
        "a publicação (fonte da recuperação) vem antes do envio"
    );
    assert!(
        yaml.contains("--data-binary @ci-manifest.json"),
        "o corpo enviado é o próprio arquivo publicado — identidade por construção"
    );
    assert!(
        yaml.contains("X-GitHub-Event: ci_ready"),
        "evento da notificação explícita:\n{}",
        yaml
    );
    assert!(
        yaml.contains("id-token: write"),
        "o job pede permissão de emitir o token OIDC:\n{}",
        yaml
    );
    assert!(
        yaml.contains("ACTIONS_ID_TOKEN_REQUEST_URL"),
        "o token vem do endpoint OIDC do Actions:\n{}",
        yaml
    );
    assert!(
        yaml.contains("audience=gossnab.2lp.in"),
        "o token é pedido com a audiência declarada do Gossnab:\n{}",
        yaml
    );
    assert!(
        yaml.contains("Authorization: Bearer"),
        "o envio autentica com o JWT do run:\n{}",
        yaml
    );
    assert!(
        yaml.contains("https://gossnab.2lp.in/api/v1/webhooks/github"),
        "endpoint público do Gossnab:\n{}",
        yaml
    );
}

#[test]
fn notify_snippet_has_no_notify_secret() {
    // O desenho OIDC aposenta o segredo por repo: nenhuma menção
    // ao segredo antigo, a assinatura HMAC ou a Actions secrets no
    // snippet inteiro (o GH_TOKEN da publicação é o github.token,
    // não um segredo provisionado).
    let yaml = notify_job_yaml(&["check"]);
    assert!(
        !yaml.contains("GOSSNAB_NOTIFY_SECRET"),
        "sem o segredo antigo:\n{}",
        yaml
    );
    assert!(
        !yaml.contains("X-Hub-Signature-256"),
        "sem assinatura HMAC:\n{}",
        yaml
    );
    assert!(
        !yaml.contains("secrets."),
        "sem referência a Actions secrets:\n{}",
        yaml
    );
    assert!(
        !yaml.contains("openssl"),
        "sem o cálculo HMAC via openssl:\n{}",
        yaml
    );
}

#[test]
fn generated_workflow_notify_uses_oidc_without_secrets() {
    let dir = tempdir().expect("tempdir");
    let target = dir.path().join("meu-app");
    scaffold_repository(&opts(target.clone())).expect("scaffold");
    let ci =
        std::fs::read_to_string(target.join(".forgejo/workflows/ci.yml")).expect("workflow gerado");
    assert!(
        ci.contains("id-token: write"),
        "workflow gerado pede o token OIDC:\n{}",
        ci
    );
    assert!(
        ci.contains("Authorization: Bearer"),
        "workflow gerado envia o JWT:\n{}",
        ci
    );
    assert!(
        !ci.contains("GOSSNAB_NOTIFY_SECRET"),
        "workflow gerado sem o segredo antigo:\n{}",
        ci
    );
}

#[test]
fn generated_workflow_carries_notify_after_check() {
    let dir = tempdir().expect("tempdir");
    let target = dir.path().join("meu-app");
    scaffold_repository(&opts(target.clone())).expect("scaffold");
    let ci =
        std::fs::read_to_string(target.join(".forgejo/workflows/ci.yml")).expect("workflow gerado");
    let check_at = ci.find("check:").expect("job check no workflow");
    let notify_at = ci.find("notify:").expect("job notify no workflow gerado");
    assert!(
        check_at < notify_at,
        "notify é a última fase do workflow gerado"
    );
    assert!(ci.contains("needs: [check]"));
    assert!(ci.contains("if: success()"));
}

#[test]
fn notify_snippet_skips_publish_and_send_without_descriptors() {
    // Repo sem artefato não notifica: o download de descritores
    // não quebra o job e os passos de publicar/enviar são
    // portados pela contagem de descritores.
    let yaml = notify_job_yaml(&["check"]);
    assert!(
        yaml.contains("continue-on-error: true"),
        "download sem descritores não é erro:\n{}",
        yaml
    );
    assert!(
        yaml.contains("steps.manifest.outputs.count != '0'"),
        "publicar e enviar só com descritor presente:\n{}",
        yaml
    );
    assert!(
        yaml.contains("merge-multiple: true"),
        "descritores de todos os jobs num diretório só:\n{}",
        yaml
    );
}

#[test]
fn notify_snippet_token_request_line_is_exact() {
    // Mutação dirigida da fase 7 do #120: o cargo-mutants não
    // muta o literal do snippet, então a linha que pede o token é
    // fixada por inteiro — trocar o parâmetro da audiência, o
    // endpoint ou a extração do `.value` quebra este teste, não
    // passa despercebido pelas asserções soltas de presença.
    let yaml = notify_job_yaml(&["check"]);
    assert!(
        yaml.contains(
            "curl -fsS -H \"Authorization: bearer $ACTIONS_ID_TOKEN_REQUEST_TOKEN\" \"$ACTIONS_ID_TOKEN_REQUEST_URL&audience=gossnab.2lp.in\" | jq -r .value"
        ),
        "a linha do pedido do token OIDC é exata:\n{}",
        yaml
    );
    assert!(
        yaml.contains("-H \"Authorization: Bearer $token\""),
        "o envio usa o token extraído:\n{}",
        yaml
    );
}
