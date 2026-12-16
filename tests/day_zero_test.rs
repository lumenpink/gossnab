//! Testes do rito do Dia Zero no `gn new` (gossnab#92 — spec-92).
//!
//! Ordem normativa: parâmetros obrigatórios → perfil válido →
//! verificação prévia do ticket de inauguração na forja → init local
//! sem arquivos → `cccp start` → anatomia → origin. As dependências
//! (consulta à forja e o start) são falsas e gravam a ordem das
//! chamadas; nenhuma rede é tocada.

use gossnab::forges::{ForgeIssue, RepoForgeInfo};
use gossnab::scaffold::{run_day_zero, DayZeroDeps, ScaffoldOptions};
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use tempfile::tempdir;

fn issue(number: u64, state: &str) -> ForgeIssue {
    ForgeIssue {
        number,
        title: "chore(init): inauguração".to_string(),
        state: state.to_string(),
        html_url: format!("https://gambi.2lp.in/lumen/novo-app/issues/{}", number),
        body: String::new(),
        labels: Vec::new(),
        created_at: "2026-12-15T00:00:00Z".to_string(),
        updated_at: "2026-12-15T00:00:00Z".to_string(),
        closed_at: None,
        comments: Vec::new(),
    }
}

fn base_opts(target: PathBuf) -> ScaffoldOptions {
    ScaffoldOptions {
        name: "novo-app".to_string(),
        lang: "rust".to_string(),
        license: "GPL-3.0".to_string(),
        target_dir: Some(target),
        profile_url: Some("lilya".to_string()),
        owner: Some("lumen".to_string()),
        forge_host: Some("gambi.2lp.in".to_string()),
        genesis_ticket: 1,
        run_assemble: false,
        install_hooks: false,
        ..Default::default()
    }
}

