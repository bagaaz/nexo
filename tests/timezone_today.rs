//! "Hoje" é o dia LOCAL do usuário (atrasado, today() do PQL), nunca o dia em UTC.
//! Escolhe um fuso em que o dia local difere do dia UTC agora, para o teste ser determinístico a qualquer hora.
use chrono::{Duration, Local, Timelike, Utc};
use nexo::db::{CreateIssueInput, Db, IssueFilter};

#[test]
fn overdue_and_today_follow_the_local_day() {
    // UTC antes do meio-dia: UTC-12 está um dia atrás; depois: UTC+14 está um dia à frente.
    let tz = if Utc::now().hour() < 12 { "Etc/GMT+12" } else { "Etc/GMT-14" };
    std::env::set_var("TZ", tz);
    let today = Local::now().date_naive();
    assert_ne!(today, Utc::now().date_naive(), "o fuso escolhido precisa mudar o dia ({tz})");
    let d = |n: i64| (today + Duration::days(n)).format("%Y-%m-%d").to_string();

    let db = Db::open_in_memory().unwrap();
    let p = db.create_project("Hoje", "HJ", "", "").unwrap();
    let mk = |name: &str, due: String| db.create_issue(CreateIssueInput { project_id: p.id.clone(), name: name.into(), target_date: Some(due), ..Default::default() }).unwrap();
    mk("ontem", d(-1));
    mk("hoje", d(0));
    mk("amanha", d(1));

    let names = |pql: &str| {
        let mut v: Vec<String> = db.list_issues(&IssueFilter { project_id: Some(p.id.clone()), pql: Some(pql.into()), ..Default::default() }).unwrap().into_iter().map(|i| i.name).collect();
        v.sort();
        v
    };
    assert_eq!(names("isOverdue()"), ["ontem"], "vence hoje ainda não está atrasado");
    assert_eq!(names("dueDate = today()"), ["hoje"]);
    assert_eq!(names("dueDate < today()"), ["ontem"]);
    assert_eq!(names("dueDate >= today()"), ["amanha", "hoje"]);

    // painel: o contador de atrasados concorda com o filtro (o projeto de exemplo pode ter os seus; compara a diferença)
    let seed_overdue = db.list_issues(&IssueFilter { pql: Some("isOverdue()".into()), ..Default::default() }).unwrap().len() as i64;
    assert_eq!(db.dashboard_stats().overdue_issues, seed_overdue, "painel e filtro precisam contar o mesmo");
}
