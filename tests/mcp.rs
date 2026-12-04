//! Ferramentas MCP em profundidade, sem rede: JSON-RPC direto no `handle_mcp_raw` com banco em memória.
use nexo::db::Db;
use nexo::mcp::handle_mcp_raw;
use serde_json::{json, Value};

struct Out { err: bool, text: String, mutated: bool }
impl Out {
    fn json(&self) -> Value { serde_json::from_str(&self.text).unwrap_or_else(|_| panic!("não é JSON: {}", self.text)) }
}

fn call(db: &Db, tool: &str, args: Value) -> Out {
    let req = json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":tool,"arguments":args}});
    let o = handle_mcp_raw(db, &req.to_string());
    let r = o.response.expect("tools/call sempre responde")["result"].clone();
    Out { err: r["isError"] == true, text: r["content"][0]["text"].as_str().unwrap_or_default().into(), mutated: o.mutated }
}

fn ok(db: &Db, tool: &str, args: Value) -> Value {
    let o = call(db, tool, args.clone());
    assert!(!o.err, "{tool} {args} falhou: {}", o.text);
    o.json()
}

fn setup() -> (Db, String) {
    let db = Db::open_in_memory().unwrap();
    let p = ok(&db, "project", json!({"action":"create","name":"MCP","identifier":"MCP"}));
    (db, p["id"].as_str().unwrap().into())
}

fn item(db: &Db, pid: &str, name: &str, extra: Value) -> Value {
    let mut a = json!({"action":"create","project_id":pid,"name":name});
    for (k, v) in extra.as_object().cloned().unwrap_or_default() { a[k] = v; }
    ok(db, "workitem", a)
}

#[test]
fn project_state_label_crud_and_mutation_flags() {
    let (db, pid) = setup();
    // criar muda dados; listar não
    assert!(call(&db, "project", json!({"action":"create","name":"B","identifier":"BBB"})).mutated);
    let l = call(&db, "project", json!({"action":"list"}));
    assert!(!l.mutated && l.json()["count"].as_u64().unwrap() >= 2);
    // criar com erro não marca mutação
    assert!(!call(&db, "project", json!({"action":"create","name":"B2","identifier":"BBB"})).mutated);

    let up = ok(&db, "project", json!({"action":"update","project_id":pid,"name":"Renomeado","description":"d"}));
    assert_eq!(up["name"], "Renomeado");
    ok(&db, "project", json!({"action":"archive","project_id":pid}));
    assert!(ok(&db, "project", json!({"action":"list"}))["results"].as_array().unwrap().iter().all(|p| p["id"] != pid.as_str()));
    ok(&db, "project", json!({"action":"unarchive","project_id":pid}));
    assert_eq!(ok(&db, "project", json!({"action":"retrieve","id":pid}))["identifier"], "MCP");

    let st = ok(&db, "state", json!({"action":"create","project_id":pid,"name":"Revisão","group":"started","color":"#123456"}));
    assert_eq!(ok(&db, "state", json!({"action":"retrieve","state_id":st["id"],"project_id":pid}))["name"], "Revisão");
    ok(&db, "state", json!({"action":"update","state_id":st["id"],"name":"Review"}));
    assert!(ok(&db, "state", json!({"action":"list","project_id":pid}))["results"].to_string().contains("Review"));
    ok(&db, "state", json!({"action":"delete","state_id":st["id"]}));

    let lb = ok(&db, "label", json!({"action":"create","project_id":pid,"name":"bug","color":"#ff0000"}));
    assert!(call(&db, "label", json!({"action":"create","project_id":pid,"name":"BUG"})).err, "etiqueta repetida");
    ok(&db, "label", json!({"action":"update","label_id":lb["id"],"color":"#00ff00"}));
    assert!(ok(&db, "label", json!({"action":"list","project_id":pid}))["results"].to_string().contains("#00ff00"));
    ok(&db, "label", json!({"action":"delete","id":lb["id"]}));

    ok(&db, "project", json!({"action":"delete","project_id":pid}));
    assert!(call(&db, "project", json!({"action":"retrieve","project_id":pid})).err || ok(&db, "project", json!({"action":"list"}))["results"].to_string().find(&pid).is_none());
}

