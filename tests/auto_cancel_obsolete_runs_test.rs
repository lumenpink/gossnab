use serde_json::json;
use gossnab::forges::{find_obsolete_runs_to_cancel, parse_action_runs_json, ForgeActionRun};

#[test]
fn test_find_obsolete_runs_to_cancel() {
    let raw = json!({
        "workflow_runs": [
            {
                "id": 101,
                "title": "CI run commit mais antigo",
                "status": "waiting",
                "event": "push",
                "head_branch": "feat/my-feature",
                "head_sha": "old_sha_1",
                "html_url": "https://gambi.2lp.in/lumen/test/actions/runs/101",
                "created_at": "2026-11-24T00:00:00Z",
                "updated_at": "2026-11-24T00:00:00Z"
            },
            {
                "id": 102,
                "title": "CI run commit intermediario",
                "status": "running",
                "event": "push",
                "head_branch": "feat/my-feature",
                "head_sha": "old_sha_2",
                "html_url": "https://gambi.2lp.in/lumen/test/actions/runs/102",
                "created_at": "2026-11-24T00:05:00Z",
                "updated_at": "2026-11-24T00:05:00Z"
            },
            {
                "id": 103,
                "title": "CI run commit mais novo",
                "status": "waiting",
                "event": "push",
                "head_branch": "feat/my-feature",
                "head_sha": "latest_sha",
                "html_url": "https://gambi.2lp.in/lumen/test/actions/runs/103",
                "created_at": "2026-11-24T00:10:00Z",
                "updated_at": "2026-11-24T00:10:00Z"
            },
            {
                "id": 104,
                "title": "CI run em outra branch",
                "status": "waiting",
                "event": "push",
                "head_branch": "main",
                "head_sha": "main_sha",
                "html_url": "https://gambi.2lp.in/lumen/test/actions/runs/104",
                "created_at": "2026-11-24T00:08:00Z",
                "updated_at": "2026-11-24T00:08:00Z"
            },
            {
                "id": 105,
                "title": "CI run ja concluida",
                "status": "success",
                "event": "push",
                "head_branch": "feat/my-feature",
                "head_sha": "old_sha_0",
                "html_url": "https://gambi.2lp.in/lumen/test/actions/runs/105",
                "created_at": "2026-11-23T23:50:00Z",
                "updated_at": "2026-11-23T23:55:00Z"
            }
        ]
    });

    let runs: Vec<ForgeActionRun> = parse_action_runs_json(&raw);
    
    // Quando um novo commit 'latest_sha' chega na branch 'feat/my-feature',
    // as runs 101 (waiting) e 102 (running) devem ser identificadas para cancelamento.
    // A run 103 tem o commit mais recente (não cancela).
    // A run 104 é de outra branch (não cancela).
    // A run 105 já está em status 'success' (não cancela).
    let to_cancel = find_obsolete_runs_to_cancel(&runs, "feat/my-feature", "latest_sha");
    
    let cancelled_ids: Vec<u64> = to_cancel.iter().map(|r| r.id).collect();
    assert_eq!(cancelled_ids, vec![101, 102]);
}
