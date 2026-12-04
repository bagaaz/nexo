use std::io::Read;
use crate::db::{estimate_values, CreateIssueInput, Db, IssueFilter, UpdateIssueInput};
use crate::mcp::handle_mcp_raw;
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use tiny_http::{Header, Method, Request, Response, Server, StatusCode};

/// `true` para endereços que só esta máquina alcança (padrão do Nexo).
pub fn is_loopback_host(host: &str) -> bool {
    host.eq_ignore_ascii_case("localhost") || host.trim_matches(['[', ']']).parse::<std::net::IpAddr>().map(|a| a.is_loopback()).unwrap_or(false)
}

pub fn spawn_http_server(
    db_path: PathBuf,
    port: u16,
    on_mutate: Arc<dyn Fn() + Send + Sync>,
) -> Result<u16, String> {
    spawn_http_server_on("127.0.0.1", db_path, port, on_mutate)
}

/// Sobe a API em `host:port`. Fora de loopback a chave de API passa a ser OBRIGATÓRIA (mesmo sem NEXO_REQUIRE_API_KEY):
/// expor a API na rede sem autenticação entregaria todos os dados.
pub fn spawn_http_server_on(
    host: &str,
    db_path: PathBuf,
    port: u16,
    on_mutate: Arc<dyn Fn() + Send + Sync>,
) -> Result<u16, String> {
    // Só IP ou localhost: qualquer outro texto iria para o DNS (lento e imprevisível) e esconderia o erro de digitação.
    if !host.eq_ignore_ascii_case("localhost") && host.trim_matches(['[', ']']).parse::<std::net::IpAddr>().is_err() {
        return Err(format!("Endereço de escuta inválido '{host}': use um IP (ex.: 0.0.0.0 ou 127.0.0.1) ou localhost."));
    }
    let exposed = !is_loopback_host(host);
    let addr = if host.contains(':') && !host.starts_with('[') { format!("[{host}]:{port}") } else { format!("{host}:{port}") };
    let server = Server::http(&addr).map_err(|e| format!("Falha ao iniciar servidor HTTP em {addr}: {e}"))?;
    if exposed {
        eprintln!("AVISO: API exposta na rede em {addr} sem TLS. Chave de API obrigatória. Coloque um proxy reverso com HTTPS (Caddy/nginx) na frente antes de usar fora de uma rede confiável.");
    }
    let actual_port = server
        .server_addr()
        .to_ip()
        .map(|a| a.port())
        .unwrap_or(port);

    std::thread::Builder::new()
        .name("nexo-http".into())
        .spawn(move || {
            let Ok(db) = Db::open(&db_path) else {
                return;
            };
            for req in server.incoming_requests() {
                let mutated = handle_http_request(&db, req, exposed);
                if mutated {
                    on_mutate();
                }
            }
        })
        .map_err(|e| e.to_string())?;

    Ok(actual_port)
}

fn json_response(status: u16, body: Value) -> Response<std::io::Cursor<Vec<u8>>> {
    let bytes = serde_json::to_vec(&body).unwrap_or_else(|_| b"{}".to_vec());
    let mut resp = Response::from_data(bytes).with_status_code(StatusCode(status));
    if let Ok(h) = Header::from_bytes("Content-Type", "application/json; charset=utf-8") {
        resp.add_header(h);
    }
    if let Ok(h) = Header::from_bytes("Access-Control-Allow-Origin", "*") {
        resp.add_header(h);
    }
    if let Ok(h) = Header::from_bytes("X-RateLimit-Remaining", "9999") {
        resp.add_header(h);
    }
    resp
}

fn empty_response(status: u16) -> Response<std::io::Cursor<Vec<u8>>> {
    let mut resp = Response::from_data(Vec::new()).with_status_code(StatusCode(status));
    if let Ok(h) = Header::from_bytes("Access-Control-Allow-Origin", "*") {
        resp.add_header(h);
    }
    if let Ok(h) = Header::from_bytes("Access-Control-Allow-Methods", "GET, POST, PATCH, PUT, DELETE, OPTIONS") {
        resp.add_header(h);
    }
    if let Ok(h) = Header::from_bytes("Access-Control-Allow-Headers", "Content-Type, X-API-Key, X-Workspace-Slug") {
        resp.add_header(h);
    }
    resp
}

fn parse_query(raw: Option<&str>) -> HashMap<String, String> {
    let mut out = HashMap::new();
    let Some(q) = raw else { return out };
    for pair in q.split('&') {
        if pair.is_empty() {
            continue;
        }
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        out.insert(url_decode(k), url_decode(v));
    }
    out
}