#[test]
fn workitem_lifecycle_filters_pql_and_args_formats() {
    let (db, pid) = setup();
    let lb = ok(&db, "label", json!({"action":"create","project_id":pid,"name":"bug"}))["id"].as_str().unwrap().to_string();
    let lb2 = ok(&db, "label", json!({"action":"create","project_id":pid,"name":"ux"}))["id"].as_str().unwrap().to_string();

    // labels como lista, como "a,b" e como string JSON: as três formas valem
    let a = item(&db, &pid, "Corrigir login", json!({"priority":"urgent","target_date":"2000-01-01","labels":[lb]}));
    let b = item(&db, &pid, "Escrever docs", json!({"priority":"low","labels":format!("{lb},{lb2}")}));
    let c = item(&db, &pid, "Deploy", json!({"priority":"high","labels":format!("[\"{lb2}\"]"), "description":"<p>notas do deploy</p>"}));
    assert_eq!(a["key"], "MCP-1");
    let labels_of = |v: &Value| ok(&db, "workitem", json!({"action":"retrieve","workitem_id":v["id"]}))["label_names"].as_array().unwrap().len();
    assert_eq!((labels_of(&a), labels_of(&b), labels_of(&c)), (1, 2, 1));

    // retrieve por id (todos os apelidos) e por identificador
    for key in ["workitem_id", "work_item_id", "issue_id", "id"] {
        assert_eq!(ok(&db, "workitem", json!({"action":"retrieve", key: a["id"]}))["name"], "Corrigir login", "{key}");
    }
    assert_eq!(ok(&db, "workitem", json!({"action":"retrieve_by_identifier","workitem_identifier":"MCP-2"}))["name"], "Escrever docs");
    assert_eq!(ok(&db, "workitem", json!({"action":"retrieve_by_identifier","identifier":"MCP-3"}))["name"], "Deploy");
    assert!(call(&db, "workitem", json!({"action":"retrieve_by_identifier","identifier":"MCP-99"})).err);

    let count = |args: Value| { let mut a = json!({"action":"count","project_id":pid}); for (k, v) in args.as_object().unwrap() { a[k] = v.clone(); } ok(&db, "workitem", a) };
    let n = |v: Value| v["count"].as_u64().or(v.as_u64()).unwrap_or_else(|| panic!("{v}"));
    assert_eq!(n(count(json!({}))), 3);
    assert_eq!(n(count(json!({"pql":"priority = urgent OR priority = low"}))), 2);
    assert_eq!(n(count(json!({"pql":"isOverdue()"}))), 1);
    let listed = ok(&db, "workitem", json!({"action":"list","project_id":pid,"priority":"high"}));
    assert_eq!(listed["count"], 1);
    assert_eq!(ok(&db, "workitem", json!({"action":"list","project_id":pid,"pql":"hasNoLabel()"}))["count"], 0);
    assert!(call(&db, "workitem", json!({"action":"list","project_id":pid,"pql":"campo_falso = 1"})).err);
    // busca: por texto da descrição também
    assert_eq!(ok(&db, "workitem", json!({"action":"search","query":"login"}))["count"], 1);
    assert!(call(&db, "workitem", json!({"action":"search"})).err, "query é obrigatória");

    // atualizar (nome, prioridade, null limpa data), etiquetas incrementais, arquivar
    let up = ok(&db, "workitem", json!({"action":"update","workitem_id":a["id"],"name":"Login corrigido","priority":"medium","target_date":null}));
    assert_eq!((up["name"].clone(), up["priority"].clone(), up["target_date"].clone()), (json!("Login corrigido"), json!("medium"), Value::Null));
    ok(&db, "workitem", json!({"action":"manage_label","workitem_id":a["id"],"add_label_id":[lb2],"remove_label_id":[lb]}));
    assert_eq!(ok(&db, "workitem", json!({"action":"retrieve","id":a["id"]}))["label_names"], json!(["ux"]));

    let states = ok(&db, "state", json!({"action":"list","project_id":pid}));
    let done = states["results"].as_array().unwrap().iter().find(|s| s["group"] == "completed").unwrap()["id"].clone();
    assert!(call(&db, "workitem", json!({"action":"archive","workitem_id":a["id"]})).err, "só concluído/cancelado arquiva");
    ok(&db, "workitem", json!({"action":"update","workitem_id":a["id"],"state":done}));
    ok(&db, "workitem", json!({"action":"archive","workitem_id":a["id"]}));
    assert_eq!(ok(&db, "workitem", json!({"action":"list","project_id":pid}))["count"], 2);
    assert_eq!(ok(&db, "workitem", json!({"action":"list_archived","project_id":pid}))["count"], 1);
    ok(&db, "workitem", json!({"action":"archive","workitem_id":a["id"],"archive":false}));
    assert_eq!(ok(&db, "workitem", json!({"action":"list","project_id":pid}))["count"], 3);

    ok(&db, "workitem", json!({"action":"delete","workitem_id":b["id"]}));
    assert_eq!(ok(&db, "workitem", json!({"action":"list","project_id":pid}))["count"], 2);
}

