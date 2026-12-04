//! Várias conexões escrevendo no mesmo banco ao mesmo tempo (API HTTP + "janela" + MCP): nada se perde nem repete.
use nexo::api::spawn_http_server;
use nexo::db::{CreateIssueInput, Db, IssueFilter};
use serde_json::json;
use std::collections::HashSet;
use std::sync::Arc;

#[test]
fn parallel_writers_get_unique_contiguous_sequence_ids() {
    let path = std::env::temp_dir().join(format!("nexo-conc-{}.db", std::process::id()));
    let _ = std::fs::remove_file(&path);
    let ui_db = Db::open(&path).unwrap(); // a "janela"
    let pid = ui_db.create_project("Conc", "CON", "", "").unwrap().id;
    let key = ui_db.get_settings().api_key;
    let port = spawn_http_server(path.clone(), 0, Arc::new(|| {})).unwrap();
    let base = format!("http://127.0.0.1:{port}");

    const HTTP_THREADS: usize = 6;
    const PER: usize = 25;
    let mut handles = Vec::new();
    for t in 0..HTTP_THREADS {
        let (base, key, pid) = (base.clone(), key.clone(), pid.clone());
        handles.push(std::thread::spawn(move || {
            let mut failures = Vec::new();
            for n in 0..PER {
                let r = ureq::post(&format!("{base}/api/v1/workspaces/local/projects/{pid}/work-items/"))
                    .set("X-API-Key", &key)
                    .send_string(&json!({"name": format!("http-{t}-{n}")}).to_string());
                if let Err(e) = r {
                    failures.push(e.to_string());
                }
            }
            failures
        }));
    }
    // MCP em outra conexão e a "janela" na conexão principal, ao mesmo tempo
    let mcp_path = path.clone();
    let mcp_pid = pid.clone();
    handles.push(std::thread::spawn(move || {
        let db = Db::open(&mcp_path).unwrap();
        let mut failures = Vec::new();
        for n in 0..PER {
            let req = json!({"jsonrpc":"2.0","id":n,"method":"tools/call","params":{"name":"workitem","arguments":{"action":"create","project_id":mcp_pid,"name":format!("mcp-{n}")}}});
            let out = nexo::mcp::handle_mcp_raw(&db, &req.to_string());
            let r = out.response.unwrap()["result"].clone();
            if r["isError"] == true {
                failures.push(format!("mcp {n}: {}", r["content"][0]["text"]));
            }
        }
        failures
    }));
    let mut ui_failures = Vec::new();
    for n in 0..PER {
        if let Err(e) = ui_db.create_issue(CreateIssueInput { project_id: pid.clone(), name: format!("ui-{n}"), ..Default::default() }) {
            ui_failures.push(e);
        }
    }
    let mut all_failures = ui_failures;
    for h in handles {
        all_failures.extend(h.join().unwrap());
    }
    assert!(all_failures.is_empty(), "{} escritas falharam, ex.: {:?}", all_failures.len(), &all_failures[..all_failures.len().min(3)]);

    let issues = ui_db.list_issues(&IssueFilter { project_id: Some(pid), ..Default::default() }).unwrap();
    let expected = HTTP_THREADS * PER + PER + PER;
    assert_eq!(issues.len(), expected, "alguma escrita se perdeu");
    let keys: HashSet<_> = issues.iter().map(|i| i.key.clone()).collect();
    assert_eq!(keys.len(), expected, "chaves repetidas");
    let names: HashSet<_> = issues.iter().map(|i| i.name.clone()).collect();
    assert_eq!(names.len(), expected);
    for n in 1..=expected {
        assert!(keys.contains(&format!("CON-{n}")), "buraco na sequência: falta CON-{n}");
    }
    let _ = std::fs::remove_file(path);
}

/// Só conexões diretas, sem HTTP no meio: a janela entre reservar e usar o número da sequência fica bem mais exposta.
#[test]
fn direct_connections_never_collide_on_sequence_ids() {
    let path = std::env::temp_dir().join(format!("nexo-conc2-{}.db", std::process::id()));
    let _ = std::fs::remove_file(&path);
    let pid = Db::open(&path).unwrap().create_project("Direto", "DIR", "", "").unwrap().id;
    const THREADS: usize = 4;
    const PER: usize = 30;
    let handles: Vec<_> = (0..THREADS)
        .map(|t| {
            let (path, pid) = (path.clone(), pid.clone());
            std::thread::spawn(move || {
                let db = Db::open(&path).unwrap();
                (0..PER)
                    .filter_map(|n| db.create_issue(CreateIssueInput { project_id: pid.clone(), name: format!("d-{t}-{n}"), ..Default::default() }).err())
                    .collect::<Vec<_>>()
            })
        })
        .collect();
    let errors: Vec<String> = handles.into_iter().flat_map(|h| h.join().unwrap()).collect();
    assert!(errors.is_empty(), "{} falhas, ex.: {:?}", errors.len(), &errors[..errors.len().min(2)]);
    let db = Db::open(&path).unwrap();
    let issues = db.list_issues(&IssueFilter { project_id: Some(pid), ..Default::default() }).unwrap();
    assert_eq!(issues.len(), THREADS * PER);
    let seqs: HashSet<i64> = issues.iter().map(|i| i.sequence_id).collect();
    assert_eq!(seqs.len(), THREADS * PER);
    assert_eq!((seqs.iter().min(), seqs.iter().max()), (Some(&1), Some(&((THREADS * PER) as i64))), "sequência contínua, sem buracos");
    let _ = std::fs::remove_file(path);
}
