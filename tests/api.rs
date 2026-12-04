//! Integração: sobe o servidor HTTP de verdade (porta efêmera, banco temporário) e fala com ele via ureq.
use nexo::api::spawn_http_server;
use nexo::db::Db;
use serde_json::{json, Value};
use std::sync::Arc;

struct Srv { base: String, key: String }

fn start(tag: &str) -> Srv {
    let path = std::env::temp_dir().join(format!("nexo-test-{tag}-{}.db", std::process::id()));
    let _ = std::fs::remove_file(&path);
    let key = Db::open(&path).unwrap().get_settings().api_key;
    let port = spawn_http_server(path, 0, Arc::new(|| {})).unwrap();
    Srv { base: format!("http://127.0.0.1:{port}"), key }
}

impl Srv {
    fn call(&self, method: &str, path: &str, key: Option<&str>, body: Option<Value>) -> (u16, Value) {
        let mut r = ureq::request(method, &format!("{}{path}", self.base));
        if let Some(k) = key { r = r.set("X-API-Key", k); }
        let res = match body {
            Some(b) => r.send_string(&b.to_string()),
            None => r.call(),
        };
        let res = match res { Ok(r) => r, Err(ureq::Error::Status(_, r)) => r, Err(e) => panic!("{e}") };
        let s = res.status();
        (s, serde_json::from_str(&res.into_string().unwrap()).unwrap_or(Value::Null))
    }
    fn api(&self, method: &str, path: &str, body: Option<Value>) -> (u16, Value) {
        self.call(method, &format!("/api/v1/workspaces/local{path}"), Some(&self.key.clone()), body)
    }
}

#[test]
fn auth_health_and_bad_requests() {
    let s = start("auth");
    assert_eq!(s.call("GET", "/health", None, None).0, 200);
    assert_eq!(s.call("GET", "/api/v1/users/me/", Some("chave-errada"), None).0, 401);
    assert_eq!(s.call("GET", "/api/v1/users/me/", Some(&s.key), None).0, 200);
    assert_eq!(s.call("GET", "/api/v1/nada/", Some(&s.key), None).0, 404);
    assert_eq!(s.call("POST", "/api/v1/webhooks/", Some(&s.key), Some(json!({"url": "ftp://x"}))).0, 400);
}

#[test]
fn project_issue_lifecycle_and_pagination() {
    let s = start("issues");
    let (st, p) = s.api("POST", "/projects/", Some(json!({"name": "Teste", "identifier": "TST"})));
    assert_eq!(st, 201, "{p}");
    let pid = p["id"].as_str().unwrap().to_string();
    // identificador duplicado e nome vazio são rejeitados
    assert_eq!(s.api("POST", "/projects/", Some(json!({"name": "Outro", "identifier": "TST"}))).0, 400);
    assert_eq!(s.api("POST", "/projects/", Some(json!({"name": "", "identifier": "ZZZ"}))).0, 400);

    for i in 1..=3 {
        let (st, _) = s.api("POST", &format!("/projects/{pid}/work-items/"), Some(json!({"name": format!("Item {i}"), "priority": "high"})));
        assert_eq!(st, 201);
    }
    assert_eq!(s.api("POST", &format!("/projects/{pid}/work-items/"), Some(json!({"name": ""}))).0, 400);

    let (_, page) = s.api("GET", &format!("/projects/{pid}/work-items/?per_page=2"), None);
    assert_eq!(page["total_count"], 3);
    assert_eq!(page["count"], 2);
    assert_eq!(page["next_page_results"], true);
    let (_, page2) = s.api("GET", &format!("/projects/{pid}/work-items/?per_page=2&cursor=2:1:0"), None);
    assert_eq!(page2["count"], 1);
    assert_eq!(page2["next_page_results"], false);

    // chave legível + busca FTS + filtro de prioridade
    let (st, one) = s.api("GET", "/work-items/TST-2/", None);
    assert_eq!(st, 200);
    assert_eq!(one["name"], "Item 2");
    assert_eq!(s.api("GET", "/work-items/TST-99/", None).0, 404);
    let (_, found) = s.api("GET", &format!("/work-items/search/?search=Item&project_id={pid}"), None);
    assert_eq!(found["issues"].as_array().unwrap().len(), 3);
    let (_, none) = s.api("GET", &format!("/projects/{pid}/work-items/?priority=urgent"), None);
    assert_eq!(none["total_count"], 0);

    // projeto inexistente
    assert_eq!(s.api("GET", "/projects/nao-existe/", None).0, 404);
}

