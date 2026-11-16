use gossnab::db::Database;
use gossnab::models::RepoEntry;
use tempfile::tempdir;

#[test]
fn test_sqlite_repository_persistence_and_acid() {
    let temp_dir = tempdir().unwrap();
    let db_path = temp_dir.path().join("gossnab_test.db");

    // 1. Abre banco de dados e cria schema
    let db = Database::open(&db_path).expect("abrir sqlite");

    let repo_gambi = RepoEntry {
        name: "lalala".to_string(),
        forge: "gambi".to_string(),
        slug: "lumen/lalala".to_string(),
        aliases: vec!["lalala".to_string()],
        description: "Projeto Lalala oficial".to_string(),
        topics: vec!["rust".to_string()],
        license: "GPL-3.0".to_string(),
        website: "https://lalala.2lp.in".to_string(),
        is_upstream: true,
        is_mirror: false,
        open_tickets: Some(2),
        ci_status: vec![],
        canonical_url: Some("https://gambi.2lp.in/lumen/lalala".to_string()),
        server_host: Some("gambi.2lp.in".to_string()),
    };

    let repo_codeberg = RepoEntry {
        name: "lalala".to_string(),
        forge: "codeberg".to_string(),
        slug: "lumen/lalala".to_string(),
        aliases: vec![],
        description: "Espelho público Codeberg".to_string(),
        topics: vec![],
        license: "GPL-3.0".to_string(),
        website: "".to_string(),
        is_upstream: false,
        is_mirror: true,
        open_tickets: None,
        ci_status: vec![],
        canonical_url: Some("https://codeberg.org/lumen/lalala".to_string()),
        server_host: Some("codeberg.org".to_string()),
    };

    // 2. Ingestão de ambos no SQLite
    db.upsert_repos(&[repo_gambi.clone(), repo_codeberg.clone()])
        .expect("upsert repos");

    // 3. Consulta de todos os repositórios
    let all = db.get_all_repos().expect("get all repos");
    assert_eq!(all.len(), 2, "Ambos os repositórios devem coexistir");

    // 4. Fechar e reabrir a conexão para comprovar persistência ACID em disco
    drop(db);

    let db_reopened = Database::open(&db_path).expect("reabrir sqlite");
    let all_reopened = db_reopened.get_all_repos().expect("get all reopened");
    assert_eq!(all_reopened.len(), 2);

    let found_gambi = all_reopened
        .iter()
        .find(|r| r.forge == "gambi" && r.name == "lalala")
        .expect("repo gambi deve existir");
    assert_eq!(found_gambi.description, "Projeto Lalala oficial");

    let found_codeberg = all_reopened
        .iter()
        .find(|r| r.forge == "codeberg" && r.name == "lalala")
        .expect("repo codeberg deve existir");
    assert_eq!(found_codeberg.description, "Espelho público Codeberg");

    // 5. Teste de mutação / atualização: ON CONFLICT atualiza sem criar nova linha
    let mut repo_gambi_updated = repo_gambi.clone();
    repo_gambi_updated.description = "Projeto Lalala oficial atualizado".to_string();
    repo_gambi_updated.open_tickets = Some(5);

    db_reopened
        .upsert_repos(&[repo_gambi_updated])
        .expect("update repo");

    let all_after_update = db_reopened.get_all_repos().expect("get all after update");
    assert_eq!(all_after_update.len(), 2, "Contagem deve permanecer 2");

    let updated_gambi = all_after_update
        .iter()
        .find(|r| r.forge == "gambi" && r.name == "lalala")
        .unwrap();
    assert_eq!(
        updated_gambi.description,
        "Projeto Lalala oficial atualizado"
    );
    assert_eq!(updated_gambi.open_tickets, Some(5));
}
