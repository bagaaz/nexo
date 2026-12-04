//! Import de um Plane oficial: servidor falso com o formato da API v1, cobrindo variações e falhas.
use nexo::db::{Db, IssueFilter};
use nexo::plane_import::import_from_plane;
use serde_json::{json, Value};

/// Sobe um "Plane" cujas rotas vêm de `route(url) -> Option<(status, corpo)>`; sem rota, 404. Exige X-API-Key = "k".
fn fake(route: impl Fn(&str) -> Option<(u16, Value)> + Send + 'static) -> String {
    let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
    let base = format!("http://127.0.0.1:{}", server.server_addr().to_ip().unwrap().port());
    std::thread::spawn(move || {
        for req in server.incoming_requests() {
            let authed = req.headers().iter().any(|h| h.field.equiv("X-API-Key") && h.value.as_str() == "k");
            let (code, body) = if !authed { (401, json!({})) } else { route(req.url()).unwrap_or((404, json!({}))) };
            let _ = req.respond(tiny_http::Response::from_string(body.to_string()).with_status_code(code));
        }
    });
    base
}

fn page(items: Vec<Value>) -> Value {
    json!({ "results": items, "next_page_results": false, "next_cursor": "" })
}

fn run(db: &Db, base: &str) -> Result<nexo::plane_import::Summary, String> {
    import_from_plane(db, base, "ws", "k", &|_| {})
}

fn issues_of(db: &Db, ident: &str) -> Vec<nexo::db::Issue> {
    let p = db.list_projects(true).unwrap().into_iter().find(|p| p.identifier == ident).unwrap();
    db.list_issues(&IssueFilter { project_id: Some(p.id), ..Default::default() }).unwrap()
}

#[test]
fn rejects_bad_input_without_calling_the_server() {
    let db = Db::open_in_memory().unwrap();
    for (base, slug, key) in [("localhost", "ws", "k"), ("http://x", "", "k"), ("http://x", "ws", "  "), ("ftp://x", "ws", "k")] {
        let e = import_from_plane(&db, base, slug, key, &|_| {}).unwrap_err();
        assert!(e.contains("Informe"), "{base}/{slug}/{key}: {e}");
    }
}

#[test]
fn friendly_errors_for_auth_missing_workspace_and_unreachable() {
    let db = Db::open_in_memory().unwrap();
    let base = fake(|_| None); // tudo 404
    assert!(import_from_plane(&db, &base, "ws", "errada", &|_| {}).unwrap_err().contains("API key"));
    assert!(run(&db, &base).unwrap_err().contains("não encontrado"));
    let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let e = run(&db, &format!("http://127.0.0.1:{port}")).unwrap_err();
    assert!(e.contains("não foi possível acessar"), "{e}");
    let bad = fake(|_| Some((200, json!("isto não é uma lista")))); // JSON válido mas sem results
    assert_eq!(run(&db, &bad).unwrap().projects, 0);
}

#[test]
fn falls_back_to_legacy_issues_path_and_accepts_plain_arrays() {
    let base = fake(|u| {
        if u.contains("/workspaces/ws/projects/p1/issues/") && u.contains("/comments/") {
            Some((200, json!([{ "comment_html": "<p>c</p>" }]))) // lista simples, sem envelope
        } else if u.contains("/projects/p1/issues/") && u.contains("/links/") {
            Some((200, json!([{ "title": "Doc", "url": "https://exemplo.com" }])))
        } else if u.contains("/projects/p1/issues/") {
            Some((200, json!([{ "id": "i1", "sequence_id": 1, "name": "Antigo", "labels": [] }])))
        } else if u.contains("/projects/p1/states/") || u.contains("/projects/p1/labels/") {
            Some((200, page(vec![])))
        } else if u.contains("/projects/p1/work-items/") {
            Some((404, json!({}))) // Plane antigo não conhece work-items
        } else if u.contains("/workspaces/ws/projects/") {
            Some((200, json!([{ "id": "p1", "name": "Velho", "identifier": "old", "description": "" }])))
        } else {
            None
        }
    });
    let db = Db::open_in_memory().unwrap();
    let sum = run(&db, &base).unwrap();
    assert_eq!((sum.projects, sum.issues, sum.comments), (1, 1, 1), "{:?}", sum.warnings);
    let it = &issues_of(&db, "OLD")[0]; // identificador vem em maiúsculas
    assert_eq!(it.key, "OLD-1");
    assert_eq!(db.list_links(&it.id).unwrap().len(), 1);
    assert_eq!(db.list_comments(&it.id).unwrap().len(), 1);
}

