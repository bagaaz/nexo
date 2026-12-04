//! Integridade dos dados: busca (FTS) em dia com as edições, histórico de atividades, contadores, cascatas e ordenação.
use nexo::db::{CreateIssueInput, Db, IssueFilter, UpdateIssueInput};
use rusqlite::params;

fn setup() -> (Db, String) {
    let db = Db::open_in_memory().unwrap();
    let p = db.create_project("Integridade", "INT", "", "").unwrap();
    (db, p.id)
}
fn mk(db: &Db, pid: &str, name: &str) -> nexo::db::Issue {
    db.create_issue(CreateIssueInput { project_id: pid.into(), name: name.into(), ..Default::default() }).unwrap()
}
fn found(db: &Db, q: &str) -> Vec<String> {
    let mut v: Vec<String> = db.list_issues(&IssueFilter { search: Some(q.into()), ..Default::default() }).unwrap().into_iter().map(|i| i.key).collect();
    v.sort();
    v
}
fn state(db: &Db, pid: &str, group: &str) -> String {
    db.list_states(pid).unwrap().into_iter().find(|s| s.group == group).unwrap().id
}

#[test]
fn issue_search_stays_in_sync_with_edits_and_deletes() {
    let (db, pid) = setup();
    let a = mk(&db, &pid, "Relatório mensal de vendas");
    let b = db.create_issue(CreateIssueInput { project_id: pid.clone(), name: "Outra coisa".into(), description_html: Some("<p>falar com <b>financeiro</b></p>".into()), ..Default::default() }).unwrap();

    // título, descrição (sem as tags), chave e prefixo
    assert_eq!(found(&db, "relatório"), [a.key.clone()]);
    assert_eq!(found(&db, "Relat"), [a.key.clone()], "prefixo");
    assert_eq!(found(&db, "financeiro"), [b.key.clone()]);
    assert_eq!(found(&db, "bold"), Vec::<String>::new());
    assert_eq!(found(&db, &a.key), [a.key.clone()], "pela chave");
    assert_eq!(found(&db, "relatorio"), [a.key.clone()], "sem acento acha com acento");
    assert_eq!(found(&db, "VENDAS mensal"), [a.key.clone()], "várias palavras, qualquer ordem e caixa");

    // renomear: some o nome antigo, aparece o novo
    db.update_issue(&a.id, UpdateIssueInput { name: Some("Balanço trimestral".into()), ..Default::default() }).unwrap();
    assert!(found(&db, "vendas").is_empty(), "nome antigo continua achando");
    assert_eq!(found(&db, "balanço"), [a.key.clone()]);
    // descrição editada
    db.update_issue(&b.id, UpdateIssueInput { description_html: Some("<p>agora é sobre jurídico</p>".into()), ..Default::default() }).unwrap();
    assert!(found(&db, "financeiro").is_empty());
    assert_eq!(found(&db, "jurídico"), [b.key.clone()]);
    // só mudar prioridade não perde o item da busca
    db.update_issue(&a.id, UpdateIssueInput { priority: Some("high".into()), ..Default::default() }).unwrap();
    assert_eq!(found(&db, "balanço"), [a.key.clone()]);

    // apagar: some da busca
    db.delete_issue(&a.id).unwrap();
    assert!(found(&db, "balanço").is_empty());
    assert!(found(&db, &a.key).is_empty());

    // entradas hostis não quebram nem devolvem tudo
    for q in ["\"", "'", "*", "(", ")", "AND", "OR", "NOT", "NEAR(", "a OR", "--", ";", "\\", "%", "_", "título: x", "\u{0}"] {
        let r = db.list_issues(&IssueFilter { search: Some(q.into()), ..Default::default() });
        assert!(r.is_ok(), "busca {q:?} falhou: {:?}", r.err());
    }
}

#[test]
fn page_search_stays_in_sync() {
    let (db, pid) = setup();
    let pg = db.create_page(Some(&pid), None, "Guia de onboarding", "<p>passo a passo inicial</p>").unwrap();
    let names = |q: &str| db.search_pages(q).unwrap().into_iter().map(|p| p.name).collect::<Vec<_>>();
    assert_eq!(names("onboarding"), ["Guia de onboarding"]);
    assert_eq!(names("passo"), ["Guia de onboarding"]);
    db.update_page(&pg.id, Some("Manual de entrada"), Some("<p>checklist</p>")).unwrap();
    assert!(names("onboarding").is_empty() && names("passo").is_empty(), "texto antigo ainda indexado");
    assert_eq!(names("checklist"), ["Manual de entrada"]);
    db.set_page_archived(&pg.id, true).unwrap();
    assert!(names("checklist").is_empty(), "arquivada fora da busca");
    db.set_page_archived(&pg.id, false).unwrap();
    assert_eq!(names("checklist").len(), 1);
    db.delete_page(&pg.id).unwrap();
    assert!(names("checklist").is_empty());
    assert!(db.search_pages("\"*(").is_ok());
}