#[test]
fn csv_import_export_and_json_body_validation() {
    let s = start("csv");
    let (_, p) = s.api("POST", "/projects/", Some(json!({"name": "Csv", "identifier": "CSV"})));
    let pid = p["id"].as_str().unwrap();
    let (st, r) = s.call("POST", "/api/v1/import/", Some(&s.key), Some(json!({"project_id": pid, "csv": "nome;prioridade\nA;alta\nB;baixa\n"})));
    assert_eq!((st, r["imported"].clone()), (200, json!(2)));
    assert_eq!(s.call("POST", "/api/v1/import/", Some(&s.key), Some(json!({"csv": "x"}))).0, 400);
    let (st, ex) = s.call("GET", "/api/v1/export/", Some(&s.key), None);
    assert_eq!(st, 200);
    assert!(ex.is_object());
    // corpo não-JSON
    let res = ureq::post(&format!("{}/api/v1/import/", s.base)).send_string("{quebrado");
    assert!(matches!(res, Err(ureq::Error::Status(400, _))));
}

#[test]
fn webhooks_crud() {
    let s = start("hooks");
    let (st, h) = s.call("POST", "/api/v1/webhooks/", Some(&s.key), Some(json!({"url": "http://127.0.0.1:9/x"})));
    assert_eq!(st, 201);
    assert!(!h["secret"].as_str().unwrap().is_empty());
    let (_, list) = s.call("GET", "/api/v1/webhooks/", Some(&s.key), None);
    assert_eq!(list.as_array().unwrap().len(), 1);
    assert_eq!(s.call("DELETE", &format!("/api/v1/webhooks/{}/", h["id"].as_str().unwrap()), Some(&s.key), None).0, 204);
    let (_, list) = s.call("GET", "/api/v1/webhooks/", Some(&s.key), None);
    assert!(list.as_array().unwrap().is_empty());
}

#[test]
fn mcp_over_http() {
    let s = start("mcp");
    let rpc = |v: Value| s.call("POST", "/mcp", Some(&s.key), Some(v));
    let (st, init) = rpc(json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}));
    assert_eq!(st, 200);
    assert!(init["result"].is_object(), "{init}");
    let (_, tools) = rpc(json!({"jsonrpc":"2.0","id":2,"method":"tools/list"}));
    let names: Vec<&str> = tools["result"]["tools"].as_array().unwrap().iter().filter_map(|t| t["name"].as_str()).collect();
    for n in ["project", "workitem", "get_pql_reference"] { assert!(names.contains(&n), "falta {n}"); }
    // notificação não tem resposta
    assert_eq!(rpc(json!({"jsonrpc":"2.0","method":"notifications/initialized"})).0, 202);
    let (_, bad) = rpc(json!({"jsonrpc":"2.0","id":3,"method":"nao/existe"}));
    assert_eq!(bad["error"]["code"], -32601);
}

fn project(s: &Srv, ident: &str) -> String {
    let (st, p) = s.api("POST", "/projects/", Some(json!({"name": ident, "identifier": ident})));
    assert_eq!(st, 201, "{p}");
    p["id"].as_str().unwrap().into()
}

fn item(s: &Srv, pid: &str, name: &str) -> String {
    let (st, i) = s.api("POST", &format!("/projects/{pid}/work-items/"), Some(json!({"name": name})));
    assert_eq!(st, 201, "{i}");
    i["id"].as_str().unwrap().into()
}

