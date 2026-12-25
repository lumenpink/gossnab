//! Contrato do retry de dispatch (gossnab#138): a reexecução roda o
//! **comando original** gravado no registro, não uma reconstrução a
//! partir dos campos `app`/`version`/`channel`.
//!
//! O defeito: nos dispatches do ci_ready, o campo `version` do
//! registro guarda o **SHA** do commit (é a chave de idempotência
//! (repo, kind, SHA)), enquanto o comando carrega a versão real da
//! entrega. O retry antigo remontava `kn delivery --version <SHA>`
//! e o Kombinat respondia 404 — provado em produção na entrega do
//! lacraia de 2026-12-24 (tulipa-infra#443).

use gossnab::models::DispatchRecord;
use gossnab::retry_kn_args;

fn record(version: &str, kind: &str, command: Option<&str>) -> DispatchRecord {
    DispatchRecord {
        id: "disp-original".to_string(),
        app: "lacraia".to_string(),
        version: version.to_string(),
        channel: "dev".to_string(),
        kind: kind.to_string(),
        command: command.map(|c| c.to_string()),
        status: "failed".to_string(),
        error_message: None,
        log_output: None,
        duration_ms: None,
        created_at: "2026-12-24T00:00:00Z".to_string(),
        updated_at: "2026-12-24T00:00:00Z".to_string(),
    }
}

#[test]
fn retry_de_cd_rejoga_o_comando_original_nao_o_sha() {
    // Registro no formato do ci_ready: version = SHA, comando com a
    // versão real da entrega.
    let rec = record(
        "65bdb381e8129297fd337e305ae7d37a25b78b45",
        "cd",
        Some("kn delivery --app lacraia --channel dev --version 0.2.0-dev.432+20261223.be8f5e6"),
    );
    let args = retry_kn_args(&rec);
    assert_eq!(
        args,
        vec![
            "delivery",
            "--app",
            "lacraia",
            "--channel",
            "dev",
            "--version",
            "0.2.0-dev.432+20261223.be8f5e6",
        ],
        "o retry deve rejogar o comando original, com a versão real"
    );
    assert!(
        !args.iter().any(|a| a.contains("65bdb381")),
        "o SHA da idempotência não pode vazar pros argumentos"
    );
}

#[test]
fn retry_de_bump_rejoga_a_cascata_original() {
    let rec = record(
        "0.2.0",
        "bump",
        Some("kn cascade --kind cargo --package gossnab --version 0.2.0"),
    );
    assert_eq!(
        retry_kn_args(&rec),
        vec![
            "cascade",
            "--kind",
            "cargo",
            "--package",
            "gossnab",
            "--version",
            "0.2.0",
        ]
    );
}

#[test]
fn retry_sem_comando_gravado_cai_na_reconstrucao_legada() {
    // Registros antigos sem `command`: a reconstrução anterior segue
    // valendo como fallback (delivery montada dos campos).
    let rec = record("0.2.0-dev.10", "cd", None);
    assert_eq!(
        retry_kn_args(&rec),
        vec![
            "delivery",
            "--app",
            "lacraia",
            "--channel",
            "dev",
            "--version",
            "0.2.0-dev.10",
        ]
    );
}

#[test]
fn retry_com_comando_malformado_cai_na_reconstrucao() {
    // Comando gravado que não é uma invocação `kn ...` utilizável:
    // fallback pra reconstrução, nunca args vazios.
    let rec = record("0.2.0-dev.10", "cd", Some("kn"));
    let args = retry_kn_args(&rec);
    assert_eq!(args.first().map(|s| s.as_str()), Some("delivery"));
}
