//! Horário de verão e fusos com minutos quebrados: o dia local de uma conclusão em UTC tem de sair certo.
//! O `chrono` guarda o fuso da primeira consulta e ignora trocas de `TZ` no mesmo processo: cada caso roda em um processo filho.
use nexo::db::{CreateIssueInput, Db};
use rusqlite::params;

/// Roda um caso em um processo filho (este mesmo binário de teste, só o `child_probe`) com `TZ` definido.
fn day_counted(tz: &str, start: &str, end: &str, completed_utc: &str) -> String {
    let out = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "child_probe", "--nocapture", "--test-threads=1"])
        .env("TZ", tz)
        .env("DST_CASE", format!("{start}|{end}|{completed_utc}"))
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    text.lines().find_map(|l| l.split_once("RESULT=").map(|(_, r)| r.trim().to_string())).unwrap_or_else(|| panic!("filho falhou: {text} {}", String::from_utf8_lossy(&out.stderr)))
}

/// Corpo do filho: não faz nada quando roda como teste normal.
#[test]
fn child_probe() {
    let Ok(case) = std::env::var("DST_CASE") else { return };
    let [start, end, completed_utc] = case.split('|').collect::<Vec<_>>()[..] else { panic!("caso inválido") };
    let db = Db::open_in_memory().unwrap();
    let p = db.create_project("TZ", "TZD", "", "").unwrap();
    let done = db.list_states(&p.id).unwrap().into_iter().find(|s| s.group == "completed").unwrap().id;
    let a = db.create_issue(CreateIssueInput { project_id: p.id.clone(), name: "A".into(), ..Default::default() }).unwrap();
    let cy = db.create_cycle(&p.id, "C", "", Some(start.into()), Some(end.into())).unwrap();
    db.conn.execute("INSERT INTO cycle_issues (issue_id, cycle_id) VALUES (?1, ?2)", params![a.id, cy.id]).unwrap();
    db.conn.execute("UPDATE issues SET state_id = ?1, completed_at = ?2 WHERE id = ?3", params![done, completed_utc, a.id]).unwrap();
    let day = db.cycle_burndown(&cy.id).unwrap().iter().find(|p| p.remaining == Some(0.0)).map(|p| p.date.clone()).unwrap_or_else(|| "nunca".into());
    println!("RESULT={day}");
}

#[test]
fn local_day_is_right_across_dst_and_odd_offsets() {
    // Nova York, início do horário de verão (10/03/2024, 02:00 EST -> 03:00 EDT; UTC-5 antes, UTC-4 depois)
    assert_eq!(day_counted("America/New_York", "2024-03-08", "2024-03-12", "2024-03-10T06:30:00.000Z"), "2024-03-10", "01:30 EST");
    assert_eq!(day_counted("America/New_York", "2024-03-08", "2024-03-12", "2024-03-11T03:30:00.000Z"), "2024-03-10", "23:30 EDT ainda é dia 10");
    assert_eq!(day_counted("America/New_York", "2024-03-08", "2024-03-12", "2024-03-11T04:30:00.000Z"), "2024-03-11", "00:30 EDT");
    // fim do horário de verão (03/11/2024, 02:00 EDT -> 01:00 EST): a hora 01:30 acontece duas vezes, sempre no dia 3
    assert_eq!(day_counted("America/New_York", "2024-11-01", "2024-11-05", "2024-11-03T05:30:00.000Z"), "2024-11-03", "01:30 EDT");
    assert_eq!(day_counted("America/New_York", "2024-11-01", "2024-11-05", "2024-11-03T06:30:00.000Z"), "2024-11-03", "01:30 EST (repetida)");
    assert_eq!(day_counted("America/New_York", "2024-11-01", "2024-11-05", "2024-11-04T04:59:00.000Z"), "2024-11-03", "23:59 EST");
    // Londres, verão (UTC+1): 23:30Z já é dia seguinte
    assert_eq!(day_counted("Europe/London", "2024-07-08", "2024-07-12", "2024-07-10T23:30:00.000Z"), "2024-07-11");
    assert_eq!(day_counted("Europe/London", "2024-01-08", "2024-01-12", "2024-01-10T23:30:00.000Z"), "2024-01-10", "inverno: UTC+0");
    // Índia (UTC+5:30) e Nepal (UTC+5:45)
    assert_eq!(day_counted("Asia/Kolkata", "2024-05-08", "2024-05-12", "2024-05-10T18:29:00.000Z"), "2024-05-10", "23:59 IST");
    assert_eq!(day_counted("Asia/Kolkata", "2024-05-08", "2024-05-12", "2024-05-10T18:30:00.000Z"), "2024-05-11", "00:00 IST");
    assert_eq!(day_counted("Asia/Kathmandu", "2024-05-08", "2024-05-12", "2024-05-10T18:14:00.000Z"), "2024-05-10", "23:59 NPT");
    assert_eq!(day_counted("Asia/Kathmandu", "2024-05-08", "2024-05-12", "2024-05-10T18:15:00.000Z"), "2024-05-11", "00:00 NPT");
    // Fuso extremo a leste (UTC+14) e a oeste (UTC-12)
    assert_eq!(day_counted("Pacific/Kiritimati", "2024-05-08", "2024-05-12", "2024-05-10T10:00:00.000Z"), "2024-05-11");
    assert_eq!(day_counted("Etc/GMT+12", "2024-05-08", "2024-05-12", "2024-05-11T11:59:00.000Z"), "2024-05-10");
}