#[test]
fn activity_log_records_real_changes_only() {
    let (db, pid) = setup();
    let i = mk(&db, &pid, "Rastreado");
    let log = |db: &Db| db.list_activities(&i.id).unwrap();
    let base = log(&db).len();
    assert!(base >= 1, "criação registrada");

    db.update_issue(&i.id, UpdateIssueInput { priority: Some("urgent".into()), ..Default::default() }).unwrap();
    let a = &log(&db)[0];
    assert_eq!((a.field.as_deref(), a.old_value.as_deref(), a.new_value.as_deref()), (Some("priority"), Some("none"), Some("urgent")));
    assert_eq!(log(&db).len(), base + 1);

    // repetir o mesmo valor não gera ruído
    db.update_issue(&i.id, UpdateIssueInput { priority: Some("urgent".into()), name: Some("Rastreado".into()), ..Default::default() }).unwrap();
    assert_eq!(log(&db).len(), base + 1, "sem mudança, sem atividade");

    let done = state(&db, &pid, "completed");
    db.update_issue(&i.id, UpdateIssueInput { state: Some(done), ..Default::default() }).unwrap();
    assert!(log(&db).iter().any(|a| a.field.as_deref() == Some("state")), "{:?}", log(&db));
    db.update_issue(&i.id, UpdateIssueInput { name: Some("Renomeado".into()), ..Default::default() }).unwrap();
    assert!(log(&db).iter().any(|a| a.field.as_deref() == Some("name") && a.new_value.as_deref() == Some("Renomeado")));
    db.create_comment(&i.id, "<p>oi</p>").unwrap();
    assert!(log(&db).iter().any(|a| a.field.as_deref() == Some("comment") && a.new_value.as_deref() == Some("oi")), "{:?}", log(&db).iter().map(|a| (a.verb.clone(), a.field.clone())).collect::<Vec<_>>());
    // mais recente primeiro
    let times: Vec<_> = log(&db).iter().map(|a| a.created_at.clone()).collect();
    assert!(times.windows(2).all(|w| w[0] >= w[1]), "{times:?}");
}

#[test]
fn dashboard_counters_match_the_data() {
    let (db, pid) = setup();
    let before = db.dashboard_stats();
    let late = db.create_issue(CreateIssueInput { project_id: pid.clone(), name: "Atrasado".into(), target_date: Some("2000-01-01".into()), ..Default::default() }).unwrap();
    let doing = mk(&db, &pid, "Fazendo");
    let done = mk(&db, &pid, "Feito");
    let arch = mk(&db, &pid, "Arquivado");
    db.update_issue(&doing.id, UpdateIssueInput { state: Some(state(&db, &pid, "started")), ..Default::default() }).unwrap();
    db.update_issue(&done.id, UpdateIssueInput { state: Some(state(&db, &pid, "completed")), ..Default::default() }).unwrap();
    db.update_issue(&arch.id, UpdateIssueInput { state: Some(state(&db, &pid, "cancelled")), ..Default::default() }).unwrap();
    db.update_issue(&arch.id, UpdateIssueInput { archived: Some(true), ..Default::default() }).unwrap();
    let s = db.dashboard_stats();
    assert_eq!(s.total_issues - before.total_issues, 3, "arquivado não entra no total");
    assert_eq!(s.open_issues - before.open_issues, 2, "atrasado + fazendo");
    assert_eq!(s.started_issues - before.started_issues, 1);
    assert_eq!(s.completed_issues - before.completed_issues, 1);
    assert_eq!(s.overdue_issues - before.overdue_issues, 1);
    // concluir o atrasado tira da conta de atrasados
    db.update_issue(&late.id, UpdateIssueInput { state: Some(state(&db, &pid, "completed")), ..Default::default() }).unwrap();
    assert_eq!(db.dashboard_stats().overdue_issues, before.overdue_issues);
    // projeto arquivado sai do total de projetos
    let np = db.create_project("Outro", "OUT", "", "").unwrap();
    assert_eq!(db.dashboard_stats().total_projects, before.total_projects + 1);
    db.update_project(&np.id, None, None, None, Some(true)).unwrap();
    assert_eq!(db.dashboard_stats().total_projects, before.total_projects);
}