fn url_decode(s: &str) -> String {
    let mut bytes = Vec::with_capacity(s.len());
    let raw = s.as_bytes();
    let mut i = 0;
    while i < raw.len() {
        if raw[i] == b'+' {
            bytes.push(b' ');
            i += 1;
        } else if raw[i] == b'%' && i + 2 < raw.len() {
            if let Ok(hex) = std::str::from_utf8(&raw[i + 1..i + 3]) {
                if let Ok(val) = u8::from_str_radix(hex, 16) {
                    bytes.push(val);
                    i += 3;
                    continue;
                }
            }
            bytes.push(raw[i]);
            i += 1;
        } else {
            bytes.push(raw[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

fn paginate<T: Serialize>(items: Vec<T>, query: &HashMap<String, String>) -> Value {
    let total = items.len();
    let limit = query
        .get("per_page")
        .and_then(|s| s.parse::<usize>().ok())
        .unwrap_or(100)
        .clamp(1, 1000);
    let page = query
        .get("cursor")
        .and_then(|c| c.split(':').nth(1))
        .and_then(|p| p.parse::<usize>().ok())
        .unwrap_or(0);
    let offset = page * limit;
    let slice: Vec<&T> = items.iter().skip(offset).take(limit).collect();
    let has_next = offset + slice.len() < total;
    let has_prev = page > 0;
    let total_pages = if total == 0 { 0 } else { total.div_ceil(limit) };
    json!({
        "grouped_by": Value::Null,
        "sub_grouped_by": Value::Null,
        "total_count": total,
        "next_cursor": format!("{limit}:{}:0", page + 1),
        "prev_cursor": format!("{limit}:{}:1", if page > 0 { page - 1 } else { 0 }),
        "next_page_results": has_next,
        "prev_page_results": has_prev,
        "count": slice.len(),
        "total_pages": total_pages,
        "total_results": total,
        "extra_stats": Value::Null,
        "results": slice
    })
}

const MAX_BODY: u64 = 16 << 20;

fn handle_http_request(db: &Db, mut req: Request, force_key: bool) -> bool {
    let method = req.method().clone();
    if method == Method::Options {
        let _ = req.respond(empty_response(204));
        return false;
    }

    let full_url = req.url().to_string();
    let (path, raw_query) = full_url
        .split_once('?')
        .map(|(p, q)| (p, Some(q)))
        .unwrap_or((full_url.as_str(), None));
    let query = parse_query(raw_query);

    if path == "/health" {
        let _ = req.respond(json_response(200, json!({ "status": "ok", "service": "nexo" })));
        return false;
    }

    // Validação de X-API-Key: se o cliente enviou X-API-Key (ou NEXO_REQUIRE_API_KEY=1), valida estritamente
    let require_key = force_key || crate::db::env_var("REQUIRE_API_KEY").as_deref() == Some("1");
    let supplied_key = req
        .headers()
        .iter()
        .find(|h| h.field.equiv("X-API-Key"))
        .map(|h| h.value.as_str().to_string());

    if let Some(ref k) = supplied_key {
        if !db.validate_api_key(k) {
            let _ = req.respond(json_response(401, json!({ "detail": "Given API token is not valid" })));
            return false;
        }
    } else if require_key {
        let _ = req.respond(json_response(401, json!({ "detail": "Authentication credentials were not provided." })));
        return false;
    }

    if path.trim_end_matches('/').ends_with("/export") && query.get("format").map(String::as_str) == Some("csv") {
        let resp = match db.export_issues_csv() {
            Ok(csv) => {
                let mut r = Response::from_data(csv.into_bytes());
                if let Ok(h) = Header::from_bytes("Content-Type", "text/csv; charset=utf-8") {
                    r.add_header(h);
                }
                r
            }
            Err(e) => Response::from_data(e.into_bytes()).with_status_code(StatusCode(500)),
        };
        let _ = req.respond(resp);
        return false;
    }

    // Teto no corpo: sem ele um POST gigante (ou sem Content-Length) enche a memória. 16 MiB cobre um CSV grande.
    let mut body_str = String::new();
    let _ = req.as_reader().take(MAX_BODY + 1).read_to_string(&mut body_str);
    if body_str.len() as u64 > MAX_BODY {
        let _ = req.respond(json_response(413, json!({ "error": "Corpo da requisição grande demais (máximo 16 MiB)." })));
        return false;
    }

    // Endpoint MCP Streamable HTTP (/mcp ou /http/api-key/mcp)
    if (path == "/mcp" || path == "/http/api-key/mcp") && method == Method::Post {
        let outcome = handle_mcp_raw(db, &body_str);
        match outcome.response {
            Some(v) => {
                let _ = req.respond(json_response(200, v));
            }
            None => {
                let _ = req.respond(empty_response(202));
            }
        }
        return outcome.mutated;
    }

    let body_json: Value = if body_str.trim().is_empty() {
        json!({})
    } else {
        match serde_json::from_str(&body_str) {
            Ok(v) => v,
            Err(_) => {
                let _ = req.respond(json_response(400, json!({ "error": "Request body must be valid JSON." })));
                return false;
            }
        }
    };

    let segs: Vec<&str> = path.trim_matches('/').split('/').filter(|s| !s.is_empty()).collect();
    let (status, resp_val, mutated) = route_api_v1(db, &method, &segs, &query, &body_json);
    if status == 204 {
        let _ = req.respond(empty_response(204));
    } else {
        let _ = req.respond(json_response(status, resp_val));
    }
    mutated
}

fn route_api_v1(
    db: &Db,
    method: &Method,
    segs: &[&str],
    query: &HashMap<String, String>,
    body: &Value,
) -> (u16, Value, bool) {
    // Suporta /api/v1/...
    let s = if segs.len() >= 2 && segs[0] == "api" && segs[1] == "v1" {
        &segs[2..]
    } else if !segs.is_empty() && segs[0] == "api" {
        &segs[1..]
    } else {
        return (404, json!({ "error": "Endpoint não encontrado" }), false);
    };

    // GET /api/v1/users/me/
    if s == ["users", "me"] && *method == Method::Get {
        return (200, json!(db.get_me()), false);
    }

    if s.first() == Some(&"webhooks") {
        let mut hooks: Vec<Value> = db.get_kv("webhooks").and_then(|v| serde_json::from_str(&v).ok()).unwrap_or_default();
        let save = |h: &Vec<Value>| db.set_kv("webhooks", &Value::Array(h.clone()).to_string());
        return match (method, s.len()) {
            (Method::Get, 1) => (200, Value::Array(hooks), false),
            (Method::Get, 2) if s[1] == "logs" => (200, Value::Array(crate::webhook::recent_deliveries()), false),
            (Method::Post, 1) => {
                let url = body["url"].as_str().unwrap_or_default();
                if !(url.starts_with("http://") || url.starts_with("https://")) {
                    return (400, json!({ "error": "url deve começar com http:// ou https://" }), false);
                }
                let hook = json!({
                    "id": uuid::Uuid::new_v4().to_string(), "url": url, "active": true,
                    "secret": body["secret"].as_str().map(String::from).unwrap_or_else(|| uuid::Uuid::new_v4().simple().to_string()),
                });
                hooks.push(hook.clone());
                match save(&hooks) { Ok(()) => (201, hook, false), Err(e) => (500, json!({ "error": e }), false) }
            }
            (Method::Delete, 2) => {
                hooks.retain(|h| h["id"] != s[1]);
                match save(&hooks) { Ok(()) => (204, json!({}), false), Err(e) => (500, json!({ "error": e }), false) }
            }
            _ => (404, json!({ "error": "Rota não encontrada" }), false),
        };
    }
    if s == ["import"] && *method == Method::Post {
        let (Some(pid), Some(csv)) = (body["project_id"].as_str(), body["csv"].as_str()) else {
            return (400, json!({ "error": "informe project_id e csv" }), false);
        };
        return match db.import_issues_csv(pid, csv, body["skip_existing"].as_bool().unwrap_or(false)) {
            Ok((n, erros)) => (200, json!({ "imported": n, "errors": erros }), n > 0),
            Err(e) => (400, json!({ "error": e }), false),
        };
    }
    if s == ["export"] && *method == Method::Get {
        return match db.export_json() {
            Ok(v) => (200, v, false),
            Err(e) => (500, json!({ "error": e }), false),
        };
    }

    // Rotas sob /workspaces/{slug}/...
    if s.len() < 2 || s[0] != "workspaces" {
        return (404, json!({ "error": "Rota não encontrada" }), false);
    }
    let rest = &s[2..]; // ignora slug (aceita 'local' ou qualquer slug configurado)

    if rest.is_empty() && *method == Method::Get {
        return (200, json!(db.get_workspace()), false);
    }
    if (rest == ["members"] || rest == ["members-lite"]) && *method == Method::Get {
        return (200, paginate(vec![db.get_me()], query), false);
    }

    // /workspaces/{slug}/work-items/search/ ou /issues/search/
    if rest.len() == 2 && (rest[0] == "work-items" || rest[0] == "issues") {
        if rest[1] == "search" && *method == Method::Get {
            let q = query.get("search").or_else(|| query.get("query")).cloned().unwrap_or_default();
            let flt = IssueFilter {
                project_id: query.get("project_id").cloned(),
                search: Some(q),
                ..Default::default()
            };
            return match db.list_issues(&flt) {
                Ok(issues) => (200, json!({ "issues": issues }), false),
                Err(e) => (400, json!({ "error": e }), false),
            };
        }
        // /workspaces/{slug}/work-items/APP-1/
        if *method == Method::Get {
            return match db.get_issue_by_identifier(rest[1]) {
                Ok(i) => (200, json!(i), false),
                Err(e) => (404, json!({ "error": e }), false),
            };
        }
    }

    // /workspaces/{slug}/pages/ e /workspaces/{slug}/pages/{page_id}/
    if !rest.is_empty() && rest[0] == "pages" {
        return handle_pages_routes(db, method, &rest[1..], None, query, body);
    }

    // /workspaces/{slug}/projects/...
    if !rest.is_empty() && (rest[0] == "projects" || rest[0] == "projects-lite") {
        if rest.len() == 1 {
            return match method {
                Method::Get => match db.list_projects(false) {
                    Ok(list) => (200, paginate(list, query), false),
                    Err(e) => (500, json!({ "error": e.to_string() }), false),
                },
                Method::Post => {
                    let name = body.get("name").and_then(Value::as_str).unwrap_or("");
                    let ident = body.get("identifier").and_then(Value::as_str).unwrap_or("");
                    let desc = body.get("description").and_then(Value::as_str).unwrap_or("");
                    let emoji = body.get("emoji").and_then(Value::as_str).unwrap_or("🚀");
                    match db.create_project(name, ident, desc, emoji) {
                        Ok(p) => (201, json!(p), true),
                        Err(e) => (400, json!({ "error": e }), false),
                    }
                }
                _ => (405, json!({ "error": "Método não permitido" }), false),
            };
        }

        let project_id = rest[1];
        if rest.len() == 2 {
            return match method {
                Method::Get => match db.get_project(project_id) {
                    Ok(p) => (200, json!(p), false),
                    Err(e) => (404, json!({ "error": e }), false),
                },
                Method::Patch | Method::Put => match db.update_project(
                    project_id,
                    body.get("name").and_then(Value::as_str),
                    body.get("description").and_then(Value::as_str),
                    body.get("emoji").and_then(Value::as_str),
                    None,
                ) {
                    Ok(p) => (200, json!(p), true),
                    Err(e) => (400, json!({ "error": e }), false),
                },
                Method::Delete => match db.delete_project(project_id) {
                    Ok(()) => (204, Value::Null, true),
                    Err(e) => (400, json!({ "error": e }), false),
                },
                _ => (405, json!({ "error": "Método não permitido" }), false),
            };
        }

        if rest.len() == 3 && rest[2] == "archive" {
            return match method {
                Method::Post => match db.update_project(project_id, None, None, None, Some(true)) {
                    Ok(p) => (200, json!(p), true),
                    Err(e) => (400, json!({ "error": e }), false),
                },
                Method::Delete => match db.update_project(project_id, None, None, None, Some(false)) {
                    Ok(_) => (204, Value::Null, true),
                    Err(e) => (400, json!({ "error": e }), false),
                },
                _ => (405, json!({ "error": "Método não permitido" }), false),
            };
        }

        let sub = &rest[2..];
        if sub[0] == "states" {
            return handle_states_routes(db, method, project_id, &sub[1..], query, body);
        }
        if sub[0] == "labels" {
            return handle_labels_routes(db, method, project_id, &sub[1..], query, body);
        }
        if sub[0] == "pages" {
            return handle_pages_routes(db, method, &sub[1..], Some(project_id), query, body);
        }
        if sub[0] == "work-items" || sub[0] == "issues" {
            return handle_issues_routes(db, method, project_id, &sub[1..], query, body);
        }
        if sub[0] == "cycles" {
            return handle_cycles_routes(db, method, project_id, &sub[1..], query, body);
        }
        if sub[0] == "modules" {
            return handle_modules_routes(db, method, project_id, &sub[1..], query, body);
        }
        // Estimativa do projeto: um sistema pré-definido (GET mostra os pontos; PATCH troca o sistema)
        if sub[0] == "estimates" {
            return match method {
                Method::Get => match db.get_project(project_id) {
                    Ok(p) => (200, json!({ "type": p.estimate_system, "points": estimate_values(&p.estimate_system) }), false),
                    Err(e) => (404, json!({ "error": e }), false),
                },
                Method::Post | Method::Patch | Method::Put => {
                    let system = body.get("type").or_else(|| body.get("system")).and_then(Value::as_str).unwrap_or("");
                    match db.set_project_estimate_system(project_id, system) {
                        Ok(p) => (200, json!({ "type": p.estimate_system, "points": estimate_values(&p.estimate_system) }), true),
                        Err(e) => (400, json!({ "error": e }), false),
                    }
                }
                Method::Delete => match db.set_project_estimate_system(project_id, "none") {
                    Ok(_) => (204, Value::Null, true),
                    Err(e) => (400, json!({ "error": e }), false),
                },
                _ => (405, json!({ "error": "Método não permitido" }), false),
            };
        }
    }

    (404, json!({ "error": "The requested resource does not exist." }), false)
}

fn handle_states_routes(
    db: &Db,
    method: &Method,
    project_id: &str,
    tail: &[&str],
    query: &HashMap<String, String>,
    body: &Value,
) -> (u16, Value, bool) {
    if tail.is_empty() {
        return match method {
            Method::Get => match db.list_states(project_id) {
                Ok(list) => (200, paginate(list, query), false),
                Err(e) => (400, json!({ "error": e.to_string() }), false),
            },
            Method::Post => {
                let name = body.get("name").and_then(Value::as_str).unwrap_or("");
                let color = body.get("color").and_then(Value::as_str).unwrap_or("#3F76FF");
                let group = body.get("group").and_then(Value::as_str).unwrap_or("unstarted");
                let is_def = body.get("default").and_then(Value::as_bool).unwrap_or(false);
                match db.create_state(project_id, name, color, group, is_def) {
                    Ok(st) => (201, json!(st), true),
                    Err(e) => (400, json!({ "error": e }), false),
                }
            }
            _ => (405, json!({ "error": "Método não permitido" }), false),
        };
    }
    let state_id = tail[0];
    match method {
        Method::Get => match db
            .list_states(project_id)
            .map_err(|e| e.to_string())
            .and_then(|v| v.into_iter().find(|s| s.id == state_id).ok_or_else(|| "Não encontrado".into()))
        {
            Ok(st) => (200, json!(st), false),
            Err(e) => (404, json!({ "error": e }), false),
        },
        Method::Patch | Method::Put => match db.update_state(
            state_id,
            body.get("name").and_then(Value::as_str),
            body.get("color").and_then(Value::as_str),
            body.get("group").and_then(Value::as_str),
            body.get("default").and_then(Value::as_bool),
        ) {
            Ok(st) => (200, json!(st), true),
            Err(e) => (400, json!({ "error": e }), false),
        },
        Method::Delete => match db.delete_state(state_id) {
            Ok(()) => (204, Value::Null, true),
            Err(e) => (400, json!({ "error": e }), false),
        },
        _ => (405, json!({ "error": "Método não permitido" }), false),
    }
}

fn handle_labels_routes(
    db: &Db,
    method: &Method,
    project_id: &str,
    tail: &[&str],
    query: &HashMap<String, String>,
    body: &Value,
) -> (u16, Value, bool) {
    if tail.is_empty() {
        return match method {
            Method::Get => match db.list_labels(project_id) {
                Ok(list) => (200, paginate(list, query), false),
                Err(e) => (400, json!({ "error": e.to_string() }), false),
            },
            Method::Post => {
                let name = body.get("name").and_then(Value::as_str).unwrap_or("");
                let color = body.get("color").and_then(Value::as_str).unwrap_or("#009FF5");
                let desc = body.get("description").and_then(Value::as_str).unwrap_or("");
                let parent = body.get("parent").and_then(Value::as_str);
                match db.create_label(project_id, name, color, desc, parent) {
                    Ok(l) => (201, json!(l), true),
                    Err(e) => (400, json!({ "error": e }), false),
                }
            }
            _ => (405, json!({ "error": "Método não permitido" }), false),
        };
    }
    let label_id = tail[0];
    match method {
        Method::Patch | Method::Put => match db.update_label(
            label_id,
            body.get("name").and_then(Value::as_str),
            body.get("color").and_then(Value::as_str),
            body.get("description").and_then(Value::as_str),
        ) {
            Ok(l) => (200, json!(l), true),
            Err(e) => (400, json!({ "error": e }), false),
        },
        Method::Delete => match db.delete_label(label_id) {
            Ok(()) => (204, Value::Null, true),
            Err(e) => (400, json!({ "error": e }), false),
        },
        _ => (405, json!({ "error": "Método não permitido" }), false),
    }
}

fn handle_issues_routes(
    db: &Db,
    method: &Method,
    project_id: &str,
    tail: &[&str],
    query: &HashMap<String, String>,
    body: &Value,
) -> (u16, Value, bool) {
    if tail.is_empty() {
        return match method {
            Method::Get => {
                let flt = IssueFilter {
                    project_id: Some(project_id.to_string()),
                    state_id: query.get("state").cloned(),
                    state_group: query.get("state_group").cloned(),
                    priority: query.get("priority").cloned(),
                    label_id: query.get("labels").cloned(),
                    search: query.get("search").cloned(),
                    pql: query.get("pql").cloned(),
                    order_by: query.get("order_by").cloned(),
                    ..Default::default()
                };
                match db.list_issues(&flt) {
                    Ok(list) => (200, paginate(list, query), false),
                    Err(e) => (400, json!({ "error": e }), false),
                }
            }
            Method::Post => {
                let labels = body.get("labels").and_then(Value::as_array).map(|arr| {
                    arr.iter()
                        .filter_map(|v| v.as_str().map(str::to_string))
                        .collect::<Vec<_>>()
                });
                let input = CreateIssueInput {
                    project_id: project_id.to_string(),
                    name: body.get("name").and_then(Value::as_str).unwrap_or("").to_string(),
                    description_html: body
                        .get("description_html")
                        .or_else(|| body.get("description"))
                        .and_then(Value::as_str)
                        .map(str::to_string),
                    state: body.get("state").and_then(Value::as_str).map(str::to_string),
                    priority: body.get("priority").and_then(Value::as_str).map(str::to_string),
                    start_date: body.get("start_date").and_then(Value::as_str).map(str::to_string),
                    target_date: body.get("target_date").and_then(Value::as_str).map(str::to_string),
                    parent: body.get("parent").and_then(Value::as_str).map(str::to_string),
                    labels,
                    estimate_point: body.get("estimate_point").and_then(Value::as_str).map(str::to_string),
                    cycle: body.get("cycle").or_else(|| body.get("cycle_id")).and_then(Value::as_str).map(str::to_string),
                    modules: str_list(body, "modules"),
                };
                match db.create_issue(input) {
                    Ok(issue) => (201, json!(issue), true),
                    Err(e) => (400, json!({ "error": e }), false),
                }
            }
            _ => (405, json!({ "error": "Método não permitido" }), false),
        };
    }

    let issue_id = tail[0];
    if tail.len() == 1 {
        return match method {
            Method::Get => match db.get_issue(issue_id) {
                Ok(i) => (200, json!(i), false),
                Err(e) => (404, json!({ "error": e }), false),
            },
            Method::Patch | Method::Put => {
                let labels = body.get("labels").and_then(Value::as_array).map(|arr| {
                    arr.iter()
                        .filter_map(|v| v.as_str().map(str::to_string))
                        .collect::<Vec<_>>()
                });
                let input = UpdateIssueInput {
                    name: body.get("name").and_then(Value::as_str).map(str::to_string),
                    description_html: body
                        .get("description_html")
                        .or_else(|| body.get("description"))
                        .and_then(Value::as_str)
                        .map(str::to_string),
                    state: body.get("state").and_then(Value::as_str).map(str::to_string),
                    priority: body.get("priority").and_then(Value::as_str).map(str::to_string),
                    start_date: body.get("start_date").map(|v| v.as_str().map(str::to_string)),
                    target_date: body.get("target_date").map(|v| v.as_str().map(str::to_string)),
                    parent: body.get("parent").map(|v| v.as_str().map(str::to_string)),
                    sort_order: body.get("sort_order").and_then(Value::as_f64),
                    labels,
                    archived: body.get("archived").and_then(Value::as_bool),
                    estimate_point: opt_str(body, "estimate_point"),
                    cycle: opt_str(body, "cycle").or_else(|| opt_str(body, "cycle_id")),
                    modules: str_list(body, "modules"),
                };
                match db.update_issue(issue_id, input) {
                    Ok(i) => (200, json!(i), true),
                    Err(e) => (400, json!({ "error": e }), false),
                }
            }
            Method::Delete => match db.delete_issue(issue_id) {
                Ok(()) => (204, Value::Null, true),
                Err(e) => (400, json!({ "error": e }), false),
            },
            _ => (405, json!({ "error": "Método não permitido" }), false),
        };
    }

    match tail[1] {
        "comments" => {
            if tail.len() == 2 {
                match method {
                    Method::Get => match db.list_comments(issue_id) {
                        Ok(list) => (200, paginate(list, query), false),
                        Err(e) => (400, json!({ "error": e.to_string() }), false),
                    },
                    Method::Post => {
                        let txt = body
                            .get("comment_html")
                            .or_else(|| body.get("comment"))
                            .and_then(Value::as_str)
                            .unwrap_or("");
                        match db.create_comment(issue_id, txt) {
                            Ok(c) => (201, json!(c), true),
                            Err(e) => (400, json!({ "error": e }), false),
                        }
                    }
                    _ => (405, json!({ "error": "Método não permitido" }), false),
                }
            } else {
                let cid = tail[2];
                match method {
                    Method::Patch | Method::Put => {
                        let txt = body
                            .get("comment_html")
                            .or_else(|| body.get("comment"))
                            .and_then(Value::as_str)
                            .unwrap_or("");
                        match db.update_comment(cid, txt) {
                            Ok(c) => (200, json!(c), true),
                            Err(e) => (400, json!({ "error": e }), false),
                        }
                    }
                    Method::Delete => match db.delete_comment(cid) {
                        Ok(()) => (204, Value::Null, true),
                        Err(e) => (400, json!({ "error": e }), false),
                    },
                    _ => (405, json!({ "error": "Método não permitido" }), false),
                }
            }
        }
        "activities" if *method == Method::Get => match db.list_activities(issue_id) {
            Ok(list) => (200, paginate(list, query), false),
            Err(e) => (400, json!({ "error": e.to_string() }), false),
        },
        "links" => {
            if tail.len() == 2 {
                match method {
                    Method::Get => match db.list_links(issue_id) {
                        Ok(list) => (200, paginate(list, query), false),
                        Err(e) => (400, json!({ "error": e.to_string() }), false),
                    },
                    Method::Post => {
                        let title = body.get("title").and_then(Value::as_str).unwrap_or("");
                        let url = body.get("url").and_then(Value::as_str).unwrap_or("");
                        match db.create_link(issue_id, title, url) {
                            Ok(l) => (201, json!(l), true),
                            Err(e) => (400, json!({ "error": e }), false),
                        }
                    }
                    _ => (405, json!({ "error": "Método não permitido" }), false),
                }
            } else {
                match method {
                    Method::Delete => match db.delete_link(tail[2]) {
                        Ok(()) => (204, Value::Null, true),
                        Err(e) => (400, json!({ "error": e }), false),
                    },
                    _ => (405, json!({ "error": "Método não permitido" }), false),
                }
            }
        }
        "relations" => match (method, tail.get(2)) {
            (Method::Get, None) => match db.list_relations(issue_id) {
                Ok(list) => (200, json!(list), false),
                Err(e) => (400, json!({ "error": e }), false),
            },
            (Method::Post, None) => {
                let rtype = body.get("relation_type").and_then(Value::as_str).unwrap_or("");
                let mut targets = str_list(body, "issues").unwrap_or_default();
                if let Some(one) = body.get("related_issue").and_then(Value::as_str) {
                    targets.push(one.to_string());
                }
                if targets.is_empty() {
                    return (400, json!({ "error": "Informe related_issue ou issues" }), false);
                }
                let mut created = Vec::new();
                for t in targets {
                    match db.create_relation(issue_id, &t, rtype) {
                        Ok(r) => created.push(r),
                        Err(e) => return (400, json!({ "error": e, "created": created }), !created.is_empty()),
                    }
                }
                (201, json!(created), true)
            }
            (Method::Delete, Some(related)) => match db.delete_relation(issue_id, related) {
                Ok(()) => (204, Value::Null, true),
                Err(e) => (404, json!({ "error": e }), false),
            },
            _ => (405, json!({ "error": "Método não permitido" }), false),
        },
        _ => (404, json!({ "error": "Sub-recurso não encontrado" }), false),
    }
}

/// `null` limpa o campo; ausente mantém. Igual ao PATCH do Plane.
fn opt_str(body: &Value, key: &str) -> Option<Option<String>> {
    body.get(key).map(|v| v.as_str().map(str::to_string))
}

fn str_list(body: &Value, key: &str) -> Option<Vec<String>> {
    body.get(key)
        .and_then(Value::as_array)
        .map(|arr| arr.iter().filter_map(|v| v.as_str().map(str::to_string)).collect())
}

fn handle_cycles_routes(db: &Db, method: &Method, project_id: &str, tail: &[&str], query: &HashMap<String, String>, body: &Value) -> (u16, Value, bool) {
    let res = |r: Result<Value, String>, ok: u16, m: bool| match r {
        Ok(v) => (ok, v, m),
        Err(e) => (400, json!({ "error": e }), false),
    };
    match (method, tail) {
        (Method::Get, []) => match db.list_cycles(project_id, false) {
            Ok(list) => {
                let view = query.get("cycle_view").map(String::as_str).unwrap_or("all");
                let list: Vec<_> = list.into_iter().filter(|c| view == "all" || c.status == view).collect();
                (200, paginate(list, query), false)
            }
            Err(e) => (400, json!({ "error": e }), false),
        },
        (Method::Post, []) => res(
            db.create_cycle(
                project_id,
                body.get("name").and_then(Value::as_str).unwrap_or(""),
                body.get("description").and_then(Value::as_str).unwrap_or(""),
                body.get("start_date").and_then(Value::as_str).map(str::to_string),
                body.get("end_date").and_then(Value::as_str).map(str::to_string),
            )
            .map(|c| json!(c)),
            201,
            true,
        ),
        (Method::Get, [cid]) => match db.get_cycle(cid) {
            Ok(c) => (200, json!(c), false),
            Err(e) => (404, json!({ "error": e }), false),
        },
        (Method::Patch | Method::Put, [cid]) => res(
            db.update_cycle(
                cid,
                body.get("name").and_then(Value::as_str),
                body.get("description").and_then(Value::as_str),
                opt_str(body, "start_date"),
                opt_str(body, "end_date"),
            )
            .map(|c| json!(c)),
            200,
            true,
        ),
        (Method::Delete, [cid]) => res(db.delete_cycle(cid).map(|_| Value::Null), 204, true),
        (Method::Post, [cid, "archive"]) => res(db.set_cycle_archived(cid, true).map(|c| json!(c)), 200, true),
        (Method::Delete, [cid, "archive"]) => res(db.set_cycle_archived(cid, false).map(|_| Value::Null), 204, true),
        (Method::Get, [cid, "progress"]) => res(db.cycle_burndown(cid).map(|v| json!(v)), 200, false),
        (Method::Post, [cid, "transfer-issues"]) => {
            let to = body.get("new_cycle_id").and_then(Value::as_str).unwrap_or("");
            res(db.transfer_cycle_issues(cid, to).map(|n| json!({ "transferred": n })), 200, true)
        }
        (Method::Get, [cid, "cycle-issues"]) => match db.list_issues(&IssueFilter { cycle_id: Some(cid.to_string()), ..Default::default() }) {
            Ok(list) => (200, paginate(list, query), false),
            Err(e) => (400, json!({ "error": e }), false),
        },
        (Method::Post, [cid, "cycle-issues"]) => {
            for iid in str_list(body, "issues").unwrap_or_default() {
                if let Err(e) = db.set_issue_cycle(&iid, Some(cid)) {
                    return (400, json!({ "error": e }), true);
                }
            }
            (201, json!({ "ok": true }), true)
        }
        (Method::Delete, [_, "cycle-issues", iid]) => res(db.set_issue_cycle(iid, None).map(|_| Value::Null), 204, true),
        _ => (404, json!({ "error": "Rota de ciclo não encontrada" }), false),
    }
}

fn handle_modules_routes(db: &Db, method: &Method, project_id: &str, tail: &[&str], query: &HashMap<String, String>, body: &Value) -> (u16, Value, bool) {
    let res = |r: Result<Value, String>, ok: u16, m: bool| match r {
        Ok(v) => (ok, v, m),
        Err(e) => (400, json!({ "error": e }), false),
    };
    match (method, tail) {
        (Method::Get, []) => match db.list_modules(project_id, false) {
            Ok(list) => (200, paginate(list, query), false),
            Err(e) => (400, json!({ "error": e }), false),
        },
        (Method::Post, []) => res(
            db.create_module(
                project_id,
                body.get("name").and_then(Value::as_str).unwrap_or(""),
                body.get("description").and_then(Value::as_str).unwrap_or(""),
                body.get("status").and_then(Value::as_str),
                body.get("start_date").and_then(Value::as_str).map(str::to_string),
                body.get("target_date").and_then(Value::as_str).map(str::to_string),
            )
            .map(|m| json!(m)),
            201,
            true,
        ),
        (Method::Get, [mid]) => match db.get_module(mid) {
            Ok(m) => (200, json!(m), false),
            Err(e) => (404, json!({ "error": e }), false),
        },
        (Method::Patch | Method::Put, [mid]) => res(
            db.update_module(
                mid,
                body.get("name").and_then(Value::as_str),
                body.get("description").and_then(Value::as_str),
                body.get("status").and_then(Value::as_str),
                opt_str(body, "start_date"),
                opt_str(body, "target_date"),
            )
            .map(|m| json!(m)),
            200,
            true,
        ),
        (Method::Delete, [mid]) => res(db.delete_module(mid).map(|_| Value::Null), 204, true),
        (Method::Post, [mid, "archive"]) => res(db.set_module_archived(mid, true).map(|m| json!(m)), 200, true),
        (Method::Delete, [mid, "archive"]) => res(db.set_module_archived(mid, false).map(|_| Value::Null), 204, true),
        (Method::Get, [mid, "module-issues"]) => match db.list_issues(&IssueFilter { module_id: Some(mid.to_string()), ..Default::default() }) {
            Ok(list) => (200, paginate(list, query), false),
            Err(e) => (400, json!({ "error": e }), false),
        },
        (Method::Post, [mid, "module-issues"]) => {
            for iid in str_list(body, "issues").unwrap_or_default() {
                if let Err(e) = db.set_issue_module(&iid, mid, true) {
                    return (400, json!({ "error": e }), true);
                }
            }
            (201, json!({ "ok": true }), true)
        }
        (Method::Delete, [mid, "module-issues", iid]) => res(db.set_issue_module(iid, mid, false).map(|_| Value::Null), 204, true),
        _ => (404, json!({ "error": "Rota de módulo não encontrada" }), false),
    }
}

fn handle_pages_routes(
    db: &Db,
    method: &Method,
    tail: &[&str],
    project_id: Option<&str>,
    query: &HashMap<String, String>,
    body: &Value,
) -> (u16, Value, bool) {
    if tail.is_empty() {
        return match method {
            Method::Get => match db.list_pages(project_id, false) {
                Ok(list) => (200, paginate(list, query), false),
                Err(e) => (400, json!({ "error": e.to_string() }), false),
            },
            Method::Post => {
                let name = body.get("name").and_then(Value::as_str).unwrap_or("Página sem título");
                let html = body.get("description_html").and_then(Value::as_str).unwrap_or("");
                let par = body.get("parent_id").and_then(Value::as_str);
                match db.create_page(project_id, par, name, html) {
                    Ok(p) => (201, json!(p), true),
                    Err(e) => (400, json!({ "error": e }), false),
                }
            }
            _ => (405, json!({ "error": "Método não permitido" }), false),
        };
    }
    let page_id = tail[0];
    match method {
        Method::Get => match db.get_page(page_id) {
            Ok(p) => (200, json!(p), false),
            Err(e) => (404, json!({ "error": e }), false),
        },
        Method::Patch | Method::Put => match db.update_page(
            page_id,
            body.get("name").and_then(Value::as_str),
            body.get("description_html").and_then(Value::as_str),
        ) {
            Ok(p) => (200, json!(p), true),
            Err(e) => (400, json!({ "error": e }), false),
        },
        Method::Delete => match db.delete_page(page_id) {
            Ok(()) => (204, Value::Null, true),
            Err(e) => (400, json!({ "error": e }), false),
        },
        _ => (405, json!({ "error": "Método não permitido" }), false),
    }
}