#[test]
fn comments_activities_links_relations_and_estimates() {
    let (db, pid) = setup();
    let a = item(&db, &pid, "A", json!({}));
    let b = item(&db, &pid, "B", json!({}));
    let (aid, bid) = (a["id"].clone(), b["id"].clone());

    let c = ok(&db, "workitem_comment", json!({"action":"create","workitem_id":aid,"comment_html":"<p>oi</p>"}));
    ok(&db, "workitem_comment", json!({"action":"update","comment_id":c["id"],"comment":"<p>editado</p>"}));
    assert!(ok(&db, "workitem_comment", json!({"action":"list","issue_id":aid})).to_string().contains("editado"));
    ok(&db, "workitem_comment", json!({"action":"delete","id":c["id"]}));
    // comentários e links voltam como array puro (as demais listas vêm como {count, results})
    assert!(ok(&db, "workitem_comment", json!({"action":"list","workitem_id":aid})).as_array().unwrap().is_empty());

    let l = ok(&db, "workitem_link", json!({"action":"create","workitem_id":aid,"url":"https://exemplo.com","title":"Doc"}));
    assert_eq!(ok(&db, "workitem_link", json!({"action":"list","workitem_id":aid})).as_array().unwrap().len(), 1);
    ok(&db, "workitem_link", json!({"action":"delete","link_id":l["id"]}));
    assert!(ok(&db, "workitem_activity", json!({"action":"list","workitem_id":aid}))["count"].as_u64().unwrap() >= 1);

    // relações: tipo inverso do outro lado; remover; duplicada e inválida
    ok(&db, "workitem_relation", json!({"action":"create","workitem_id":aid,"relation_type":"blocking","related_workitem_id":bid}));
    assert_eq!(ok(&db, "workitem_relation", json!({"action":"list","workitem_id":bid}))[0]["relation_type"], "blocked_by");
    assert!(call(&db, "workitem_relation", json!({"action":"create","workitem_id":aid,"relation_type":"blocking","workitem_ids":[bid]})).err);
    assert!(call(&db, "workitem_relation", json!({"action":"create","workitem_id":aid,"relation_type":"amigo","workitem_ids":[bid]})).err);
    assert!(call(&db, "workitem_relation", json!({"action":"create","workitem_id":aid,"relation_type":"relates_to"})).err, "sem alvo");
    ok(&db, "workitem_relation", json!({"action":"delete","workitem_id":aid,"related_workitem_id":bid}));
    assert!(ok(&db, "workitem_relation", json!({"action":"list","workitem_id":aid})).as_array().unwrap().is_empty());

    // estimativas
    assert_eq!(ok(&db, "project_estimate", json!({"action":"retrieve","project_id":pid}))["type"], "none");
    let e = ok(&db, "project_estimate", json!({"action":"create","project_id":pid,"type":"fibonacci"}));
    assert!(e["points"].as_array().unwrap().contains(&json!("13")));
    assert_eq!(ok(&db, "project_estimate", json!({"action":"list_points","project_id":pid}))["type"], "fibonacci");
    ok(&db, "workitem", json!({"action":"update","workitem_id":aid,"estimate_point":"13"}));
    let bad = call(&db, "project_estimate", json!({"action":"create","project_id":pid,"type":"xpto"}));
    assert!(bad.err);
    ok(&db, "project_estimate", json!({"action":"delete","project_id":pid}));
    assert_eq!(ok(&db, "project_estimate", json!({"action":"retrieve","project_id":pid}))["type"], "none");
}