#[test]
fn deleting_things_cleans_up_their_dependents() {
    let (db, pid) = setup();
    let a = mk(&db, &pid, "A");
    let b = mk(&db, &pid, "B");
    let lb = db.create_label(&pid, "tag", "#ff0000", "", None).unwrap().id;
    let cy = db.create_cycle(&pid, "C", "", Some("2090-01-01".into()), Some("2090-01-14".into())).unwrap();
    let md = db.create_module(&pid, "M", "", None, None, None).unwrap();
    db.update_issue(&a.id, UpdateIssueInput { labels: Some(vec![lb.clone()]), cycle: Some(Some(cy.id.clone())), modules: Some(vec![md.id.clone()]), ..Default::default() }).unwrap();
    db.create_relation(&a.id, &b.id, "blocking").unwrap();
    let c = db.create_issue(CreateIssueInput { project_id: pid.clone(), name: "Filho de A".into(), parent: Some(a.id.clone()), ..Default::default() }).unwrap();
    assert_eq!(db.get_issue(&a.id).unwrap().sub_issues_count, 1);

    // etiqueta apagada some do item
    db.delete_label(&lb).unwrap();
    assert!(db.get_issue(&a.id).unwrap().labels.is_empty());
    // ciclo/módulo apagados: o item fica, sem vínculo
    db.delete_cycle(&cy.id).unwrap();
    assert_eq!(db.get_issue(&a.id).unwrap().cycle_id, None);
    db.delete_module(&md.id).unwrap();
    assert!(db.get_issue(&a.id).unwrap().module_ids.is_empty());

    // item apagado: a relação some do outro lado e o bloqueio some; o filho continua existindo
    assert!(db.get_issue(&b.id).unwrap().is_blocked);
    db.delete_issue(&a.id).unwrap();
    assert!(db.list_relations(&b.id).unwrap().is_empty(), "relação com item apagado");
    assert!(!db.get_issue(&b.id).unwrap().is_blocked);
    let kid = db.get_issue(&c.id).unwrap();
    assert_eq!(kid.name, "Filho de A");
    assert!(db.list_issues(&IssueFilter { project_id: Some(pid.clone()), ..Default::default() }).unwrap().iter().any(|i| i.id == c.id));
    // apagado não volta por nenhum caminho
    assert!(db.get_issue(&a.id).is_err());
    assert!(db.get_issue_by_identifier(&a.key).is_err());
    assert!(db.list_issues(&IssueFilter { project_id: Some(pid), ..Default::default() }).unwrap().iter().all(|i| i.id != a.id));
}

#[test]
fn ordering_options_are_stable_and_correct() {
    let (db, pid) = setup();
    let mk2 = |n: &str, prio: &str, due: Option<&str>| db.create_issue(CreateIssueInput { project_id: pid.clone(), name: n.into(), priority: Some(prio.into()), target_date: due.map(Into::into), ..Default::default() }).unwrap();
    let a = mk2("A", "low", Some("2030-03-01"));
    let b = mk2("B", "urgent", None);
    let c = mk2("C", "high", Some("2030-01-01"));
    let order = |ob: Option<&str>| -> Vec<String> {
        db.list_issues(&IssueFilter { project_id: Some(pid.clone()), order_by: ob.map(Into::into), ..Default::default() }).unwrap().into_iter().map(|i| i.name).collect()
    };
    assert_eq!(order(Some("priority")), ["B", "C", "A"]);
    assert_eq!(order(Some("target_date")), ["C", "A", "B"], "sem prazo por último");
    // sort_order: criados em sequência no mesmo estado ficam na ordem de criação
    assert_eq!(order(None), ["A", "B", "C"]);
    // created_at desc: o mais novo primeiro (força datas distintas)
    for (i, id) in [&a.id, &b.id, &c.id].iter().enumerate() {
        db.conn.execute("UPDATE issues SET created_at = ?1, updated_at = ?2 WHERE id = ?3", params![format!("2030-01-0{}T00:00:00.000Z", i + 1), format!("2030-02-0{}T00:00:00.000Z", 3 - i), id]).unwrap();
    }
    assert_eq!(order(Some("-created_at")), ["C", "B", "A"]);
    assert_eq!(order(Some("created_at")), ["A", "B", "C"]);
    assert_eq!(order(Some("-updated_at")), ["A", "B", "C"]);
    assert_eq!(order(Some("campo-invalido")).len(), 3, "ordem desconhecida cai no padrão sem erro");
}