#[test]
fn cycles_lifecycle_rules_and_transfer() {
    let s = start("cycles");
    let pid = project(&s, "CIC");
    let base = format!("/projects/{pid}/cycles/");
    let (a, b) = (item(&s, &pid, "A"), item(&s, &pid, "B"));

    let (st, past) = s.api("POST", &base, Some(json!({"name": "S1", "start_date": "2020-01-01", "end_date": "2020-01-14"})));
    assert_eq!((st, past["status"].clone()), (201, json!("completed")));
    let (_, next) = s.api("POST", &base, Some(json!({"name": "S2", "start_date": "2999-01-01", "end_date": "2999-01-14"})));
    assert_eq!(next["status"], "upcoming");
    let (past_id, next_id) = (past["id"].as_str().unwrap(), next["id"].as_str().unwrap());

    // validações: nome vazio, sobreposição, data inicial sem final
    assert_eq!(s.api("POST", &base, Some(json!({"name": ""}))).0, 400);
    assert_eq!(s.api("POST", &base, Some(json!({"name": "X", "start_date": "2020-01-10", "end_date": "2020-01-20"}))).0, 400);
    assert_eq!(s.api("POST", &base, Some(json!({"name": "X", "start_date": "2020-02-10"}))).0, 400);

    // listagem com filtro por visão
    assert_eq!(s.api("GET", &base, None).1["total_count"], 2);
    assert_eq!(s.api("GET", &format!("{base}?cycle_view=upcoming"), None).1["total_count"], 1);

    // ciclo encerrado não recebe itens; o futuro recebe e o item só fica em um ciclo
    assert_eq!(s.api("POST", &format!("{base}{past_id}/cycle-issues/"), Some(json!({"issues": [a]}))).0, 400);
    assert_eq!(s.api("POST", &format!("{base}{next_id}/cycle-issues/"), Some(json!({"issues": [a, b]}))).0, 201);
    let (_, ci) = s.api("GET", &format!("{base}{next_id}/cycle-issues/"), None);
    assert_eq!(ci["total_count"], 2);
    assert_eq!(s.api("GET", &format!("{base}{next_id}/"), None).1["total_issues"], 2);

    // remover item do ciclo
    assert_eq!(s.api("DELETE", &format!("{base}{next_id}/cycle-issues/{b}/"), None).0, 204);
    assert_eq!(s.api("GET", &format!("{base}{next_id}/cycle-issues/"), None).1["total_count"], 1);

    // transferir: destino igual, origem ainda aberta e destino encerrado são recusados
    let tr = |from: &str, to: &str| s.api("POST", &format!("{base}{from}/transfer-issues/"), Some(json!({"new_cycle_id": to})));
    assert_eq!(tr(past_id, past_id).0, 400);
    assert_eq!(tr(next_id, past_id).0, 400);
    assert_eq!(tr(past_id, "nao-existe").0, 400);

    // burndown de ciclo encerrado: um ponto por dia
    let (st, bd) = s.api("GET", &format!("{base}{past_id}/progress/"), None);
    assert_eq!((st, bd.as_array().map(Vec::len)), (200, Some(14)));

    // editar, arquivar, desarquivar e apagar
    let (st, up) = s.api("PATCH", &format!("{base}{next_id}/"), Some(json!({"name": "S2 renomeado"})));
    assert_eq!((st, up["name"].clone()), (200, json!("S2 renomeado")));
    // só ciclo encerrado arquiva
    assert_eq!(s.api("POST", &format!("{base}{next_id}/archive/"), None).0, 400);
    assert_eq!(s.api("POST", &format!("{base}{past_id}/archive/"), None).0, 200);
    assert_eq!(s.api("GET", &base, None).1["total_count"], 1, "arquivado some da lista");
    assert_eq!(s.api("DELETE", &format!("{base}{past_id}/archive/"), None).0, 204);
    assert_eq!(s.api("GET", &base, None).1["total_count"], 2);
    // sem pendências, a transferência move 0 itens
    let (st, r) = tr(past_id, next_id);
    assert_eq!((st, r["transferred"].clone()), (200, json!(0)));
    assert_eq!(s.api("DELETE", &format!("{base}{next_id}/"), None).0, 204);
    assert_eq!(s.api("GET", &format!("{base}{next_id}/"), None).0, 404);
    // o item sobrevive ao ciclo apagado
    assert_eq!(s.api("GET", "/work-items/CIC-1/", None).0, 200);
}

