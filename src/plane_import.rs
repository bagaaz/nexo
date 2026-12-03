//! Importa projetos e itens de um Plane oficial (ex.: docker local) pela API pública v1 (`X-API-Key`).
//! Cobre: projetos, estados, etiquetas, itens (com pai, datas, prioridade), comentários e links.
//! shortcut: não importa ciclos, módulos, páginas, anexos nem estimativas; a chave `APP-N` é regerada na ordem de `sequence_id`
//! (buracos de itens apagados no Plane não são preservados). Idempotente: itens com o mesmo nome no projeto são pulados.
use crate::db::{CreateIssueInput, Db, IssueFilter, UpdateIssueInput};
use serde_json::Value;
use std::collections::HashMap;
use std::time::Duration;

#[derive(Debug, Default)]
pub struct Summary {
    pub projects: usize,
    pub issues: usize,
    pub skipped: usize,
    pub comments: usize,
    pub warnings: Vec<String>,
}

fn get(base: &str, key: &str, path: &str, query: &str) -> Result<Value, (u16, String)> {
    let url = format!("{}/api/v1/{path}{query}", base.trim_end_matches('/'));
    match ureq::AgentBuilder::new().timeout(Duration::from_secs(30)).build().get(&url).set("X-API-Key", key).call() {
        Ok(r) => r.into_string().map_err(|e| e.to_string()).and_then(|b| serde_json::from_str(&b).map_err(|e| e.to_string())).map_err(|e| (0, format!("resposta inválida de {url}: {e}"))),
        Err(ureq::Error::Status(c, _)) => Err((c, format!("{url} respondeu HTTP {c}"))),
        Err(e) => Err((0, format!("não foi possível acessar {url}: {e}"))),
    }
}

/// Percorre a paginação por cursor do Plane (`next_cursor`/`next_page_results`); aceita também lista simples.
fn get_all(base: &str, key: &str, path: &str) -> Result<Vec<Value>, (u16, String)> {
    let (mut out, mut cursor) = (Vec::new(), String::new());
    for _ in 0..1000 {
        let q = if cursor.is_empty() { "?per_page=100".to_string() } else { format!("?per_page=100&cursor={cursor}") };
        let v = get(base, key, path, &q)?;
        if let Some(a) = v.as_array() {
            out.extend(a.iter().cloned());
            break;
        }
        out.extend(v["results"].as_array().cloned().unwrap_or_default());
        match (v["next_page_results"].as_bool(), v["next_cursor"].as_str()) {
            (Some(true), Some(c)) if !c.is_empty() => cursor = c.replace(':', "%3A"),
            _ => break,
        }
    }
    Ok(out)
}

fn s(v: &Value, k: &str) -> String {
    v[k].as_str().unwrap_or_default().to_string()
}