#[test]
fn cycles_modules_and_pages_via_mcp() {
    let (db, pid) = setup();
    let a = item(&db, &pid, "A", json!({}));
    let aid = a["id"].clone();

    let cy = ok(&db, "cycle", json!({"action":"create","project_id":pid,"name":"S1","start_date":"2999-01-01","end_date":"2999-01-14"}));
    let past = ok(&db, "cycle", json!({"action":"create","project_id":pid,"name":"Velho","start_date":"2020-01-01","end_date":"2020-01-14"}));
    assert_eq!(cy["status"], "upcoming");
    assert!(call(&db, "cycle", json!({"action":"create","project_id":pid,"name":"Sobreposto","start_date":"2999-01-05","end_date":"2999-01-20"})).err);
    assert_eq!(ok(&db, "cycle", json!({"action":"list","project_id":pid,"status":"upcoming"}))["count"], 1);
    let m = ok(&db, "cycle", json!({"action":"manage_workitems","cycle_id":cy["id"],"add_ids":[aid]}));
    assert_eq!(m, json!({"added":1,"removed":0}));
    assert_eq!(ok(&db, "cycle", json!({"action":"list_workitems","cycle_id":cy["id"]}))["count"], 1);
    assert!(call(&db, "cycle", json!({"action":"manage_workitems","cycle_id":past["id"],"add_ids":[aid]})).err, "ciclo encerrado");
    assert_eq!(ok(&db, "cycle", json!({"action":"progress","cycle_id":past["id"]})).as_array().unwrap().len(), 14);
    assert_eq!(ok(&db, "cycle", json!({"action":"transfer_workitems","cycle_id":past["id"],"new_cycle_id":cy["id"]}))["transferred"], 0);
    ok(&db, "cycle", json!({"action":"manage_workitems","id":cy["id"],"remove_ids":[aid]}));
    assert!(call(&db, "cycle", json!({"action":"archive","cycle_id":cy["id"]})).err, "só encerrado arquiva");
    ok(&db, "cycle", json!({"action":"archive","cycle_id":past["id"]}));
    assert_eq!(ok(&db, "cycle", json!({"action":"list","project_id":pid,"archived":true}))["count"], 1);
    ok(&db, "cycle", json!({"action":"delete","cycle_id":cy["id"]}));

    let md = ok(&db, "module", json!({"action":"create","project_id":pid,"name":"Login","status":"in-progress"}));
    assert!(call(&db, "module", json!({"action":"create","project_id":pid,"name":"X","status":"feito"})).err);
    ok(&db, "module", json!({"action":"manage_workitems","module_id":md["id"],"issues":[aid]}));
    assert_eq!(ok(&db, "module", json!({"action":"list_workitems","module_id":md["id"]}))["count"], 1);
    ok(&db, "module", json!({"action":"update","module_id":md["id"],"status":"completed"}));
    ok(&db, "module", json!({"action":"archive","module_id":md["id"]}));
    assert_eq!(ok(&db, "module", json!({"action":"list","project_id":pid}))["count"], 0);
    ok(&db, "module", json!({"action":"unarchive","module_id":md["id"]}));
    ok(&db, "module", json!({"action":"delete","module_id":md["id"]}));

    // páginas: workspace e projeto, atualizar, arquivar, apagar
    let pg = ok(&db, "page", json!({"action":"create","name":"Guia","body":"<p>x</p>"}));
    let pp = ok(&db, "page", json!({"action":"create","name":"Do projeto","project_id":pid}));
    assert_eq!(ok(&db, "page", json!({"action":"list","project_id":pid}))["count"], 1);
    ok(&db, "page", json!({"action":"update","page_id":pg["id"],"name":"Guia v2"}));
    assert_eq!(ok(&db, "page", json!({"action":"retrieve","id":pg["id"]}))["name"], "Guia v2");
    ok(&db, "page", json!({"action":"archive","page_id":pg["id"]}));
    assert!(!ok(&db, "page", json!({"action":"list"})).to_string().contains("Guia v2"));
    ok(&db, "page", json!({"action":"archive","page_id":pg["id"],"archive":false}));
    assert!(ok(&db, "page", json!({"action":"list"})).to_string().contains("Guia v2"));
    ok(&db, "page", json!({"action":"delete","page_id":pp["id"]}));
    assert!(call(&db, "page", json!({"action":"retrieve","page_id":pp["id"]})).err);
}

#[test]
fn legacy_aliases_match_resource_tools() {
    let (db, pid) = setup();
    assert_eq!(ok(&db, "get_me", json!({})), ok(&db, "member", json!({"action":"me"})));
    assert_eq!(ok(&db, "list_projects", json!({})), ok(&db, "project", json!({"action":"list"})));
    let it = ok(&db, "create_work_item", json!({"project_id":pid,"name":"Legado"}));
    assert_eq!(it["key"], "MCP-1");
    assert_eq!(ok(&db, "retrieve_work_item_by_identifier", json!({"identifier":"MCP-1"}))["name"], "Legado");
    assert_eq!(ok(&db, "search_work_items", json!({"query":"Legado"}))["count"], 1);
    assert_eq!(ok(&db, "count_work_items", json!({"project_id":pid}))["count"].as_u64().unwrap_or(1), 1);
    let cy = ok(&db, "create_cycle", json!({"project_id":pid,"name":"C","start_date":"2999-01-01","end_date":"2999-01-14"}));
    ok(&db, "add_work_items_to_cycle", json!({"cycle_id":cy["id"],"add_ids":[it["id"]]}));
    assert_eq!(ok(&db, "list_cycle_work_items", json!({"cycle_id":cy["id"]}))["count"], 1);
    ok(&db, "remove_work_item_from_cycle", json!({"cycle_id":cy["id"],"remove_ids":[it["id"]]}));
    assert_eq!(ok(&db, "list_cycle_work_items", json!({"cycle_id":cy["id"]}))["count"], 0);
    ok(&db, "create_project_estimate", json!({"project_id":pid,"type":"linear"}));
    assert_eq!(ok(&db, "get_project_estimate", json!({"project_id":pid}))["type"], "linear");
    // todas as tools anunciadas existem e respondem (com erro de parâmetro, nunca "desconhecida")
    let list = handle_mcp_raw(&db, &json!({"jsonrpc":"2.0","id":1,"method":"tools/list"}).to_string()).response.unwrap();
    for t in list["result"]["tools"].as_array().unwrap() {
        let o = call(&db, t["name"].as_str().unwrap(), json!({"action":"__invalida__"}));
        assert!(!o.text.contains("desconhecida"), "{} não está ligada: {}", t["name"], o.text);
        assert!(t["inputSchema"]["type"] == "object", "{}", t["name"]);
    }
}