#[test]
fn modules_lifecycle_and_membership() {
    let s = start("modules");
    let pid = project(&s, "MOD");
    let base = format!("/projects/{pid}/modules/");
    let (a, b) = (item(&s, &pid, "A"), item(&s, &pid, "B"));

    let (st, m1) = s.api("POST", &base, Some(json!({"name": "Login"})));
    assert_eq!(st, 201, "{m1}");
    let (_, m2) = s.api("POST", &base, Some(json!({"name": "Busca", "status": "in-progress"})));
    let (m1_id, m2_id) = (m1["id"].as_str().unwrap(), m2["id"].as_str().unwrap());
    assert_eq!(m2["status"], "in-progress");
    // nome vazio e status inválido
    assert_eq!(s.api("POST", &base, Some(json!({"name": ""}))).0, 400);
    assert_eq!(s.api("POST", &base, Some(json!({"name": "X", "status": "feito"}))).0, 400);

    // N:N: o mesmo item entra em dois módulos; adicionar de novo não duplica
    assert_eq!(s.api("POST", &format!("{base}{m1_id}/module-issues/"), Some(json!({"issues": [a, b]}))).0, 201);
    assert_eq!(s.api("POST", &format!("{base}{m2_id}/module-issues/"), Some(json!({"issues": [a]}))).0, 201);
    assert_eq!(s.api("POST", &format!("{base}{m1_id}/module-issues/"), Some(json!({"issues": [a]}))).0, 201);
    assert_eq!(s.api("GET", &format!("{base}{m1_id}/module-issues/"), None).1["total_count"], 2);
    assert_eq!(s.api("GET", &format!("{base}{m1_id}/"), None).1["total_issues"], 2);
    let (_, issue) = s.api("GET", "/work-items/MOD-1/", None);
    assert_eq!(issue["module_ids"].as_array().unwrap().len(), 2);

    // remover do módulo não apaga o item
    assert_eq!(s.api("DELETE", &format!("{base}{m1_id}/module-issues/{a}/"), None).0, 204);
    assert_eq!(s.api("GET", &format!("{base}{m1_id}/module-issues/"), None).1["total_count"], 1);
    assert_eq!(s.api("GET", "/work-items/MOD-1/", None).0, 200);

    // editar (status válido e inválido), arquivar e apagar
    let (st, up) = s.api("PATCH", &format!("{base}{m1_id}/"), Some(json!({"status": "completed"})));
    assert_eq!((st, up["status"].clone()), (200, json!("completed")));
    assert_eq!(s.api("PATCH", &format!("{base}{m1_id}/"), Some(json!({"status": "xyz"}))).0, 400);
    assert_eq!(s.api("POST", &format!("{base}{m1_id}/archive/"), None).0, 200);
    assert_eq!(s.api("GET", &base, None).1["total_count"], 1);
    assert_eq!(s.api("DELETE", &format!("{base}{m1_id}/archive/"), None).0, 204);
    assert_eq!(s.api("DELETE", &format!("{base}{m1_id}/"), None).0, 204);
    assert_eq!(s.api("GET", &format!("{base}{m1_id}/"), None).0, 404);
    assert_eq!(s.api("GET", "/work-items/MOD-2/", None).0, 200, "apagar módulo não apaga itens");
    // item inexistente
    assert_eq!(s.api("POST", &format!("{base}{m2_id}/module-issues/"), Some(json!({"issues": ["nao-existe"]}))).0, 400);
}