pub fn import_from_plane(db: &Db, base: &str, slug: &str, key: &str, progress: &dyn Fn(&str)) -> Result<Summary, String> {
    let (slug, key) = (slug.trim(), key.trim());
    if !(base.starts_with("http://") || base.starts_with("https://")) || slug.is_empty() || key.is_empty() {
        return Err("Informe a URL (http://...), o slug do workspace e a API key do Plane.".into());
    }
    let mut sum = Summary::default();
    let projects = get_all(base, key, &format!("workspaces/{slug}/projects/")).map_err(|e| match e.0 {
        401 | 403 => "Plane recusou a API key (401/403). Gere uma em Perfil → Tokens de API.".to_string(),
        404 => format!("Workspace '{slug}' não encontrado no Plane."),
        _ => e.1,
    })?;
    let existing = db.list_projects(true).map_err(|e| e.to_string())?;

    for pj in projects {
        let (pname, ident) = (s(&pj, "name"), s(&pj, "identifier").to_uppercase());
        progress(&format!("Projeto {pname}..."));
        let proj = match existing.iter().find(|p| p.identifier == ident) {
            Some(p) => p.clone(),
            None => match db.create_project(&pname, &ident, &s(&pj, "description"), "") {
                Ok(p) => p,
                Err(e) => { sum.warnings.push(format!("projeto {pname}: {e}")); continue; }
            },
        };
        sum.projects += 1;
        let base_path = format!("workspaces/{slug}/projects/{}", s(&pj, "id"));

        // Estados: por nome; senão o 1º estado do mesmo grupo ainda não usado; senão cria.
        let mut state_map: HashMap<String, String> = HashMap::new();
        let mut claimed: Vec<String> = Vec::new();
        for st in get_all(base, key, &format!("{base_path}/states/")).map_err(|e| e.1)? {
            let ours = db.list_states(&proj.id).map_err(|e| e.to_string())?;
            let name = s(&st, "name");
            let found = ours
                .iter()
                .find(|o| o.name.eq_ignore_ascii_case(&name))
                .or_else(|| ours.iter().find(|o| o.group == s(&st, "group") && !claimed.contains(&o.id)));
            let id = match found {
                Some(o) => o.id.clone(),
                None => db.create_state(&proj.id, &name, &s(&st, "color"), &s(&st, "group"), false).map_err(|e| e)?.id,
            };
            claimed.push(id.clone());
            state_map.insert(s(&st, "id"), id);
        }
        // Etiquetas: por nome; senão cria.
        let mut label_map: HashMap<String, String> = HashMap::new();
        for lb in get_all(base, key, &format!("{base_path}/labels/")).map_err(|e| e.1)? {
            let name = s(&lb, "name");
            let ours = db.list_labels(&proj.id).map_err(|e| e.to_string())?;
            let id = match ours.iter().find(|o| o.name.eq_ignore_ascii_case(&name)) {
                Some(o) => o.id.clone(),
                None => db.create_label(&proj.id, &name, &s(&lb, "color"), "", None)?.id,
            };
            label_map.insert(s(&lb, "id"), id);
        }

        // Itens: "work-items" (Plane atual) com fallback para "issues" (versões antigas).
        let (mut items_path, mut issues) = ("work-items", get_all(base, key, &format!("{base_path}/work-items/")));
        if matches!(issues, Err((404, _))) {
            items_path = "issues";
            issues = get_all(base, key, &format!("{base_path}/issues/"));
        }
        let mut issues = issues.map_err(|e| e.1)?;
        issues.sort_by_key(|i| i["sequence_id"].as_i64().unwrap_or(0));

        let mut by_name: HashMap<String, String> = db
            .list_issues(&IssueFilter { project_id: Some(proj.id.clone()), ..Default::default() })?
            .into_iter()
            .map(|i| (i.name.trim().to_lowercase(), i.id))
            .collect();
        let mut issue_map: HashMap<String, String> = HashMap::new();
        let mut parents: Vec<(String, String)> = Vec::new(); // (id novo, id Plane do pai)
        for (n, it) in issues.iter().enumerate() {
            progress(&format!("{pname}: item {}/{}", n + 1, issues.len()));
            let name = s(it, "name");
            if let Some(existing_id) = by_name.get(&name.trim().to_lowercase()) {
                issue_map.insert(s(it, "id"), existing_id.clone());
                sum.skipped += 1;
                continue;
            }
            let opt = |k: &str| Some(s(it, k)).filter(|v| !v.is_empty());
            let labels: Vec<String> = it["labels"].as_array().into_iter().flatten().filter_map(|l| l.as_str().and_then(|l| label_map.get(l)).cloned()).collect();
            let created = db.create_issue(CreateIssueInput {
                project_id: proj.id.clone(),
                name: name.clone(),
                description_html: opt("description_html"),
                state: it["state"].as_str().and_then(|st| state_map.get(st)).cloned(),
                priority: opt("priority"),
                start_date: opt("start_date"),
                target_date: opt("target_date"),
                labels: Some(labels),
                ..Default::default()
            });
            let new = match created {
                Ok(i) => i,
                Err(e) => { sum.warnings.push(format!("{pname}: item '{name}': {e}")); continue; }
            };
            by_name.insert(name.trim().to_lowercase(), new.id.clone());
            issue_map.insert(s(it, "id"), new.id.clone());
            sum.issues += 1;
            if let Some(p) = it["parent"].as_str() {
                parents.push((new.id.clone(), p.to_string()));
            }
            // Comentários e links (falha aqui não derruba o item).
            let ipath = format!("{base_path}/{items_path}/{}", s(it, "id"));
            match get_all(base, key, &format!("{ipath}/comments/")) {
                Ok(cs) => for c in cs {
                    let html = s(&c, "comment_html");
                    if !html.trim().is_empty() && db.create_comment(&new.id, &html).is_ok() { sum.comments += 1; }
                },
                Err(e) => sum.warnings.push(format!("{pname}: comentários de '{name}': {}", e.1)),
            }
            if let Ok(ls) = get_all(base, key, &format!("{ipath}/links/")) {
                for l in ls {
                    let _ = db.create_link(&new.id, &s(&l, "title"), &s(&l, "url"));
                }
            }
        }
        for (child, plane_parent) in parents {
            if let Some(pid) = issue_map.get(&plane_parent) {
                let _ = db.update_issue(&child, UpdateIssueInput { parent: Some(Some(pid.clone())), ..Default::default() });
            }
        }
    }
    Ok(sum)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// Servidor que imita o formato da API v1 do Plane (paginação por cursor, "work-items", X-API-Key).
    fn fake_plane() -> String {
        let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
        let base = format!("http://127.0.0.1:{}", server.server_addr().to_ip().unwrap().port());
        std::thread::spawn(move || {
            for req in server.incoming_requests() {
                let url = req.url().to_string();
                let authed = req.headers().iter().any(|h| h.field.equiv("X-API-Key") && h.value.as_str() == "k");
                let page = |items: Vec<Value>| json!({ "results": items, "next_page_results": false, "next_cursor": "" });
                let (code, body) = if !authed {
                    (401, json!({}))
                } else if url.contains("/projects/p1/work-items/i1/comments/") {
                    (200, page(vec![json!({ "comment_html": "<p>olá</p>" })]))
                } else if url.contains("/projects/p1/work-items/") && url.contains("/links/") {
                    (200, page(vec![]))
                } else if url.contains("/projects/p1/work-items/") && url.contains("cursor=c2") {
                    (200, page(vec![json!({ "id": "i1", "sequence_id": 1, "name": "Pai", "state": "s2", "priority": "high", "labels": ["l1"], "description_html": "<p>d</p>", "target_date": "2026-12-31" })]))
                } else if url.contains("/projects/p1/work-items/") {
                    // página 1 (sequence 2) aponta para a página 2 → filho vem antes do pai na ordem de chegada
                    (200, json!({ "results": [{ "id": "i2", "sequence_id": 2, "name": "Filho", "state": "s1", "parent": "i1", "labels": [] }], "next_page_results": true, "next_cursor": "c2" }))
                } else if url.contains("/projects/p1/states/") {
                    (200, page(vec![json!({ "id": "s1", "name": "Todo", "group": "unstarted", "color": "#fff" }), json!({ "id": "s2", "name": "Revisão", "group": "started", "color": "#000" })]))
                } else if url.contains("/projects/p1/labels/") {
                    (200, page(vec![json!({ "id": "l1", "name": "bug", "color": "#f00" })]))
                } else if url.contains("/workspaces/ws/projects/") {
                    (200, page(vec![json!({ "id": "p1", "name": "Site", "identifier": "SITE", "description": "x" })]))
                } else {
                    (404, json!({}))
                };
                let _ = req.respond(tiny_http::Response::from_string(body.to_string()).with_status_code(code));
            }
        });
        base
    }

    #[test]
    fn imports_projects_issues_parents_comments_and_is_idempotent() {
        let base = fake_plane();
        let db = Db::open_in_memory().unwrap();
        let sum = import_from_plane(&db, &base, "ws", "k", &|_| {}).unwrap();
        assert_eq!((sum.projects, sum.issues, sum.comments), (1, 2, 1), "{:?}", sum.warnings);
        let proj = db.list_projects(true).unwrap().into_iter().find(|p| p.identifier == "SITE").unwrap();
        let issues = db.list_issues(&IssueFilter { project_id: Some(proj.id), ..Default::default() }).unwrap();
        let pai = issues.iter().find(|i| i.name == "Pai").unwrap();
        let filho = issues.iter().find(|i| i.name == "Filho").unwrap();
        assert_eq!(pai.key, "SITE-1", "ordem de sequence_id");
        assert_eq!(filho.parent.as_deref(), Some(pai.id.as_str()));
        assert_eq!((pai.priority.as_str(), pai.state_name.as_str(), pai.label_names.clone()), ("high", "Em Andamento", vec!["bug".to_string()]));
        assert_eq!(pai.target_date.as_deref(), Some("2026-12-31"));
        assert_eq!(filho.state_name, "A Fazer", "Todo (unstarted) reaproveita o estado padrão do grupo");
        let again = import_from_plane(&db, &base, "ws", "k", &|_| {}).unwrap();
        assert_eq!((again.issues, again.skipped), (0, 2));
        assert!(import_from_plane(&db, &base, "ws", "errada", &|_| {}).unwrap_err().contains("API key"));
    }
}