#[test]
fn reuses_existing_project_state_and_label_and_creates_missing_ones() {
    let db = Db::open_in_memory().unwrap();
    let mine = db.create_project("Meu", "MEU", "", "").unwrap();
    let lb = db.create_label(&mine.id, "Bug", "#f00", "", None).unwrap();
    let base = fake(|u| {
        if u.contains("/comments/") || u.contains("/links/") {
            Some((200, page(vec![])))
        } else if u.contains("/projects/p1/work-items/") {
            Some((200, page(vec![json!({ "id": "i1", "sequence_id": 1, "name": "Item", "state": "s9", "labels": ["l1", "l2"], "priority": "urgent" })])))
        } else if u.contains("/projects/p1/states/") {
            // grupo desconhecido do nosso padrão: vira estado novo com o nome do Plane
            Some((200, page(vec![json!({ "id": "s9", "name": "Homologação", "group": "started", "color": "#123" }), json!({ "id": "s8", "name": "Em Andamento", "group": "started", "color": "#000" })])))
        } else if u.contains("/projects/p1/labels/") {
            Some((200, page(vec![json!({ "id": "l1", "name": "bug", "color": "#0f0" }), json!({ "id": "l2", "name": "novo", "color": "#00f" })])))
        } else if u.contains("/workspaces/ws/projects/") {
            Some((200, page(vec![json!({ "id": "p1", "name": "Outro nome", "identifier": "MEU", "description": "" })])))
        } else {
            None
        }
    });
    let sum = run(&db, &base).unwrap();
    assert_eq!((sum.projects, sum.issues), (1, 1), "{:?}", sum.warnings);
    // não duplicou o projeto nem a etiqueta "Bug" (nome sem diferenciar caixa); criou "novo"
    assert_eq!(db.list_projects(true).unwrap().iter().filter(|p| p.identifier == "MEU").count(), 1);
    let labels = db.list_labels(&mine.id).unwrap();
    assert_eq!(labels.len(), 2);
    assert!(labels.iter().any(|l| l.id == lb.id) && labels.iter().any(|l| l.name == "novo"));
    let it = &issues_of(&db, "MEU")[0];
    assert_eq!(it.state_name, "Em Andamento", "estado com o mesmo nome é reaproveitado");
    assert_eq!(it.priority, "urgent");
    assert_eq!(it.label_names.len(), 2);
}

#[test]
fn partial_failures_become_warnings_not_aborts() {
    let base = fake(|u| {
        if u.contains("/work-items/i1/comments/") {
            Some((500, json!({}))) // comentários falham
        } else if u.contains("/links/") || u.contains("/comments/") {
            Some((200, page(vec![])))
        } else if u.contains("/projects/p1/work-items/") {
            Some((200, page(vec![
                json!({ "id": "i1", "sequence_id": 1, "name": "Com comentário quebrado", "labels": [] }),
                json!({ "id": "i2", "sequence_id": 2, "name": "   ", "labels": [] }), // nome vazio: o banco recusa
                json!({ "id": "i3", "sequence_id": 3, "name": "Depois do erro", "labels": [], "parent": "i-sumido" }), // pai que não veio
            ])))
        } else if u.contains("/projects/p1/states/") || u.contains("/projects/p1/labels/") {
            Some((200, page(vec![])))
        } else if u.contains("/workspaces/ws/projects/") {
            Some((200, page(vec![
                json!({ "id": "p1", "name": "Parcial", "identifier": "PAR", "description": "" }),
                json!({ "id": "p2", "name": "Sem ident", "identifier": "", "description": "" }), // projeto inválido
            ])))
        } else {
            None
        }
    });
    let db = Db::open_in_memory().unwrap();
    let sum = run(&db, &base).unwrap();
    assert_eq!((sum.projects, sum.issues), (1, 2), "{:?}", sum.warnings);
    let w = sum.warnings.join(" | ");
    assert!(w.contains("comentários"), "{w}");
    assert!(w.contains("Sem ident"), "{w}");
    let names: Vec<String> = issues_of(&db, "PAR").into_iter().map(|i| i.name).collect();
    assert!(names.contains(&"Depois do erro".to_string()) && names.contains(&"Com comentário quebrado".to_string()));
    assert!(issues_of(&db, "PAR").iter().all(|i| i.parent.is_none()), "pai ausente não vira vínculo quebrado");
}

#[test]
fn follows_cursor_pagination_across_many_pages() {
    let base = fake(|u| {
        if u.contains("/comments/") || u.contains("/links/") {
            return Some((200, page(vec![])));
        }
        if u.contains("/projects/p1/work-items/") {
            // 3 páginas de 2 itens; o cursor vem codificado (%3A) como o cliente envia
            let n: usize = u.split("cursor=").nth(1).and_then(|c| c.split('&').next()).map(|c| c.split("%3A").nth(1).unwrap_or("0").parse().unwrap()).unwrap_or(0);
            let items: Vec<Value> = (0..2).map(|k| json!({ "id": format!("i{}", n * 2 + k), "sequence_id": n * 2 + k + 1, "name": format!("Item {}", n * 2 + k + 1), "labels": [] })).collect();
            let next = n + 1 < 3;
            return Some((200, json!({ "results": items, "next_page_results": next, "next_cursor": format!("100:{}:0", n + 1) })));
        }
        if u.contains("/projects/p1/states/") || u.contains("/projects/p1/labels/") {
            return Some((200, page(vec![])));
        }
        if u.contains("/workspaces/ws/projects/") {
            return Some((200, page(vec![json!({ "id": "p1", "name": "Pág", "identifier": "PAG", "description": "" })])));
        }
        None
    });
    let db = Db::open_in_memory().unwrap();
    let sum = run(&db, &base).unwrap();
    assert_eq!(sum.issues, 6, "{:?}", sum.warnings);
    let keys: Vec<String> = { let mut k: Vec<_> = issues_of(&db, "PAG").into_iter().map(|i| i.key).collect(); k.sort(); k };
    assert_eq!(keys, ["PAG-1", "PAG-2", "PAG-3", "PAG-4", "PAG-5", "PAG-6"]);
}
