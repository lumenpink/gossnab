use gossnab::catalog::{cmd_batch_push_in_workspace, BatchPushSummary};
use std::fs;
use std::process::Command;
use tempfile::tempdir;

#[test]
fn test_batch_push_discovers_workspace_and_skips_dirty() {
    let temp_workspace = tempdir().unwrap();
    let ws_path = temp_workspace.path();

    // 1. Cria um repo mockado "repo-clean"
    let clean_dir = ws_path.join("repo-clean");
    fs::create_dir_all(&clean_dir).unwrap();
    let _ = Command::new("git").args(["init", "-b", "main"]).current_dir(&clean_dir).output();
    let _ = Command::new("git").args(["config", "user.name", "Test User"]).current_dir(&clean_dir).output();
    let _ = Command::new("git").args(["config", "user.email", "test@example.com"]).current_dir(&clean_dir).output();
    let _ = Command::new("git").args(["remote", "add", "origin", "git@gambi.2lp.in:lumen/repo-clean.git"]).current_dir(&clean_dir).output();
    fs::write(clean_dir.join("README.md"), "# Clean").unwrap();
    let _ = Command::new("git").args(["add", "."]).current_dir(&clean_dir).output();
    let _ = Command::new("git").args(["commit", "-m", "initial"]).current_dir(&clean_dir).output();

    // 2. Cria um repo mockado "repo-dirty" com modificação não commitada
    let dirty_dir = ws_path.join("repo-dirty");
    fs::create_dir_all(&dirty_dir).unwrap();
    let _ = Command::new("git").args(["init", "-b", "main"]).current_dir(&dirty_dir).output();
    let _ = Command::new("git").args(["config", "user.name", "Test User"]).current_dir(&dirty_dir).output();
    let _ = Command::new("git").args(["config", "user.email", "test@example.com"]).current_dir(&dirty_dir).output();
    let _ = Command::new("git").args(["remote", "add", "origin", "git@gambi.2lp.in:lumen/repo-dirty.git"]).current_dir(&dirty_dir).output();
    fs::write(dirty_dir.join("README.md"), "# Dirty").unwrap();
    let _ = Command::new("git").args(["add", "."]).current_dir(&dirty_dir).output();
    let _ = Command::new("git").args(["commit", "-m", "initial"]).current_dir(&dirty_dir).output();
    fs::write(dirty_dir.join("README.md"), "# Modified uncommitted").unwrap();

    let summary: BatchPushSummary = cmd_batch_push_in_workspace(ws_path).expect("batch push execution");

    assert_eq!(summary.discovered_repos, 2);
    assert_eq!(summary.skipped_dirty, 1);
}