fn id(v: &Value) -> String { v["id"].as_str().unwrap_or_else(|| panic!("sem id em {v}")).into() }

#[test]
fn pages_workspace_and_project_scope() {
    let s = start("pages");
    let pid = project(&s, "PGS");
    let (st, w) = s.api("POST", "/pages/", Some(json!({"name": "Wiki geral", "description_html": "<p>oi</p>"})));
    assert_eq!(st, 201, "{w}");
    let (st, pp) = s.api("POST", &format!("/projects/{pid}/pages/"), Some(json!({"name": "Do projeto"})));
    assert_eq!(st, 201);
    // sem nome usa o título padrão
    let (_, sem) = s.api("POST", "/pages/", Some(json!({})));
    assert_eq!(sem["name"], "Página sem título");

    // a lista do projeto só tem as dele; a do workspace traz todas
    let names = |v: Value| -> Vec<String> { v["results"].as_array().unwrap().iter().map(|p| p["name"].as_str().unwrap().into()).collect() };
    let proj = names(s.api("GET", &format!("/projects/{pid}/pages/"), None).1);
    assert_eq!(proj, ["Do projeto"]);
    let ws = names(s.api("GET", "/pages/", None).1);
    assert!(ws.contains(&"Wiki geral".to_string()) && ws.contains(&"Do projeto".to_string()), "{ws:?}");

    // sub-página
    let (st, filha) = s.api("POST", "/pages/", Some(json!({"name": "Filha", "parent_id": id(&w)})));
    assert_eq!(st, 201);
    assert_eq!(filha["parent_id"], json!(id(&w)));

    // editar e ler
    let (st, up) = s.api("PATCH", &format!("/pages/{}/", id(&w)), Some(json!({"name": "Wiki v2", "description_html": "<p>novo</p>"})));
    assert_eq!((st, up["name"].clone()), (200, json!("Wiki v2")));
    assert_eq!(s.api("GET", &format!("/pages/{}/", id(&w)), None).1["description_html"], "<p>novo</p>");

    // apagar; depois 404
    assert_eq!(s.api("DELETE", &format!("/pages/{}/", id(&pp)), None).0, 204);
    assert_eq!(s.api("GET", &format!("/pages/{}/", id(&pp)), None).0, 404);
    assert_eq!(s.api("PATCH", "/pages/nao-existe/", Some(json!({"name": "x"}))).0, 400);
}

