//! Migração: o histórico do git tem um único esquema (desde o primeiro commit), então "bancos antigos" são
//! variações dele: colunas ausentes uma a uma, índices de busca ausentes/vazios, e dados inseridos sem passar pelo app.
use nexo::db::{Db, IssueFilter};

fn tmp(tag: &str) -> std::path::PathBuf {
    let p = std::env::temp_dir().join(format!("nexo-mig-{tag}-{}.db", std::process::id()));
    for ext in ["", "-wal", "-shm"] {
        let _ = std::fs::remove_file(format!("{}{ext}", p.display()));
    }
    p
}

fn seed(path: &std::path::Path) -> (String, String) {
    let db = Db::open(path).unwrap();
    let p = db.create_project("Legado", "LEG", "", "").unwrap();
    let i = db.create_issue(nexo::db::CreateIssueInput { project_id: p.id.clone(), name: "Relatório antigo".into(), description_html: Some("<p>texto do passado</p>".into()), ..Default::default() }).unwrap();
    db.create_page(Some(&p.id), None, "Página antiga", "<p>conteúdo velho</p>").unwrap();
    (p.id, i.id)
}

fn search(db: &Db, q: &str) -> usize {
    db.list_issues(&IssueFilter { search: Some(q.into()), ..Default::default() }).unwrap().len()
}

#[test]
fn each_missing_column_is_added_independently() {
    for drop in [
        "ALTER TABLE issues DROP COLUMN estimate_point",
        "ALTER TABLE projects DROP COLUMN estimate_system",
    ] {
        let path = tmp("col");
        let (pid, iid) = seed(&path);
        rusqlite::Connection::open(&path).unwrap().execute_batch(drop).unwrap();
        let db = Db::open(&path).unwrap();
        assert_eq!(db.get_issue(&iid).unwrap().name, "Relatório antigo", "{drop}");
        db.set_project_estimate_system(&pid, "fibonacci").unwrap();
        db.set_issue_estimate(&iid, Some("5")).unwrap();
        assert_eq!(db.get_issue(&iid).unwrap().estimate_point.as_deref(), Some("5"), "{drop}");
    }
}

#[test]
fn missing_or_empty_search_index_does_not_hide_existing_data() {
    for (tag, sql) in [
        ("vazio", "DELETE FROM issues_fts; DELETE FROM pages_fts;"),
        ("ausente", "DROP TABLE issues_fts; DROP TABLE pages_fts;"),
    ] {
        let path = tmp("fts");
        seed(&path);
        rusqlite::Connection::open(&path).unwrap().execute_batch(sql).unwrap();
        let db = Db::open(&path).unwrap();
        assert_eq!(search(&db, "relatório"), 1, "{tag}: item antigo sumiu da busca após abrir");
        assert_eq!(db.search_pages("velho").unwrap().len(), 1, "{tag}: página antiga sumiu da busca");
        // e o que se cria depois continua entrando no índice
        let pid = db.list_projects(false).unwrap().iter().find(|p| p.identifier == "LEG").unwrap().id.clone();
        db.create_issue(nexo::db::CreateIssueInput { project_id: pid, name: "Novo item".into(), ..Default::default() }).unwrap();
        assert_eq!(search(&db, "novo"), 1, "{tag}");
    }
}

#[test]
fn rows_written_outside_the_app_are_usable() {
    // simula um banco montado por script/outra ferramenta: sem linhas de sequência, sem atividade, sem FTS
    let path = tmp("raw");
    let (pid, _) = seed(&path);
    let raw = rusqlite::Connection::open(&path).unwrap();
    raw.execute("DELETE FROM project_sequences WHERE project_id = ?1", [&pid]).unwrap();
    drop(raw);
    let db = Db::open(&path).unwrap();
    let r = db.create_issue(nexo::db::CreateIssueInput { project_id: pid, name: "Depois do script".into(), ..Default::default() });
    assert!(r.is_ok(), "sem linha em project_sequences o app não consegue criar itens: {:?}", r.err());
    assert_eq!(r.unwrap().sequence_id, 2, "continua depois do maior número já usado (LEG-1)");
}
