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
