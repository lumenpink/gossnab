use clap::Parser;
use gossnab::catalog::{
    filter_and_sort_entries, remove_repo_entry, CatalogListFilter, CatalogViewItem,
};
use gossnab::cli::{CatalogAction, CatalogAliasAction, Cli, Commands};
use gossnab::db::Database;
use gossnab::models::{RepoCiStatus, RepoEntry};
use gossnab::repo_top::{
    apply_top_filters_and_sorting, render_top_frame, TopEntry, TopFilter, TopSort, TopState,
};
use std::process::Command;
use tempfile::tempdir;

#[test]
fn test_cli_parses_catalog_and_repo_alias_subcommands() {
    let top_cli =
        Cli::try_parse_from(["gossnab", "catalog", "top", "-i", "5", "-f", "fail", "-s", "status"])
            .unwrap();
    match top_cli.command {
        Some(Commands::Catalog(c)) => match c.action {
            Some(CatalogAction::Top(t)) => {
                assert_eq!(t.interval, 5);
                assert_eq!(t.filter.as_deref(), Some("fail"));
                assert_eq!(t.sort.as_deref(), Some("status"));
            }
            other => panic!("Expected CatalogAction::Top, got {:?}", other),
        },
        other => panic!("Expected Commands::Catalog, got {:?}", other),
    }

    let mon_cli = Cli::try_parse_from(["gossnab", "repo", "monitor"]).unwrap();
    assert!(matches!(
        mon_cli.command,
        Some(Commands::Catalog(c)) if matches!(c.action, Some(CatalogAction::Top(_)))
    ));

    let add_cli = Cli::try_parse_from([
        "gossnab",
        "catalog",
        "add",
        "gambi.2lp.in/lumen/demo",
        "-n",
        "demo",
        "-d",
        "Desc",
        "-a",
        "d1,d2",
    ])
    .unwrap();
    match add_cli.command {
        Some(Commands::Catalog(c)) => match c.action {
            Some(CatalogAction::Add {
                repo,
                name,
                description,
                aliases,
            }) => {
                assert_eq!(repo, "gambi.2lp.in/lumen/demo");
                assert_eq!(name.as_deref(), Some("demo"));
                assert_eq!(description.as_deref(), Some("Desc"));
                assert_eq!(aliases, vec!["d1", "d2"]);
            }
            other => panic!("Expected CatalogAction::Add, got {:?}", other),
        },
        other => panic!("Expected Commands::Catalog, got {:?}", other),
    }

    let rm_cli = Cli::try_parse_from(["gossnab", "catalog", "rm", "demo", "--delete-dir"]).unwrap();
    match rm_cli.command {
        Some(Commands::Catalog(c)) => match c.action {
            Some(CatalogAction::Remove { repo, delete_dir }) => {
                assert_eq!(repo, "demo");
                assert!(delete_dir);
            }
            other => panic!("Expected CatalogAction::Remove, got {:?}", other),
        },
        other => panic!("Expected Commands::Catalog, got {:?}", other),
    }

    let alias_cli =
        Cli::try_parse_from(["gossnab", "catalog", "alias", "add", "demo", "d3"]).unwrap();
    match alias_cli.command {
        Some(Commands::Catalog(c)) => match c.action {
            Some(CatalogAction::Alias(a)) => match a.action {
                Some(CatalogAliasAction::Add { repo, aliases }) => {
                    assert_eq!(repo, "demo");
                    assert_eq!(aliases, vec!["d3"]);
                }
                other => panic!("Expected CatalogAliasAction::Add, got {:?}", other),
            },
            other => panic!("Expected CatalogAction::Alias, got {:?}", other),
        },
        other => panic!("Expected Commands::Catalog, got {:?}", other),
    }

    let list_cli = Cli::try_parse_from([
        "gossnab",
        "catalog",
        "list",
        "--dirty",
        "--ci",
        "fail",
        "-t",
        "2",
        "--sort",
        "tickets",
        "-r",
    ])
    .unwrap();
    match list_cli.command {
        Some(Commands::Catalog(c)) => match c.action {
            Some(CatalogAction::List(f)) => {
                assert!(f.dirty);
                assert_eq!(f.ci.as_deref(), Some("fail"));
                assert_eq!(f.min_tickets, Some(2));
                assert_eq!(f.sort, "tickets");
                assert!(f.reverse);
            }
            other => panic!("Expected CatalogAction::List, got {:?}", other),
        },
        other => panic!("Expected Commands::Catalog, got {:?}", other),
    }

    let upd_cli =
        Cli::try_parse_from(["gossnab", "catalog", "update-tickets", "--all"]).unwrap();
    match upd_cli.command {
        Some(Commands::Catalog(c)) => match c.action {
            Some(CatalogAction::UpdateTickets { all, repos }) => {
                assert!(all);
                assert!(repos.is_empty());
            }
            other => panic!("Expected CatalogAction::UpdateTickets, got {:?}", other),
        },
        other => panic!("Expected Commands::Catalog, got {:?}", other),
    }
}