fn git(root: &Path, args: &[&str]) -> String {
    let out = std::process::Command::new("git")
        .args(args)
        .current_dir(root)
        .output()
        .expect("git");
    assert!(out.status.success(), "git {:?} falhou", args);
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

type Events = Rc<RefCell<Vec<String>>>;

#[test]
fn day_zero_full_flow_verifies_starts_then_writes_anatomy() {
    let dir = tempdir().expect("tempdir");
    let target = dir.path().join("novo-app");
    let opts = base_opts(target.clone());
    let events: Events = Rc::new(RefCell::new(Vec::new()));

    let ev = events.clone();
    let check = move |_info: &RepoForgeInfo, number: u64| {
        ev.borrow_mut().push(format!("check:{}", number));
        Ok(issue(number, "open"))
    };
    let ev2 = events.clone();
    let start = move |root: &Path, number: u64, _info: &RepoForgeInfo| {
        // No instante do start: o init já aconteceu (.git existe) e
        // nenhum arquivo da anatomia foi gravado.
        assert!(root.join(".git").exists(), "init precede o start");
        assert!(
            !root.join("README.md").exists(),
            "nenhum arquivo antes do start"
        );
        assert!(
            !root.join(".gost").exists(),
            "nenhuma anatomia antes do start"
        );
        ev2.borrow_mut().push(format!("start:{}", number));
        // Simula o contrato do cccp#209: cria e ativa a branch do ticket.
        let out = std::process::Command::new("git")
            .args(["checkout", "-b", "chore/1-inauguracao"])
            .current_dir(root)
            .output()
            .expect("git checkout -b");
        assert!(out.status.success());
        Ok(())
    };

    let deps = DayZeroDeps {
        check_ticket: &check,
        run_start: &start,
    };
    let path = run_day_zero(&opts, &deps).expect("rito completo deve concluir");
    assert_eq!(path, target);

    // Ordem gravada: verificação antes do start.
    assert_eq!(
        events.borrow().as_slice(),
        ["check:1".to_string(), "start:1".to_string()]
    );

    // Anatomia gravada depois do start, sobre a branch que ele abriu.
    assert!(target.join("README.md").is_file());
    assert!(target.join(".gost").join("profile.toml").is_file());
    assert!(target.join("VERSION").is_file());
    assert_eq!(
        git(&target, &["branch", "--show-current"]),
        "chore/1-inauguracao"
    );
    // Origin aponta para o repo que já existe na forja.
    assert_eq!(
        git(&target, &["remote", "get-url", "origin"]),
        "git@gambi.2lp.in:lumen/novo-app.git"
    );
}

#[test]
fn day_zero_missing_ticket_aborts_creating_nothing() {
    let dir = tempdir().expect("tempdir");
    let target = dir.path().join("novo-app");
    let opts = base_opts(target.clone());

    let check = |_info: &RepoForgeInfo, _n: u64| -> Result<ForgeIssue, String> {
        Err("Failed to fetch issue #1: 404 Not Found".to_string())
    };
    let start = |_root: &Path, _n: u64, _info: &RepoForgeInfo| -> Result<(), String> {
        panic!("o start nunca é invocado sem ticket verificado");
    };
    let deps = DayZeroDeps {
        check_ticket: &check,
        run_start: &start,
    };
    let err = run_day_zero(&opts, &deps).expect_err("sem ticket #1 o rito aborta");
    assert!(
        err.contains("ERR_DAYZERO_TICKET_NOT_FOUND"),
        "erro nomeado esperado: {}",
        err
    );
    assert!(!target.exists(), "nada é criado quando o ticket não existe");
}

#[test]
fn day_zero_closed_ticket_aborts_creating_nothing() {
    let dir = tempdir().expect("tempdir");
    let target = dir.path().join("novo-app");
    let opts = base_opts(target.clone());

    let check = |_info: &RepoForgeInfo, number: u64| Ok(issue(number, "closed"));
    let start = |_root: &Path, _n: u64, _info: &RepoForgeInfo| -> Result<(), String> {
        panic!("o start nunca é invocado com ticket fechado");
    };
    let deps = DayZeroDeps {
        check_ticket: &check,
        run_start: &start,
    };
    let err = run_day_zero(&opts, &deps).expect_err("ticket fechado aborta o rito");
    assert!(
        err.contains("ERR_DAYZERO_TICKET_CLOSED"),
        "erro nomeado esperado: {}",
        err
    );
    assert!(!target.exists());
}

#[test]
fn day_zero_requires_forge_profile_and_valid_profile() {
    let dir = tempdir().expect("tempdir");
    let check = |_info: &RepoForgeInfo, number: u64| Ok(issue(number, "open"));
    let start = |_root: &Path, _n: u64, _info: &RepoForgeInfo| -> Result<(), String> {
        panic!("o start nunca é invocado sem parâmetros válidos");
    };
    let deps = DayZeroDeps {
        check_ticket: &check,
        run_start: &start,
    };

    let mut no_forge = base_opts(dir.path().join("a"));
    no_forge.forge_host = None;
    let err = run_day_zero(&no_forge, &deps).expect_err("forja é obrigatória");
    assert!(err.contains("ERR_DAYZERO_FORGE_REQUIRED"), "erro: {}", err);
    assert!(!dir.path().join("a").exists());

    let mut no_profile = base_opts(dir.path().join("b"));
    no_profile.profile_url = None;
    let err = run_day_zero(&no_profile, &deps).expect_err("perfil é obrigatório");
    assert!(
        err.contains("ERR_DAYZERO_PROFILE_REQUIRED"),
        "erro: {}",
        err
    );
    assert!(!dir.path().join("b").exists());

    let mut bad_profile = base_opts(dir.path().join("c"));
    bad_profile.profile_url = Some("banana".to_string());
    let err = run_day_zero(&bad_profile, &deps).expect_err("perfil precisa ser URL http(s)");
    assert!(err.contains("ERR_DAYZERO_PROFILE_INVALID"), "erro: {}", err);
    assert!(!dir.path().join("c").exists());
}

#[test]
fn day_zero_start_failure_removes_the_created_dir() {
    let dir = tempdir().expect("tempdir");
    let target = dir.path().join("novo-app");
    let opts = base_opts(target.clone());

    let check = |_info: &RepoForgeInfo, number: u64| Ok(issue(number, "open"));
    let start = |_root: &Path, _n: u64, _info: &RepoForgeInfo| -> Result<(), String> {
        Err("ERR_START_TICKET_CLOSED simulado".to_string())
    };
    let deps = DayZeroDeps {
        check_ticket: &check,
        run_start: &start,
    };
    let err = run_day_zero(&opts, &deps).expect_err("falha do start é fatal");
    assert!(
        err.contains("ERR_DAYZERO_START_FAILED"),
        "erro nomeado esperado: {}",
        err
    );
    assert!(
        !target.exists(),
        "sem estado parcial: o diretório criado é removido"
    );
}

// ---------- Fase 7: mutantes e fronteiras ----------

#[test]
fn day_zero_blank_forge_is_missing_forge() {
    let dir = tempdir().expect("tempdir");
    let target = dir.path().join("novo-app");
    let mut opts = base_opts(target.clone());
    opts.forge_host = Some("   ".to_string());
    let check = |_info: &RepoForgeInfo, number: u64| Ok(issue(number, "open"));
    let start = |_root: &Path, _n: u64, _info: &RepoForgeInfo| -> Result<(), String> {
        panic!("sem start sem forja");
    };
    let deps = DayZeroDeps {
        check_ticket: &check,
        run_start: &start,
    };
    let err = run_day_zero(&opts, &deps).expect_err("forja em branco é forja ausente");
    assert!(err.contains("ERR_DAYZERO_FORGE_REQUIRED"), "erro: {}", err);
    assert!(!target.exists());
}

#[test]
fn day_zero_accepts_profile_url_and_kollontai_alias() {
    for (tag, profile) in [("url", "https://lilya.2lp.in"), ("alias", "kollontai")] {
        let dir = tempdir().expect("tempdir");
        let target = dir.path().join("novo-app");
        let mut opts = base_opts(target.clone());
        opts.profile_url = Some(profile.to_string());
        let check = |_info: &RepoForgeInfo, number: u64| Ok(issue(number, "open"));
        let start = |root: &Path, _n: u64, _info: &RepoForgeInfo| {
            let out = std::process::Command::new("git")
                .args(["checkout", "-b", "chore/1-inauguracao"])
                .current_dir(root)
                .output()
                .expect("git checkout -b");
            assert!(out.status.success());
            Ok(())
        };
        let deps = DayZeroDeps {
            check_ticket: &check,
            run_start: &start,
        };
        run_day_zero(&opts, &deps)
            .unwrap_or_else(|e| panic!("perfil {} ({}) deve ser aceito: {}", tag, profile, e));
        assert!(target.join("README.md").is_file());
    }
}

#[test]
fn day_zero_check_receives_the_forge_coordinates() {
    let dir = tempdir().expect("tempdir");
    let target = dir.path().join("novo-app");
    let opts = base_opts(target);
    let seen: Events = Rc::new(RefCell::new(Vec::new()));
    let ev = seen.clone();
    let check = move |info: &RepoForgeInfo, _n: u64| {
        ev.borrow_mut()
            .push(format!("{}:{}/{}", info.host, info.owner, info.repo));
        Ok(issue(1, "open"))
    };
    let start = |root: &Path, _n: u64, _info: &RepoForgeInfo| {
        let out = std::process::Command::new("git")
            .args(["checkout", "-b", "chore/1-inauguracao"])
            .current_dir(root)
            .output()
            .expect("git checkout -b");
        assert!(out.status.success());
        Ok(())
    };
    let deps = DayZeroDeps {
        check_ticket: &check,
        run_start: &start,
    };
    run_day_zero(&opts, &deps).expect("rito");
    assert_eq!(
        seen.borrow().as_slice(),
        ["gambi.2lp.in:lumen/novo-app".to_string()]
    );
}

#[test]
fn day_zero_verifies_before_refusing_a_nonempty_target() {
    let dir = tempdir().expect("tempdir");
    let target = dir.path().join("novo-app");
    std::fs::create_dir_all(&target).unwrap();
    std::fs::write(target.join("ocupado.txt"), "x").unwrap();
    let opts = base_opts(target);
    let events: Events = Rc::new(RefCell::new(Vec::new()));
    let ev = events.clone();
    let check = move |_info: &RepoForgeInfo, number: u64| {
        ev.borrow_mut().push(format!("check:{}", number));
        Ok(issue(number, "open"))
    };
    let start = |_root: &Path, _n: u64, _info: &RepoForgeInfo| -> Result<(), String> {
        panic!("start não roda com destino ocupado");
    };
    let deps = DayZeroDeps {
        check_ticket: &check,
        run_start: &start,
    };
    let err = run_day_zero(&opts, &deps).expect_err("destino não vazio é recusado no init");
    assert!(err.contains("não está vazio"), "erro: {}", err);
    // A verificação do ticket aconteceu ANTES da recusa do init.
    assert_eq!(events.borrow().as_slice(), ["check:1".to_string()]);
}

#[test]
fn day_zero_honors_custom_genesis_ticket_number() {
    let dir = tempdir().expect("tempdir");
    let target = dir.path().join("novo-app");
    let mut opts = base_opts(target.clone());
    opts.genesis_ticket = 7;
    let events: Events = Rc::new(RefCell::new(Vec::new()));

    let ev = events.clone();
    let check = move |_info: &RepoForgeInfo, number: u64| {
        ev.borrow_mut().push(format!("check:{}", number));
        Ok(issue(number, "open"))
    };
    let ev2 = events.clone();
    let start = move |root: &Path, number: u64, _info: &RepoForgeInfo| {
        ev2.borrow_mut().push(format!("start:{}", number));
        let out = std::process::Command::new("git")
            .args(["checkout", "-b", "chore/7-inauguracao"])
            .current_dir(root)
            .output()
            .expect("git checkout -b");
        assert!(out.status.success());
        Ok(())
    };
    let deps = DayZeroDeps {
        check_ticket: &check,
        run_start: &start,
    };
    run_day_zero(&opts, &deps).expect("rito com ticket #7");
    assert_eq!(
        events.borrow().as_slice(),
        ["check:7".to_string(), "start:7".to_string()]
    );
}
