//! Fuso horário: datas gravadas em UTC precisam virar o dia LOCAL na hora de comparar com datas locais.
//! Arquivo próprio porque `TZ` é global do processo.
use nexo::db::{CreateIssueInput, Db};
use rusqlite::params;

#[test]
fn burndown_counts_completion_on_the_local_day_not_the_utc_day() {
    std::env::set_var("TZ", "America/Sao_Paulo"); // UTC-3
    let db = Db::open_in_memory().unwrap();
    let p = db.create_project("TZ", "TZP", "", "").unwrap();
    let done = db.list_states(&p.id).unwrap().into_iter().find(|s| s.group == "completed").unwrap().id;
    let a = db.create_issue(CreateIssueInput { project_id: p.id.clone(), name: "A".into(), ..Default::default() }).unwrap();
    let b = db.create_issue(CreateIssueInput { project_id: p.id.clone(), name: "B".into(), ..Default::default() }).unwrap();
    let cy = db.create_cycle(&p.id, "Passado", "", Some("2020-01-10".into()), Some("2020-01-16".into())).unwrap();
    for id in [&a.id, &b.id] {
        db.conn.execute("INSERT INTO cycle_issues (issue_id, cycle_id) VALUES (?1, ?2)", params![id, cy.id]).unwrap();
    }
    // A: concluída às 22:30 do dia 14 em São Paulo = 01:30 do dia 15 em UTC. B: ao meio-dia do dia 12 (mesma data nos dois).
    db.conn.execute("UPDATE issues SET state_id = ?1, completed_at = '2020-01-15T01:30:00.000Z' WHERE id = ?2", params![done, a.id]).unwrap();
    db.conn.execute("UPDATE issues SET state_id = ?1, completed_at = '2020-01-12T15:00:00.000Z' WHERE id = ?2", params![done, b.id]).unwrap();

    let pts = db.cycle_burndown(&cy.id).unwrap();
    let rem = |d: &str| pts.iter().find(|p| p.date == d).unwrap().remaining.unwrap();
    assert_eq!(rem("2020-01-11"), 2.0);
    assert_eq!(rem("2020-01-12"), 1.0, "B concluída no dia 12");
    assert_eq!(rem("2020-01-13"), 1.0);
    assert_eq!(rem("2020-01-14"), 0.0, "A foi concluída às 22:30 do dia 14 (hora local): conta no dia 14, não no 15");
    assert_eq!(rem("2020-01-15"), 0.0);
}