#[test]
fn errors_are_explicit_never_panics() {
    let (db, _) = setup();
    // (ferramenta, argumentos, trecho esperado na mensagem)
    for (tool, args, want) in [
        ("nao_existe", json!({}), "desconhecida"),
        ("project", json!({}), "Ações válidas"),
        ("project", json!({"action":"retrieve"}), "project_id"),
        ("project", json!({"action":"create","name":"x"}), "identifier"),
        ("project", json!({"action":"create","name":"x","identifier":"?!"}), ""),
        ("workitem", json!({"action":"create","name":"sem projeto"}), "project_id"),
        ("workitem", json!({"action":"retrieve","workitem_id":"nao-existe"}), ""),
        ("workitem", json!({"action":"update"}), "workitem_id"),
        ("workitem_comment", json!({"action":"create","workitem_id":"x"}), "comment_html"),
        ("workitem_link", json!({"action":"create","workitem_id":"x"}), "url"),
        ("cycle", json!({"action":"list"}), "project_id"),
        ("cycle", json!({"action":"zzz"}), "Ações válidas"),
        ("module", json!({"action":"retrieve"}), "module_id"),
        ("workitem_relation", json!({"action":"zzz"}), "Ações válidas"),
        ("project_estimate", json!({"action":"zzz"}), "Ações válidas"),
        ("page", json!({"action":"retrieve"}), "page_id"),
        ("state", json!({"action":"create","project_id":"x"}), "name"),
        ("label", json!({"action":"delete"}), "label_id"),
    ] {
        let o = call(&db, tool, args.clone());
        assert!(o.err && o.text.contains(want) && !o.mutated, "{tool} {args}: err={} mutated={} {}", o.err, o.mutated, o.text);
    }
    // valores de tipos estranhos não derrubam o servidor
    for args in [json!({"action": 5}), json!({"action": null}), json!({"action":"list","project_id": 123}), json!({"action":"create","name":["a"],"project_id":{}})] {
        let _ = call(&db, "project", args.clone());
        let _ = call(&db, "workitem", args);
    }
    // requisição sem params / sem nome
    let o = handle_mcp_raw(&db, r#"{"jsonrpc":"2.0","id":9,"method":"tools/call"}"#);
    assert_eq!(o.response.unwrap()["result"]["isError"], true);
    assert!(!o.mutated);
}

#[test]
fn protocol_edges_and_pql_reference() {
    let db = Db::open_in_memory().unwrap();
    let r = |s: &str| handle_mcp_raw(&db, s);
    let init = r(r#"{"jsonrpc":"2.0","id":"abc","method":"initialize","params":{}}"#).response.unwrap();
    assert_eq!(init["id"], "abc", "id string é devolvido igual");
    assert!(init["result"]["capabilities"]["tools"].is_object() || init["result"]["capabilities"].is_object());
    assert_eq!(r(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#).response, None);
    assert_eq!(r("{quebrado").response.unwrap()["error"]["code"], -32700);
    assert_eq!(r(r#"{"jsonrpc":"2.0","id":2,"method":"x/y"}"#).response.unwrap()["error"]["code"], -32601);
    let refr = ok(&db, "get_pql_reference", json!({}));
    let text = refr["syntax"].as_str().unwrap();
    for must in ["OR", "AND", "openStates()", "isOverdue()", "hasNoLabel()", "dueDate"] {
        assert!(text.contains(must), "referência PQL sem {must}");
    }
    assert!(!text.contains("conjunções com AND"), "referência ficou desatualizada: {text}");
}