#[test]
fn states_and_labels_crud() {
    let s = start("statelabel");
    let pid = project(&s, "STL");
    let sb = format!("/projects/{pid}/states/");
    let (_, list) = s.api("GET", &sb, None);
    assert_eq!(list["total_count"], 5, "5 estados padrão");

    let (st, rev) = s.api("POST", &sb, Some(json!({"name": "Em revisão", "group": "started", "color": "#123456"})));
    assert_eq!(st, 201, "{rev}");
    assert_eq!(s.api("POST", &sb, Some(json!({"name": ""}))).0, 400);
    let (st, up) = s.api("PATCH", &format!("{sb}{}/", id(&rev)), Some(json!({"name": "Revisão"})));
    assert_eq!((st, up["name"].clone()), (200, json!("Revisão")));
    assert_eq!(s.api("GET", &format!("{sb}{}/", id(&rev)), None).0, 200);
    assert_eq!(s.api("GET", &format!("{sb}nao-existe/"), None).0, 404);

    // estado em uso não pode ser apagado; livre pode
    let (_, i) = s.api("POST", &format!("/projects/{pid}/work-items/"), Some(json!({"name": "X", "state": id(&rev)})));
    assert_eq!(s.api("DELETE", &format!("{sb}{}/", id(&rev)), None).0, 400);
    s.api("DELETE", &format!("/projects/{pid}/work-items/{}/", id(&i)), None);
    assert_eq!(s.api("DELETE", &format!("{sb}{}/", id(&rev)), None).0, 204);

    // etiquetas, com pai
    let lb = format!("/projects/{pid}/labels/");
    let (st, bug) = s.api("POST", &lb, Some(json!({"name": "bug", "color": "#ff0000"})));
    assert_eq!(st, 201, "{bug}");
    let (st, sub) = s.api("POST", &lb, Some(json!({"name": "crítico", "parent": id(&bug)})));
    assert_eq!(st, 201, "{sub}");
    assert_eq!(s.api("POST", &lb, Some(json!({"name": ""}))).0, 400);
    assert_eq!(s.api("POST", &lb, Some(json!({"name": "bug"}))).0, 400, "nome repetido");
    assert_eq!(s.api("POST", &lb, Some(json!({"name": "BUG"}))).0, 400, "sem diferenciar maiúsculas");
    assert_eq!(s.api("PATCH", &format!("{lb}{}/", id(&sub)), Some(json!({"name": "bug"}))).0, 400, "renomear para nome existente");
    assert_eq!(s.api("PATCH", &format!("{lb}{}/", id(&bug)), Some(json!({"name": "Bug"}))).0, 200, "mudar só a caixa do próprio nome");
    let (st, up) = s.api("PATCH", &format!("{lb}{}/", id(&bug)), Some(json!({"color": "#00ff00"})));
    assert_eq!((st, up["color"].clone()), (200, json!("#00ff00")));
    assert_eq!(s.api("GET", &lb, None).1["total_count"], 2);
    assert_eq!(s.api("DELETE", &format!("{lb}{}/", id(&sub)), None).0, 204);
    assert_eq!(s.api("GET", &lb, None).1["total_count"], 1);
}

#[test]
fn issue_update_comments_links_activities() {
    let s = start("issuesub");
    let pid = project(&s, "ISS");
    let ib = format!("/projects/{pid}/work-items/");
    let (_, states) = s.api("GET", &format!("/projects/{pid}/states/"), None);
    let done = states["results"].as_array().unwrap().iter().find(|x| x["group"] == "completed").unwrap()["id"].as_str().unwrap().to_string();
    let (_, it) = s.api("POST", &ib, Some(json!({"name": "Tarefa", "start_date": "2030-01-01", "target_date": "2030-02-01"})));
    let iid = id(&it);

    // PATCH: ausente mantém, null limpa; estado concluído preenche completed_at
    let (st, up) = s.api("PATCH", &format!("{ib}{iid}/"), Some(json!({"target_date": null, "priority": "urgent", "state": done})));
    assert_eq!(st, 200, "{up}");
    assert_eq!(up["target_date"], Value::Null);
    assert_eq!(up["start_date"], "2030-01-01");
    assert_eq!(up["priority"], "urgent");
    assert!(!up["completed_at"].is_null());
    assert_eq!(s.api("PATCH", &format!("{ib}nao-existe/"), Some(json!({"name": "x"}))).0, 400);

    // comentários
    let cb = format!("{ib}{iid}/comments/");
    let (st, c) = s.api("POST", &cb, Some(json!({"comment_html": "<p>primeiro</p>"})));
    assert_eq!(st, 201, "{c}");
    assert_eq!(s.api("POST", &cb, Some(json!({"comment_html": ""}))).0, 400);
    let (st, c2) = s.api("PATCH", &format!("{cb}{}/", id(&c)), Some(json!({"comment_html": "<p>editado</p>"})));
    assert_eq!((st, c2["comment_html"].clone()), (200, json!("<p>editado</p>")));
    assert_eq!(s.api("GET", &cb, None).1["total_count"], 1);
    assert_eq!(s.api("DELETE", &format!("{cb}{}/", id(&c)), None).0, 204);
    assert_eq!(s.api("GET", &cb, None).1["total_count"], 0);

    // links
    let lb = format!("{ib}{iid}/links/");
    let (st, l) = s.api("POST", &lb, Some(json!({"title": "Doc", "url": "https://exemplo.com"})));
    assert_eq!(st, 201, "{l}");
    assert_eq!(s.api("POST", &lb, Some(json!({"title": "Ruim", "url": ""}))).0, 400);
    assert_eq!(s.api("GET", &lb, None).1["total_count"], 1);
    assert_eq!(s.api("DELETE", &format!("{lb}{}/", id(&l)), None).0, 204);
    assert_eq!(s.api("GET", &lb, None).1["total_count"], 0);

    // atividades registram as mudanças
    let (st, acts) = s.api("GET", &format!("{ib}{iid}/activities/"), None);
    assert_eq!(st, 200);
    assert!(acts["total_count"].as_u64().unwrap() >= 2, "{acts}");

    // sub-recurso desconhecido e método errado
    assert_eq!(s.api("GET", &format!("{ib}{iid}/foo/"), None).0, 404);
    assert_eq!(s.api("PUT", &cb, Some(json!({}))).0, 405);

    // apagar o item some em todos os caminhos
    assert_eq!(s.api("DELETE", &format!("{ib}{iid}/"), None).0, 204);
    assert_eq!(s.api("GET", &format!("{ib}{iid}/"), None).0, 404);
    assert_eq!(s.api("GET", "/work-items/ISS-1/", None).0, 404);
}