#[test]
fn test_database_aliases_tickets_and_delete() {
    let dir = tempdir().unwrap();
    let db = Database::open(&dir.path().join("gossnab.db")).unwrap();

    let repo = RepoEntry {
        name: "demo".to_string(),
        forge: "gambi".to_string(),
        slug: "lumen/demo".to_string(),
        aliases: vec!["dm".to_string()],
        description: "Demo repo".to_string(),
        license: "GPL-3.0".to_string(),
        is_upstream: true,
        open_tickets: Some(3),
        canonical_url: Some("https://gambi.2lp.in/lumen/demo".to_string()),
        ..Default::default()
    };
    db.upsert_repos(&[repo]).unwrap();

    let loaded = db.get_all_repos().unwrap();
    assert_eq!(loaded.len(), 1);
    assert_eq!(loaded[0].aliases, vec!["dm"]);

    assert!(db
        .update_repo_aliases("demo", &["dm".to_string(), "d2".to_string()])
        .unwrap());
    assert!(db.update_repo_open_tickets("demo", 7).unwrap());
    let updated = db.get_all_repos().unwrap();
    assert_eq!(updated[0].aliases, vec!["dm", "d2"]);
    assert_eq!(updated[0].open_tickets, Some(7));

    assert!(db.delete_repo("demo").unwrap());
    assert!(db.get_all_repos().unwrap().is_empty());
}

#[test]
fn test_filter_sort_and_dirty_delete_guard() {
    let items = vec![
        CatalogViewItem {
            entry: RepoEntry {
                name: "alpha".to_string(),
                forge: "gambi".to_string(),
                slug: "lumen/alpha".to_string(),
                open_tickets: Some(1),
                is_upstream: true,
                ci_status: vec![RepoCiStatus {
                    name: "ci".to_string(),
                    status: "success".to_string(),
                    description: None,
                    target_url: None,
                    updated_at: None,
                }],
                ..Default::default()
            },
            dirty: false,
            unpushed: false,
            local_present: true,
        },
        CatalogViewItem {
            entry: RepoEntry {
                name: "beta".to_string(),
                forge: "gambi".to_string(),
                slug: "lumen/beta".to_string(),
                open_tickets: Some(5),
                is_upstream: true,
                ci_status: vec![RepoCiStatus {
                    name: "ci".to_string(),
                    status: "failure".to_string(),
                    description: None,
                    target_url: None,
                    updated_at: None,
                }],
                ..Default::default()
            },
            dirty: true,
            unpushed: false,
            local_present: true,
        },
    ];

    let dirty_fail = filter_and_sort_entries(
        &items,
        &CatalogListFilter {
            dirty: true,
            ci: Some("fail".to_string()),
            min_tickets: Some(3),
            sort: "tickets".to_string(),
            ..Default::default()
        },
    );
    assert_eq!(dirty_fail.len(), 1);
    assert_eq!(dirty_fail[0].entry.name, "beta");

    // Verify dirty guard on --delete-dir
    let dir = tempdir().unwrap();
    let repo_dir = dir.path().join("dirty-repo");
    std::fs::create_dir_all(&repo_dir).unwrap();
    Command::new("git")
        .args(["init", "-q"])
        .current_dir(&repo_dir)
        .status()
        .unwrap();
    std::fs::write(repo_dir.join("untracked.txt"), "dirty").unwrap();

    let mut repos = vec![RepoEntry {
        name: "dirty-repo".to_string(),
        forge: "gambi".to_string(),
        slug: "lumen/dirty-repo".to_string(),
        ..Default::default()
    }];
    let res = remove_repo_entry(&mut repos, "dirty-repo", true, Some(&repo_dir));
    assert!(
        res.is_err(),
        "remove_repo_entry com --delete-dir deve falhar em repositório dirty"
    );
    assert!(repo_dir.exists());
}

#[test]
fn test_repo_top_state_filter_sort_and_render() {
    assert_eq!(TopFilter::All.next(), TopFilter::FailAndPending);
    assert_eq!(TopSort::Status.next(), TopSort::Name);

    let mut state = TopState::new(10, TopFilter::Fail, TopSort::Tickets);
    state.handle_key('f', 2);
    assert_eq!(state.filter, TopFilter::Queued);
    state.handle_key('q', 2);
    assert!(state.should_quit);

    let entries = vec![
        TopEntry {
            name: "ok-app".to_string(),
            ci_state: "pass".to_string(),
            open_tickets: 1,
            dirty: false,
            unpushed: false,
            elapsed: "2m".to_string(),
        },
        TopEntry {
            name: "fail-app".to_string(),
            ci_state: "fail".to_string(),
            open_tickets: 4,
            dirty: true,
            unpushed: true,
            elapsed: "10s".to_string(),
        },
    ];
    let filtered = apply_top_filters_and_sorting(&entries, TopFilter::Fail, TopSort::Status);
    assert_eq!(filtered.len(), 1);
    assert_eq!(filtered[0].name, "fail-app");

    let frame = render_top_frame(&filtered, &state);
    assert!(frame.contains("fail-app"));
    assert!(frame.contains("GOSSNAB TOP"));
}