#[test]
fn relations_parent_and_estimates() {
    let s = start("rel");
    let pid = project(&s, "REL");
    let ib = format!("/projects/{pid}/work-items/");
    let (a, b, c) = (item(&s, &pid, "A"), item(&s, &pid, "B"), item(&s, &pid, "C"));

    // relação aparece nos dois lados com o tipo inverso e marca bloqueio
    let rb = |x: &str| format!("{ib}{x}/relations/");
    let (st, r) = s.api("POST", &rb(&a), Some(json!({"relation_type": "blocking", "related_issue": b})));
    assert_eq!(st, 201, "{r}");
    assert_eq!(s.api("GET", &rb(&a), None).1[0]["relation_type"], "blocking");
    assert_eq!(s.api("GET", &rb(&b), None).1[0]["relation_type"], "blocked_by");
    assert_eq!(s.api("GET", &format!("{ib}{b}/"), None).1["is_blocked"], true);
    // inválidas: sem alvo, tipo inexistente, auto-relação, duplicada
    assert_eq!(s.api("POST", &rb(&a), Some(json!({"relation_type": "blocking"}))).0, 400);
    assert_eq!(s.api("POST", &rb(&a), Some(json!({"relation_type": "amigo", "related_issue": c}))).0, 400);
    assert_eq!(s.api("POST", &rb(&a), Some(json!({"relation_type": "relates_to", "related_issue": a}))).0, 400);
    assert_eq!(s.api("POST", &rb(&b), Some(json!({"relation_type": "relates_to", "related_issue": a}))).0, 400);
    assert_eq!(s.api("DELETE", &format!("{}{b}/", rb(&a)), None).0, 204);
    assert_eq!(s.api("GET", &format!("{ib}{b}/"), None).1["is_blocked"], false);
    assert_eq!(s.api("DELETE", &format!("{}{b}/", rb(&a)), None).0, 404);

    // sub-item: pai por PATCH; ciclo de pais é recusado
    let (st, _) = s.api("PATCH", &format!("{ib}{b}/"), Some(json!({"parent": a})));
    assert_eq!(st, 200);
    assert_eq!(s.api("PATCH", &format!("{ib}{a}/"), Some(json!({"parent": b}))).0, 400, "A pai de B e B pai de A");
    let (_, top) = s.api("GET", &format!("{ib}?pql=isSubWorkItem()"), None);
    assert_eq!(top["total_count"], 1);

    // estimativas
    let eb = format!("/projects/{pid}/estimates/");
    assert_eq!(s.api("GET", &eb, None).1["type"], "none");
    let (st, e) = s.api("POST", &eb, Some(json!({"type": "fibonacci"})));
    assert_eq!(st, 200, "{e}");
    assert!(e["points"].as_array().unwrap().contains(&json!("8")));
    assert_eq!(s.api("POST", &eb, Some(json!({"type": "xpto"}))).0, 400);
    assert_eq!(s.api("PATCH", &format!("{ib}{a}/"), Some(json!({"estimate_point": "8"}))).0, 200);
    assert_eq!(s.api("PATCH", &format!("{ib}{a}/"), Some(json!({"estimate_point": "4"}))).0, 400);
    assert_eq!(s.api("DELETE", &eb, None).0, 204);
    assert_eq!(s.api("GET", &format!("{ib}{a}/"), None).1["estimate_point"], Value::Null, "trocar o sistema limpa valores");
}

#[test]
fn project_update_archive_delete_and_workspace_endpoints() {
    let s = start("proj");
    let pid = project(&s, "PRJ");
    let pb = format!("/projects/{pid}/");
    let (st, up) = s.api("PATCH", &pb, Some(json!({"name": "Novo nome", "description": "d"})));
    assert_eq!((st, up["name"].clone()), (200, json!("Novo nome")));
    assert_eq!(up["identifier"], "PRJ", "identificador é imutável");

    // arquivar tira da lista padrão; desarquivar volta
    let total = || s.api("GET", "/projects/", None).1["total_count"].as_u64().unwrap();
    let antes = total();
    assert_eq!(s.api("POST", &format!("{pb}archive/"), None).0, 200);
    assert_eq!(total(), antes - 1);
    assert_eq!(s.api("DELETE", &format!("{pb}archive/"), None).0, 204);
    assert_eq!(total(), antes);

    // apagar o projeto leva os itens junto
    item(&s, &pid, "Some");
    assert_eq!(s.api("DELETE", &pb, None).0, 204);
    assert_eq!(s.api("GET", &pb, None).0, 404);
    assert_eq!(s.api("GET", "/work-items/PRJ-1/", None).0, 404);

    // workspace, membros, usuário atual, projects-lite
    let (st, w) = s.api("GET", "/", None);
    assert_eq!(st, 200);
    assert!(w["slug"].is_string());
    assert_eq!(s.api("GET", "/members/", None).1["total_count"], 1);
    assert_eq!(s.api("GET", "/members-lite/", None).0, 200);
    assert_eq!(s.api("GET", "/projects-lite/", None).0, 200);
    let (_, me) = s.call("GET", "/api/v1/users/me/", Some(&s.key), None);
    assert!(me["email"].is_string());
    // slug qualquer é aceito; /api/ sem v1 também
    assert_eq!(s.call("GET", "/api/v1/workspaces/qualquer/projects/", Some(&s.key), None).0, 200);
    assert_eq!(s.call("GET", "/api/workspaces/local/projects/", Some(&s.key), None).0, 200);
    // método não permitido
    assert_eq!(s.api("DELETE", "/projects/", None).0, 405);
}

#[test]
fn cors_preflight_and_csv_export() {
    let s = start("cors");
    let res = ureq::request("OPTIONS", &format!("{}/api/v1/projects/", s.base)).call().unwrap();
    assert_eq!(res.status(), 204);
    assert_eq!(res.header("Access-Control-Allow-Origin"), Some("*"));
    assert!(res.header("Access-Control-Allow-Headers").unwrap().contains("X-API-Key"));

    let pid = project(&s, "EXP");
    s.api("POST", &format!("/projects/{pid}/work-items/"), Some(json!({"name": "Linha, com \"aspas\""})));
    let res = ureq::get(&format!("{}/api/v1/workspaces/local/export/?format=csv", s.base)).call().unwrap();
    assert!(res.header("Content-Type").unwrap().starts_with("text/csv"));
    let csv = res.into_string().unwrap();
    assert!(csv.contains("\"Linha, com \"\"aspas\"\"\""), "{csv}");
}
