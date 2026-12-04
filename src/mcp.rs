use crate::db::{CreateIssueInput, Db, IssueFilter, UpdateIssueInput};
use serde_json::{json, Value};
use std::io::{self, BufRead, Write};

pub struct McpOutcome {
    pub response: Option<Value>,
    pub mutated: bool,
}

pub fn run_stdio(db: &Db) -> io::Result<()> {
    let stdin = io::stdin();
    let mut stdout = io::stdout();
    for line in stdin.lock().lines() {
        let line = line?;
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let outcome = handle_mcp_raw(db, trimmed);
        if let Some(resp) = outcome.response {
            let s = serde_json::to_string(&resp).unwrap_or_default();
            writeln!(stdout, "{s}")?;
            stdout.flush()?;
        }
    }
    Ok(())
}

pub fn handle_mcp_raw(db: &Db, body: &str) -> McpOutcome {
    let req: Value = match serde_json::from_str(body) {
        Ok(v) => v,
        Err(e) => {
            return McpOutcome {
                response: Some(json!({
                    "jsonrpc": "2.0",
                    "id": Value::Null,
                    "error": { "code": -32700, "message": format!("JSON inválido: {e}") }
                })),
                mutated: false,
            };
        }
    };
    handle_mcp_value(db, &req)
}

pub fn handle_mcp_value(db: &Db, req: &Value) -> McpOutcome {
    let id = req.get("id").cloned();
    let method = req.get("method").and_then(Value::as_str).unwrap_or("");

    // Notificações JSON-RPC sem `id` não retornam envelope
    if id.is_none() || method.starts_with("notifications/") {
        return McpOutcome {
            response: None,
            mutated: false,
        };
    }
    let id = id.unwrap_or(Value::Null);

    match method {
        "initialize" => {
            let client_ver = req
                .pointer("/params/protocolVersion")
                .and_then(Value::as_str)
                .unwrap_or("2024-11-05");
            McpOutcome {
                response: Some(json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "result": {
                        "protocolVersion": client_ver,
                        "capabilities": { "tools": { "listChanged": false } },
                        "serverInfo": {
                            "name": "nexo-mcp",
                            "version": env!("CARGO_PKG_VERSION")
                        },
                        "instructions": "Nexo MCP Server. Use resource-action tools (project, workitem, state, label, page, workitem_comment, workitem_activity, workitem_link, workspace, member, get_pql_reference) or legacy Plane tool names."
                    }
                })),
                mutated: false,
            }
        }
        "ping" => McpOutcome {
            response: Some(json!({ "jsonrpc": "2.0", "id": id, "result": {} })),
            mutated: false,
        },
        "tools/list" => McpOutcome {
            response: Some(json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": { "tools": tool_definitions() }
            })),
            mutated: false,
        },
        "tools/call" => {
            let params = req.get("params").cloned().unwrap_or_else(|| json!({}));
            let raw_name = params.get("name").and_then(Value::as_str).unwrap_or("");
            let raw_args = params.get("arguments").cloned().unwrap_or_else(|| json!({}));
            let (res, mutated) = dispatch_tool(db, raw_name, raw_args);
            let payload = match res {
                Ok(val) => {
                    let text = if let Some(s) = val.as_str() {
                        s.to_string()
                    } else {
                        serde_json::to_string_pretty(&val).unwrap_or_default()
                    };
                    json!({
                        "content": [{ "type": "text", "text": text }],
                        "isError": false
                    })
                }
                Err(err_msg) => json!({
                    "content": [{ "type": "text", "text": err_msg }],
                    "isError": true
                }),
            };
            McpOutcome {
                response: Some(json!({ "jsonrpc": "2.0", "id": id, "result": payload })),
                mutated,
            }
        }
        other => McpOutcome {
            response: Some(json!({
                "jsonrpc": "2.0",
                "id": id,
                "error": { "code": -32601, "message": format!("Método MCP não suportado: {other}") }
            })),
            mutated: false,
        },
    }
}

fn resolve_legacy_alias(name: &str) -> (&str, Option<&'static str>) {
    match name {
        "get_me" => ("member", Some("me")),
        "get_workspace_members" => ("member", Some("list_workspace")),
        "list_projects" => ("project", Some("list")),
        "retrieve_project" => ("project", Some("retrieve")),
        "create_project" => ("project", Some("create")),
        "update_project" => ("project", Some("update")),
        "delete_project" => ("project", Some("delete")),
        "list_states" => ("state", Some("list")),
        "retrieve_state" => ("state", Some("retrieve")),
        "create_state" => ("state", Some("create")),
        "update_state" => ("state", Some("update")),
        "delete_state" => ("state", Some("delete")),
        "list_labels" => ("label", Some("list")),
        "create_label" => ("label", Some("create")),
        "update_label" => ("label", Some("update")),
        "delete_label" => ("label", Some("delete")),
        "list_work_items" => ("workitem", Some("list")),
        "list_archived_work_items" => ("workitem", Some("list_archived")),
        "retrieve_work_item" => ("workitem", Some("retrieve")),
        "retrieve_work_item_by_identifier" => ("workitem", Some("retrieve_by_identifier")),
        "search_work_items" => ("workitem", Some("search")),
        "count_work_items" => ("workitem", Some("count")),
        "create_work_item" => ("workitem", Some("create")),
        "update_work_item" => ("workitem", Some("update")),
        "delete_work_item" => ("workitem", Some("delete")),
        "manage_work_item_archive" => ("workitem", Some("archive")),
        "manage_work_item_label" => ("workitem", Some("manage_label")),
        "list_work_item_comments" => ("workitem_comment", Some("list")),
        "create_work_item_comment" => ("workitem_comment", Some("create")),
        "update_work_item_comment" => ("workitem_comment", Some("update")),
        "delete_work_item_comment" => ("workitem_comment", Some("delete")),
        "list_work_item_activities" => ("workitem_activity", Some("list")),
        "list_work_item_links" => ("workitem_link", Some("list")),
        "create_work_item_link" => ("workitem_link", Some("create")),
        "delete_work_item_link" => ("workitem_link", Some("delete")),
        "list_pages" => ("page", Some("list")),
        "retrieve_page" => ("page", Some("retrieve")),
        "create_page" => ("page", Some("create")),
        "list_cycles" => ("cycle", Some("list")),
        "retrieve_cycle" => ("cycle", Some("retrieve")),
        "create_cycle" => ("cycle", Some("create")),
        "update_cycle" => ("cycle", Some("update")),
        "delete_cycle" => ("cycle", Some("delete")),
        "list_cycle_work_items" => ("cycle", Some("list_workitems")),
        "add_work_items_to_cycle" | "remove_work_item_from_cycle" => ("cycle", Some("manage_workitems")),
        "transfer_cycle_work_items" => ("cycle", Some("transfer_workitems")),
        "archive_cycle" => ("cycle", Some("archive")),
        "unarchive_cycle" => ("cycle", Some("unarchive")),
        "list_modules" => ("module", Some("list")),
        "retrieve_module" => ("module", Some("retrieve")),
        "create_module" => ("module", Some("create")),
        "update_module" => ("module", Some("update")),
        "delete_module" => ("module", Some("delete")),
        "list_module_work_items" => ("module", Some("list_workitems")),
        "add_work_items_to_module" | "remove_work_item_from_module" => ("module", Some("manage_workitems")),
        "archive_module" => ("module", Some("archive")),
        "unarchive_module" => ("module", Some("unarchive")),
        "list_work_item_relations" => ("workitem_relation", Some("list")),
        "create_work_item_relation" => ("workitem_relation", Some("create")),
        "remove_work_item_relation" | "delete_work_item_relation" => ("workitem_relation", Some("delete")),
        "get_project_estimate" => ("project_estimate", Some("retrieve")),
        "create_project_estimate" => ("project_estimate", Some("create")),
        "update_project_estimate" => ("project_estimate", Some("update")),
        "delete_project_estimate" => ("project_estimate", Some("delete")),
        "list_project_estimate_points" => ("project_estimate", Some("list_points")),
        other => (other, None),
    }
}

fn str_arg(args: &Value, keys: &[&str]) -> Option<String> {
    for k in keys {
        if let Some(v) = args.get(*k) {
            if let Some(s) = v.as_str() {
                let t = s.trim();
                if !t.is_empty() {
                    return Some(t.to_string());
                }
            }
        }
    }
    None
}

fn bool_arg(args: &Value, key: &str) -> Option<bool> {
    match args.get(key) {
        Some(Value::Bool(b)) => Some(*b),
        Some(Value::String(s)) => match s.trim().to_ascii_lowercase().as_str() {
            "true" | "1" => Some(true),
            "false" | "0" => Some(false),
            _ => None,
        },
        _ => None,
    }
}

fn list_str_arg(args: &Value, key: &str) -> Option<Vec<String>> {
    match args.get(key) {
        Some(Value::Array(arr)) => Some(
            arr.iter()
                .filter_map(|v| v.as_str().map(|s| s.trim().to_string()))
                .filter(|s| !s.is_empty())
                .collect(),
        ),
        Some(Value::String(s)) => {
            let t = s.trim();
            if t.starts_with('[') {
                serde_json::from_str::<Vec<String>>(t).ok()
            } else if !t.is_empty() {
                Some(t.split(',').map(|p| p.trim().to_string()).filter(|p| !p.is_empty()).collect())
            } else {
                None
            }
        }
        _ => None,
    }
}

fn dispatch_tool(db: &Db, raw_name: &str, args: Value) -> (Result<Value, String>, bool) {
    let (resource, implied_action) = resolve_legacy_alias(raw_name);
    if resource == "get_pql_reference" {
        return (Ok(json!({ "syntax": PQL_REFERENCE })), false);
    }
    let action_owned = implied_action
        .map(str::to_string)
        .or_else(|| str_arg(&args, &["action"]))
        .unwrap_or_default();
    let action = action_owned.as_str();

    match resource {
        "workspace" => match action {
            "retrieve" => (Ok(json!(db.get_workspace())), false),
            "get_features" => (
                Ok(json!({ "pages": true, "views": true, "local_mode": true })),
                false,
            ),
            _ => (Err("Ações válidas para 'workspace': retrieve, get_features".into()), false),
        },
        "member" => match action {
            "me" => (Ok(json!(db.get_me())), false),
            "list_workspace" | "list_project" => (Ok(json!({ "results": [db.get_me()] })), false),
            _ => (Err("Ações válidas para 'member': me, list_workspace, list_project".into()), false),
        },
        "project" => match action {
            "list" => {
                let items = db.list_projects(false).map_err(|e| e.to_string());
                (items.map(|v| json!({ "count": v.len(), "results": v })), false)
            }
            "retrieve" => {
                let Some(pid) = str_arg(&args, &["project_id", "id"]) else {
                    return (Err("Parâmetro obrigatório ausente: project_id".into()), false);
                };
                (db.get_project(&pid).map(|p| json!(p)), false)
            }
            "create" => {
                let Some(name) = str_arg(&args, &["name"]) else {
                    return (Err("Parâmetro obrigatório ausente: name".into()), false);
                };
                let Some(ident) = str_arg(&args, &["identifier"]) else {
                    return (Err("Parâmetro obrigatório ausente: identifier".into()), false);
                };
                let desc = str_arg(&args, &["description", "description_html"]).unwrap_or_default();
                let emoji = str_arg(&args, &["emoji"]).unwrap_or_else(|| "🚀".into());
                let res = db.create_project(&name, &ident, &desc, &emoji).map(|p| json!(p));
                let ok = res.is_ok();
                (res, ok)
            }
            "update" | "archive" | "unarchive" => {
                let Some(pid) = str_arg(&args, &["project_id", "id"]) else {
                    return (Err("Parâmetro obrigatório ausente: project_id".into()), false);
                };
                let arch = match action {
                    "archive" => Some(true),
                    "unarchive" => Some(false),
                    _ => bool_arg(&args, "archived"),
                };
                let res = db
                    .update_project(
                        &pid,
                        str_arg(&args, &["name"]).as_deref(),
                        str_arg(&args, &["description"]).as_deref(),
                        str_arg(&args, &["emoji"]).as_deref(),
                        arch,
                    )
                    .map(|p| json!(p));
                let ok = res.is_ok();
                (res, ok)
            }
            "delete" => {
                let Some(pid) = str_arg(&args, &["project_id", "id"]) else {
                    return (Err("Parâmetro obrigatório ausente: project_id".into()), false);
                };
                let res = db.delete_project(&pid).map(|_| json!({ "deleted": true }));
                let ok = res.is_ok();
                (res, ok)
            }
            _ => (
                Err("Ações válidas para 'project': list, retrieve, create, update, archive, unarchive, delete".into()),
                false,
            ),
        },
        "state" => match action {
            "list" => {
                let Some(pid) = str_arg(&args, &["project_id"]) else {
                    return (Err("Parâmetro obrigatório ausente: project_id".into()), false);
                };
                let res = db
                    .list_states(&pid)
                    .map(|v| json!({ "count": v.len(), "results": v }))
                    .map_err(|e| e.to_string());
                (res, false)
            }
            "retrieve" => {
                let Some(sid) = str_arg(&args, &["state_id", "id"]) else {
                    return (Err("Parâmetro obrigatório ausente: state_id".into()), false);
                };
                let pid = str_arg(&args, &["project_id"]).unwrap_or_default();
                let res = db
                    .list_states(&pid)
                    .map_err(|e| e.to_string())
                    .and_then(|v| v.into_iter().find(|s| s.id == sid).map(|s| json!(s)).ok_or_else(|| "Estado não encontrado".into()));
                (res, false)
            }
            "create" => {
                let Some(pid) = str_arg(&args, &["project_id"]) else {
                    return (Err("Parâmetro obrigatório ausente: project_id".into()), false);
                };
                let Some(name) = str_arg(&args, &["name"]) else {
                    return (Err("Parâmetro obrigatório ausente: name".into()), false);
                };
                let color = str_arg(&args, &["color"]).unwrap_or_else(|| "#3F76FF".into());
                let group = str_arg(&args, &["group"]).unwrap_or_else(|| "unstarted".into());
                let is_def = bool_arg(&args, "default").unwrap_or(false);
                let res = db.create_state(&pid, &name, &color, &group, is_def).map(|s| json!(s));
                let ok = res.is_ok();
                (res, ok)
            }
            "update" => {
                let Some(sid) = str_arg(&args, &["state_id", "id"]) else {
                    return (Err("Parâmetro obrigatório ausente: state_id".into()), false);
                };
                let res = db
                    .update_state(
                        &sid,
                        str_arg(&args, &["name"]).as_deref(),
                        str_arg(&args, &["color"]).as_deref(),
                        str_arg(&args, &["group"]).as_deref(),
                        bool_arg(&args, "default"),
                    )
                    .map(|s| json!(s));
                let ok = res.is_ok();
                (res, ok)
            }
            "delete" => {
                let Some(sid) = str_arg(&args, &["state_id", "id"]) else {
                    return (Err("Parâmetro obrigatório ausente: state_id".into()), false);
                };
                let res = db.delete_state(&sid).map(|_| json!({ "deleted": true }));
                let ok = res.is_ok();
                (res, ok)
            }
            _ => (Err("Ações válidas para 'state': list, retrieve, create, update, delete".into()), false),
        },
        "label" => match action {
            "list" => {
                let Some(pid) = str_arg(&args, &["project_id"]) else {
                    return (Err("Parâmetro obrigatório ausente: project_id".into()), false);
                };
                let res = db
                    .list_labels(&pid)
                    .map(|v| json!({ "count": v.len(), "results": v }))
                    .map_err(|e| e.to_string());
                (res, false)
            }
            "create" => {
                let Some(pid) = str_arg(&args, &["project_id"]) else {
                    return (Err("Parâmetro obrigatório ausente: project_id".into()), false);
                };
                let Some(name) = str_arg(&args, &["name"]) else {
                    return (Err("Parâmetro obrigatório ausente: name".into()), false);
                };
                let color = str_arg(&args, &["color"]).unwrap_or_else(|| "#009FF5".into());
                let desc = str_arg(&args, &["description"]).unwrap_or_default();
                let parent = str_arg(&args, &["parent"]);
                let res = db
                    .create_label(&pid, &name, &color, &desc, parent.as_deref())
                    .map(|l| json!(l));
                let ok = res.is_ok();
                (res, ok)
            }
            "update" => {
                let Some(lid) = str_arg(&args, &["label_id", "id"]) else {
                    return (Err("Parâmetro obrigatório ausente: label_id".into()), false);
                };
                let res = db
                    .update_label(
                        &lid,
                        str_arg(&args, &["name"]).as_deref(),
                        str_arg(&args, &["color"]).as_deref(),
                        str_arg(&args, &["description"]).as_deref(),
                    )
                    .map(|l| json!(l));
                let ok = res.is_ok();
                (res, ok)
            }
            "delete" => {
                let Some(lid) = str_arg(&args, &["label_id", "id"]) else {
                    return (Err("Parâmetro obrigatório ausente: label_id".into()), false);
                };
                let res = db.delete_label(&lid).map(|_| json!({ "deleted": true }));
                let ok = res.is_ok();
                (res, ok)
            }
            _ => (Err("Ações válidas para 'label': list, create, update, delete".into()), false),
        },
        "workitem" => match action {
            "list" | "list_archived" => {
                let flt = IssueFilter {
                    project_id: str_arg(&args, &["project_id"]),
                    state_id: str_arg(&args, &["state"]),
                    priority: str_arg(&args, &["priority"]),
                    pql: str_arg(&args, &["pql"]),
                    cycle_id: str_arg(&args, &["cycle_id"]),
                    module_id: str_arg(&args, &["module_id"]),
                    only_archived: action == "list_archived",
                    order_by: str_arg(&args, &["order_by"]),
                    ..Default::default()
                };
                let res = db.list_issues(&flt).map(|v| json!({ "total_count": v.len(), "count": v.len(), "results": v }));
                (res, false)
            }
            "count" => {
                let flt = IssueFilter {
                    project_id: str_arg(&args, &["project_id"]),
                    pql: str_arg(&args, &["pql"]),
                    ..Default::default()
                };
                let res = db.list_issues(&flt).map(|v| json!({ "count": v.len() }));
                (res, false)
            }
            "search" => {
                let Some(q) = str_arg(&args, &["query", "search"]) else {
                    return (Err("Parâmetro obrigatório ausente: query".into()), false);
                };
                let flt = IssueFilter {
                    project_id: str_arg(&args, &["project_id"]),
                    search: Some(q),
                    ..Default::default()
                };
                let res = db.list_issues(&flt).map(|v| json!({ "count": v.len(), "issues": v }));
                (res, false)
            }
            "retrieve" => {
                let Some(wid) = str_arg(&args, &["workitem_id", "work_item_id", "issue_id", "id"]) else {
                    return (Err("Parâmetro obrigatório ausente: workitem_id".into()), false);
                };
                (db.get_issue(&wid).map(|i| json!(i)), false)
            }
            "retrieve_by_identifier" => {
                let Some(ident) = str_arg(&args, &["workitem_identifier", "identifier"]) else {
                    return (Err("Parâmetro obrigatório ausente: workitem_identifier (ex.: APP-1)".into()), false);
                };
                (db.get_issue_by_identifier(&ident).map(|i| json!(i)), false)
            }
            "create" => {
                let Some(pid) = str_arg(&args, &["project_id"]) else {
                    return (Err("Parâmetro obrigatório ausente: project_id".into()), false);
                };
                let Some(name) = str_arg(&args, &["name"]) else {
                    return (Err("Parâmetro obrigatório ausente: name".into()), false);
                };
                let desc = str_arg(&args, &["description_html", "description_stripped", "description"]);
                let res = db
                    .create_issue(CreateIssueInput {
                        project_id: pid,
                        name,
                        description_html: desc,
                        state: str_arg(&args, &["state"]),
                        priority: str_arg(&args, &["priority"]),
                        start_date: str_arg(&args, &["start_date"]),
                        target_date: str_arg(&args, &["target_date"]),
                        parent: str_arg(&args, &["parent"]),
                        labels: list_str_arg(&args, "labels"),
                        estimate_point: str_arg(&args, &["estimate_point"]),
                        cycle: str_arg(&args, &["cycle_id", "cycle"]),
                        modules: list_str_arg(&args, "module_ids").or_else(|| list_str_arg(&args, "modules")),
                    })
                    .map(|i| json!(i));
                let ok = res.is_ok();
                (res, ok)
            }
            "update" => {
                let Some(wid) = str_arg(&args, &["workitem_id", "work_item_id", "issue_id", "id"]) else {
                    return (Err("Parâmetro obrigatório ausente: workitem_id".into()), false);
                };
                let start_date = args.get("start_date").map(|v| v.as_str().map(str::to_string));
                let target_date = args.get("target_date").map(|v| v.as_str().map(str::to_string));
                let parent = args.get("parent").map(|v| v.as_str().map(str::to_string));
                let res = db
                    .update_issue(
                        &wid,
                        UpdateIssueInput {
                            name: str_arg(&args, &["name"]),
                            description_html: str_arg(&args, &["description_html", "description_stripped", "description"]),
                            state: str_arg(&args, &["state"]),
                            priority: str_arg(&args, &["priority"]),
                            start_date,
                            target_date,
                            parent,
                            sort_order: args.get("sort_order").and_then(Value::as_f64),
                            labels: list_str_arg(&args, "labels"),
                            archived: bool_arg(&args, "archive"),
                            estimate_point: args.get("estimate_point").map(|v| v.as_str().map(str::to_string)),
                            cycle: args.get("cycle_id").or_else(|| args.get("cycle")).map(|v| v.as_str().map(str::to_string)),
                            modules: list_str_arg(&args, "module_ids").or_else(|| list_str_arg(&args, "modules")),
                        },
                    )
                    .map(|i| json!(i));
                let ok = res.is_ok();
                (res, ok)
            }
            "archive" => {
                let Some(wid) = str_arg(&args, &["workitem_id", "work_item_id", "id"]) else {
                    return (Err("Parâmetro obrigatório ausente: workitem_id".into()), false);
                };
                let arch = bool_arg(&args, "archive").unwrap_or(true);
                let res = db
                    .update_issue(
                        &wid,
                        UpdateIssueInput {
                            archived: Some(arch),
                            ..Default::default()
                        },
                    )
                    .map(|i| json!(i));
                let ok = res.is_ok();
                (res, ok)
            }
            "manage_label" => {
                let Some(wid) = str_arg(&args, &["workitem_id", "work_item_id"]) else {
                    return (Err("Parâmetro obrigatório ausente: workitem_id".into()), false);
                };
                let Ok(cur) = db.get_issue(&wid) else {
                    return (Err("Item não encontrado".into()), false);
                };
                let mut set = cur.labels;
                if let Some(rems) = list_str_arg(&args, "remove_label_id") {
                    set.retain(|x| !rems.contains(x));
                }
                if let Some(adds) = list_str_arg(&args, "add_label_id") {
                    for a in adds {
                        if !set.contains(&a) {
                            set.push(a);
                        }
                    }
                }
                let res = db
                    .update_issue(
                        &wid,
                        UpdateIssueInput {
                            labels: Some(set),
                            ..Default::default()
                        },
                    )
                    .map(|i| json!(i));
                let ok = res.is_ok();
                (res, ok)
            }
            "delete" => {
                let Some(wid) = str_arg(&args, &["workitem_id", "work_item_id", "issue_id", "id"]) else {
                    return (Err("Parâmetro obrigatório ausente: workitem_id".into()), false);
                };
                let res = db.delete_issue(&wid).map(|_| json!({ "deleted": true }));
                let ok = res.is_ok();
                (res, ok)
            }
            _ => (
                Err("Ações válidas para 'workitem': list, list_archived, count, search, retrieve, retrieve_by_identifier, create, update, archive, manage_label, delete".into()),
                false,
            ),
        },
        "workitem_comment" => match action {
            "list" => {
                let Some(wid) = str_arg(&args, &["workitem_id", "work_item_id", "issue_id"]) else {
                    return (Err("Parâmetro obrigatório ausente: workitem_id".into()), false);
                };
                let res = db.list_comments(&wid).map(|v| json!(v)).map_err(|e| e.to_string());
                (res, false)
            }
            "create" => {
                let Some(wid) = str_arg(&args, &["workitem_id", "work_item_id", "issue_id"]) else {
                    return (Err("Parâmetro obrigatório ausente: workitem_id".into()), false);
                };
                let Some(html) = str_arg(&args, &["comment_html", "comment"]) else {
                    return (Err("Parâmetro obrigatório ausente: comment_html".into()), false);
                };
                let res = db.create_comment(&wid, &html).map(|c| json!(c));
                let ok = res.is_ok();
                (res, ok)
            }
            "update" => {
                let Some(cid) = str_arg(&args, &["comment_id", "id"]) else {
                    return (Err("Parâmetro obrigatório ausente: comment_id".into()), false);
                };
                let Some(html) = str_arg(&args, &["comment_html", "comment"]) else {
                    return (Err("Parâmetro obrigatório ausente: comment_html".into()), false);
                };
                let res = db.update_comment(&cid, &html).map(|c| json!(c));
                let ok = res.is_ok();
                (res, ok)
            }
            "delete" => {
                let Some(cid) = str_arg(&args, &["comment_id", "id"]) else {
                    return (Err("Parâmetro obrigatório ausente: comment_id".into()), false);
                };
                let res = db.delete_comment(&cid).map(|_| json!({ "deleted": true }));
                let ok = res.is_ok();
                (res, ok)
            }
            _ => (Err("Ações válidas para 'workitem_comment': list, create, update, delete".into()), false),
        },
        "workitem_activity" => match action {
            "list" => {
                let Some(wid) = str_arg(&args, &["workitem_id", "work_item_id", "issue_id"]) else {
                    return (Err("Parâmetro obrigatório ausente: workitem_id".into()), false);
                };
                let res = db
                    .list_activities(&wid)
                    .map(|v| json!({ "count": v.len(), "results": v }))
                    .map_err(|e| e.to_string());
                (res, false)
            }
            _ => (Err("Ações válidas para 'workitem_activity': list".into()), false),
        },
        "workitem_link" => match action {
            "list" => {
                let Some(wid) = str_arg(&args, &["workitem_id", "work_item_id", "issue_id"]) else {
                    return (Err("Parâmetro obrigatório ausente: workitem_id".into()), false);
                };
                let res = db.list_links(&wid).map(|v| json!(v)).map_err(|e| e.to_string());
                (res, false)
            }
            "create" => {
                let Some(wid) = str_arg(&args, &["workitem_id", "work_item_id", "issue_id"]) else {
                    return (Err("Parâmetro obrigatório ausente: workitem_id".into()), false);
                };
                let Some(url) = str_arg(&args, &["url"]) else {
                    return (Err("Parâmetro obrigatório ausente: url".into()), false);
                };
                let title = str_arg(&args, &["title"]).unwrap_or_default();
                let res = db.create_link(&wid, &title, &url).map(|l| json!(l));
                let ok = res.is_ok();
                (res, ok)
            }
            "delete" => {
                let Some(lid) = str_arg(&args, &["link_id", "id"]) else {
                    return (Err("Parâmetro obrigatório ausente: link_id".into()), false);
                };
                let res = db.delete_link(&lid).map(|_| json!({ "deleted": true }));
                let ok = res.is_ok();
                (res, ok)
            }
            _ => (Err("Ações válidas para 'workitem_link': list, create, delete".into()), false),
        },
        "cycle" | "module" | "workitem_relation" | "project_estimate" => match dispatch_planning(db, resource, action, &args) {
            Ok((v, mutated)) => (Ok(v), mutated),
            Err(e) => (Err(e), false),
        },
        "page" => match action {
            "list" => {
                let pid = str_arg(&args, &["project_id"]);
                let res = db
                    .list_pages(pid.as_deref(), false)
                    .map(|v| json!({ "count": v.len(), "results": v }))
                    .map_err(|e| e.to_string());
                (res, false)
            }
            "retrieve" => {
                let Some(pgid) = str_arg(&args, &["page_id", "id"]) else {
                    return (Err("Parâmetro obrigatório ausente: page_id".into()), false);
                };
                (db.get_page(&pgid).map(|p| json!(p)), false)
            }
            "create" => {
                let name = str_arg(&args, &["name"]).unwrap_or_else(|| "Página sem título".into());
                let body = str_arg(&args, &["description_html", "body"]).unwrap_or_default();
                let pid = str_arg(&args, &["project_id"]);
                let par = str_arg(&args, &["parent_id"]);
                let res = db
                    .create_page(pid.as_deref(), par.as_deref(), &name, &body)
                    .map(|p| json!(p));
                let ok = res.is_ok();
                (res, ok)
            }
            "update" => {
                let Some(pgid) = str_arg(&args, &["page_id", "id"]) else {
                    return (Err("Parâmetro obrigatório ausente: page_id".into()), false);
                };
                let res = db
                    .update_page(
                        &pgid,
                        str_arg(&args, &["name"]).as_deref(),
                        str_arg(&args, &["description_html", "body"]).as_deref(),
                    )
                    .map(|p| json!(p));
                let ok = res.is_ok();
                (res, ok)
            }
            "archive" => {
                let Some(pgid) = str_arg(&args, &["page_id", "id"]) else {
                    return (Err("Parâmetro obrigatório ausente: page_id".into()), false);
                };
                let arch = bool_arg(&args, "archive").unwrap_or(true);
                let res = db.set_page_archived(&pgid, arch).map(|p| json!(p));
                let ok = res.is_ok();
                (res, ok)
            }
            "delete" => {
                let Some(pgid) = str_arg(&args, &["page_id", "id"]) else {
                    return (Err("Parâmetro obrigatório ausente: page_id".into()), false);
                };
                let res = db.delete_page(&pgid).map(|_| json!({ "deleted": true }));
                let ok = res.is_ok();
                (res, ok)
            }
            _ => (Err("Ações válidas para 'page': list, retrieve, create, update, archive, delete".into()), false),
        },
        other => (Err(format!("Tool MCP desconhecida: '{other}'")), false),
    }
}

fn need(args: &Value, keys: &[&str]) -> Result<String, String> {
    str_arg(args, keys).ok_or_else(|| format!("Parâmetro obrigatório ausente: {}", keys[0]))
}

/// `null` limpa, ausente mantém.
fn opt_str(args: &Value, key: &str) -> Option<Option<String>> {
    args.get(key).map(|v| v.as_str().map(str::to_string))
}

/// Tools cycle, module, workitem_relation e project_estimate. Devolve (resultado, houve_mudança).
fn dispatch_planning(db: &Db, resource: &str, action: &str, args: &Value) -> Result<(Value, bool), String> {
    let list = |issues: Vec<crate::db::Issue>| json!({ "count": issues.len(), "results": issues });
    match (resource, action) {
        ("cycle", "list") => {
            let pid = need(args, &["project_id"])?;
            let archived = bool_arg(args, "archived").unwrap_or(false);
            let status = str_arg(args, &["status", "cycle_view"]);
            let v: Vec<_> = db
                .list_cycles(&pid, archived)?
                .into_iter()
                .filter(|c| !archived || c.archived_at.is_some())
                .filter(|c| status.as_deref().map_or(true, |s| s == "all" || s == c.status))
                .collect();
            Ok((json!({ "count": v.len(), "results": v }), false))
        }
        ("cycle", "retrieve") => Ok((json!(db.get_cycle(&need(args, &["cycle_id", "id"])?)?), false)),
        ("cycle", "create") => {
            let c = db.create_cycle(
                &need(args, &["project_id"])?,
                &need(args, &["name"])?,
                &str_arg(args, &["description"]).unwrap_or_default(),
                str_arg(args, &["start_date"]),
                str_arg(args, &["end_date"]),
            )?;
            Ok((json!(c), true))
        }
        ("cycle", "update") => {
            let c = db.update_cycle(
                &need(args, &["cycle_id", "id"])?,
                str_arg(args, &["name"]).as_deref(),
                str_arg(args, &["description"]).as_deref(),
                opt_str(args, "start_date"),
                opt_str(args, "end_date"),
            )?;
            Ok((json!(c), true))
        }
        ("cycle", "delete") => {
            db.delete_cycle(&need(args, &["cycle_id", "id"])?)?;
            Ok((json!({ "deleted": true }), true))
        }
        ("cycle", "archive") | ("cycle", "unarchive") => {
            let c = db.set_cycle_archived(&need(args, &["cycle_id", "id"])?, action == "archive")?;
            Ok((json!(c), true))
        }
        ("cycle", "list_workitems") => {
            let flt = IssueFilter {
                cycle_id: Some(need(args, &["cycle_id", "id"])?),
                pql: str_arg(args, &["pql"]),
                order_by: str_arg(args, &["order_by"]),
                ..Default::default()
            };
            Ok((list(db.list_issues(&flt)?), false))
        }
        ("cycle", "manage_workitems") => {
            let cid = need(args, &["cycle_id", "id"])?;
            let add = list_str_arg(args, "add_ids").or_else(|| list_str_arg(args, "issues")).unwrap_or_default();
            let remove = list_str_arg(args, "remove_ids").unwrap_or_default();
            for iid in &add {
                db.set_issue_cycle(iid, Some(&cid))?;
            }
            for iid in &remove {
                db.set_issue_cycle(iid, None)?;
            }
            Ok((json!({ "added": add.len(), "removed": remove.len() }), true))
        }
        ("cycle", "transfer_workitems") => {
            let n = db.transfer_cycle_issues(&need(args, &["cycle_id", "id"])?, &need(args, &["new_cycle_id"])?)?;
            Ok((json!({ "transferred": n }), n > 0))
        }
        ("cycle", "progress") => Ok((json!(db.cycle_burndown(&need(args, &["cycle_id", "id"])?)?), false)),
        ("cycle", _) => Err("Ações válidas para 'cycle': list, retrieve, create, update, delete, list_workitems, manage_workitems, transfer_workitems, progress, archive, unarchive".into()),

        ("module", "list") => {
            let pid = need(args, &["project_id"])?;
            let archived = bool_arg(args, "archived").unwrap_or(false);
            let v: Vec<_> = db
                .list_modules(&pid, archived)?
                .into_iter()
                .filter(|m| !archived || m.archived_at.is_some())
                .collect();
            Ok((json!({ "count": v.len(), "results": v }), false))
        }
        ("module", "retrieve") => Ok((json!(db.get_module(&need(args, &["module_id", "id"])?)?), false)),
        ("module", "create") => {
            let m = db.create_module(
                &need(args, &["project_id"])?,
                &need(args, &["name"])?,
                &str_arg(args, &["description"]).unwrap_or_default(),
                str_arg(args, &["status"]).as_deref(),
                str_arg(args, &["start_date"]),
                str_arg(args, &["target_date"]),
            )?;
            Ok((json!(m), true))
        }
        ("module", "update") => {
            let m = db.update_module(
                &need(args, &["module_id", "id"])?,
                str_arg(args, &["name"]).as_deref(),
                str_arg(args, &["description"]).as_deref(),
                str_arg(args, &["status"]).as_deref(),
                opt_str(args, "start_date"),
                opt_str(args, "target_date"),
            )?;
            Ok((json!(m), true))
        }
        ("module", "delete") => {
            db.delete_module(&need(args, &["module_id", "id"])?)?;
            Ok((json!({ "deleted": true }), true))
        }
        ("module", "archive") | ("module", "unarchive") => {
            let m = db.set_module_archived(&need(args, &["module_id", "id"])?, action == "archive")?;
            Ok((json!(m), true))
        }
        ("module", "list_workitems") => {
            let flt = IssueFilter {
                module_id: Some(need(args, &["module_id", "id"])?),
                pql: str_arg(args, &["pql"]),
                order_by: str_arg(args, &["order_by"]),
                ..Default::default()
            };
            Ok((list(db.list_issues(&flt)?), false))
        }
        ("module", "manage_workitems") => {
            let mid = need(args, &["module_id", "id"])?;
            let add = list_str_arg(args, "add_ids").or_else(|| list_str_arg(args, "issues")).unwrap_or_default();
            let remove = list_str_arg(args, "remove_ids").unwrap_or_default();
            for iid in &add {
                db.set_issue_module(iid, &mid, true)?;
            }
            for iid in &remove {
                db.set_issue_module(iid, &mid, false)?;
            }
            Ok((json!({ "added": add.len(), "removed": remove.len() }), true))
        }
        ("module", _) => Err("Ações válidas para 'module': list, retrieve, create, update, delete, list_workitems, manage_workitems, archive, unarchive".into()),

        ("workitem_relation", "list") => {
            Ok((json!(db.list_relations(&need(args, &["workitem_id", "work_item_id", "issue_id"])?)?), false))
        }
        ("workitem_relation", "create") => {
            let wid = need(args, &["workitem_id", "work_item_id", "issue_id"])?;
            let rtype = need(args, &["relation_type"])?;
            let targets = list_str_arg(args, "workitem_ids")
                .or_else(|| list_str_arg(args, "issues"))
                .or_else(|| str_arg(args, &["related_workitem_id", "related_issue"]).map(|s| vec![s]))
                .ok_or("Parâmetro obrigatório ausente: workitem_ids")?;
            let mut created = Vec::new();
            for t in targets {
                created.push(db.create_relation(&wid, &t, &rtype)?);
            }
            Ok((json!(created), true))
        }
        ("workitem_relation", "delete") => {
            db.delete_relation(
                &need(args, &["workitem_id", "work_item_id", "issue_id"])?,
                &need(args, &["related_workitem_id", "related_issue"])?,
            )?;
            Ok((json!({ "deleted": true }), true))
        }
        ("workitem_relation", _) => Err("Ações válidas para 'workitem_relation': list, create, delete".into()),

        ("project_estimate", "retrieve") | ("project_estimate", "list_points") => {
            let p = db.get_project(&need(args, &["project_id"])?)?;
            Ok((json!({ "type": p.estimate_system, "points": crate::db::estimate_values(&p.estimate_system) }), false))
        }
        ("project_estimate", "create") | ("project_estimate", "update") | ("project_estimate", "link") => {
            let system = need(args, &["type", "system"])?;
            let p = db.set_project_estimate_system(&need(args, &["project_id"])?, &system)?;
            Ok((json!({ "type": p.estimate_system, "points": crate::db::estimate_values(&p.estimate_system) }), true))
        }
        ("project_estimate", "delete") => {
            db.set_project_estimate_system(&need(args, &["project_id"])?, "none")?;
            Ok((json!({ "deleted": true }), true))
        }
        ("project_estimate", _) => Err(format!(
            "Ações válidas para 'project_estimate': retrieve, list_points, create, update, delete. Tipos: {}",
            crate::db::ESTIMATE_SYSTEMS.join(", ")
        )),
        _ => Err(format!("Tool MCP desconhecida: '{resource}'")),
    }
}

const PQL_REFERENCE: &str = "\
Nexo PQL Reference (AND, OR e parênteses; AND precede OR):
- Campos: priority ('urgent'|'high'|'medium'|'low'|'none'), stateGroup ('backlog'|'unstarted'|'started'|'completed'|'cancelled'), state (UUID), project (UUID), label (UUID), dueDate ('YYYY-MM-DD' ou today()), startDate, id ('APP-1'), title ~ 'texto', text ~ 'texto'
- Predicados: isOverdue(), hasNoLabel(), isTopLevel(), isSubWorkItem(), stateGroup IN openStates(), stateGroup IN closedStates(), stateGroup IN activeStates()
- Exemplos: priority = \"urgent\" AND stateGroup IN openStates()\n- (priority = \"urgent\" OR isOverdue()) AND hasNoLabel()";

fn tool_definitions() -> Value {
    json!([
        {
            "name": "workspace",
            "description": "Informações e recursos do workspace conectado. Actions: retrieve, get_features.",
            "inputSchema": {
                "type": "object",
                "properties": { "action": { "type": "string", "enum": ["retrieve", "get_features"] } },
                "required": ["action"]
            }
        },
        {
            "name": "member",
            "description": "Dados do usuário local e membros. Actions: me, list_workspace, list_project.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "action": { "type": "string", "enum": ["me", "list_workspace", "list_project"] },
                    "project_id": { "type": "string" }
                },
                "required": ["action"]
            }
        },
        {
            "name": "project",
            "description": "Gerencia projetos no workspace. Actions: list, retrieve, create, update, archive, unarchive, delete.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "action": { "type": "string", "enum": ["list", "retrieve", "create", "update", "archive", "unarchive", "delete"] },
                    "project_id": { "type": "string" },
                    "name": { "type": "string" },
                    "identifier": { "type": "string" },
                    "description": { "type": "string" },
                    "emoji": { "type": "string" }
                },
                "required": ["action"]
            }
        },
        {
            "name": "state",
            "description": "Estados de fluxo de um projeto. Actions: list, retrieve, create, update, delete.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "action": { "type": "string", "enum": ["list", "retrieve", "create", "update", "delete"] },
                    "project_id": { "type": "string" },
                    "state_id": { "type": "string" },
                    "name": { "type": "string" },
                    "color": { "type": "string" },
                    "group": { "type": "string", "enum": ["backlog", "unstarted", "started", "completed", "cancelled"] },
                    "default": { "type": "boolean" }
                },
                "required": ["action"]
            }
        },
        {
            "name": "label",
            "description": "Etiquetas (labels) de um projeto. Actions: list, create, update, delete.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "action": { "type": "string", "enum": ["list", "create", "update", "delete"] },
                    "project_id": { "type": "string" },
                    "label_id": { "type": "string" },
                    "name": { "type": "string" },
                    "color": { "type": "string" },
                    "description": { "type": "string" },
                    "parent": { "type": "string" }
                },
                "required": ["action"]
            }
        },
        {
            "name": "workitem",
            "description": "Itens de trabalho (issues/tarefas). Actions: list, list_archived, count, search, retrieve, retrieve_by_identifier, create, update, archive, manage_label, delete.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "action": { "type": "string", "enum": ["list", "list_archived", "count", "search", "retrieve", "retrieve_by_identifier", "create", "update", "archive", "manage_label", "delete"] },
                    "project_id": { "type": "string" },
                    "workitem_id": { "type": "string" },
                    "workitem_identifier": { "type": "string", "description": "Ex.: APP-1" },
                    "query": { "type": "string" },
                    "pql": { "type": "string" },
                    "name": { "type": "string" },
                    "description_html": { "type": "string" },
                    "state": { "type": "string" },
                    "priority": { "type": "string", "enum": ["urgent", "high", "medium", "low", "none"] },
                    "start_date": { "type": "string" },
                    "target_date": { "type": "string" },
                    "parent": { "type": "string" },
                    "labels": { "type": "array", "items": { "type": "string" } },
                    "estimate_point": { "type": ["string", "null"], "description": "Valor do sistema de estimativa do projeto (ex.: 5 ou M); null limpa" },
                    "cycle_id": { "type": ["string", "null"], "description": "Ciclo do item (no máximo um); null tira do ciclo. Em list, filtra pelo ciclo." },
                    "module_id": { "type": "string", "description": "Em list, filtra pelo módulo" },
                    "module_ids": { "type": "array", "items": { "type": "string" }, "description": "Conjunto completo de módulos do item" },
                    "add_label_id": { "type": "string" },
                    "remove_label_id": { "type": "string" },
                    "archive": { "type": "boolean" },
                    "order_by": { "type": "string" }
                },
                "required": ["action"]
            }
        },
        {
            "name": "workitem_comment",
            "description": "Comentários em um item de trabalho. Actions: list, create, update, delete.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "action": { "type": "string", "enum": ["list", "create", "update", "delete"] },
                    "project_id": { "type": "string" },
                    "workitem_id": { "type": "string" },
                    "comment_id": { "type": "string" },
                    "comment_html": { "type": "string" }
                },
                "required": ["action"]
            }
        },
        {
            "name": "workitem_activity",
            "description": "Histórico de alterações de um item de trabalho. Actions: list.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "action": { "type": "string", "enum": ["list"] },
                    "project_id": { "type": "string" },
                    "workitem_id": { "type": "string" }
                },
                "required": ["action"]
            }
        },
        {
            "name": "workitem_link",
            "description": "Links externos anexados a um item de trabalho. Actions: list, create, delete.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "action": { "type": "string", "enum": ["list", "create", "delete"] },
                    "project_id": { "type": "string" },
                    "workitem_id": { "type": "string" },
                    "link_id": { "type": "string" },
                    "title": { "type": "string" },
                    "url": { "type": "string" }
                },
                "required": ["action"]
            }
        },
        {
            "name": "page",
            "description": "Páginas (documentos Wiki) de projeto ou workspace. Actions: list, retrieve, create, update, archive, delete.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "action": { "type": "string", "enum": ["list", "retrieve", "create", "update", "archive", "delete"] },
                    "project_id": { "type": "string" },
                    "page_id": { "type": "string" },
                    "parent_id": { "type": "string" },
                    "name": { "type": "string" },
                    "description_html": { "type": "string" },
                    "archive": { "type": "boolean" }
                },
                "required": ["action"]
            }
        },
        {
            "name": "cycle",
            "description": "Ciclos (sprints) do projeto. Um item fica em no máximo um ciclo; ciclos não se sobrepõem. Actions: list, retrieve, create, update, delete, list_workitems, manage_workitems, transfer_workitems (só após o fim), progress (burndown), archive, unarchive.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "action": { "type": "string", "enum": ["list", "retrieve", "create", "update", "delete", "list_workitems", "manage_workitems", "transfer_workitems", "progress", "archive", "unarchive"] },
                    "project_id": { "type": "string" },
                    "cycle_id": { "type": "string" },
                    "new_cycle_id": { "type": "string" },
                    "name": { "type": "string" },
                    "description": { "type": "string" },
                    "start_date": { "type": ["string", "null"], "description": "YYYY-MM-DD" },
                    "end_date": { "type": ["string", "null"], "description": "YYYY-MM-DD" },
                    "status": { "type": "string", "enum": ["all", "current", "upcoming", "draft", "completed"] },
                    "archived": { "type": "boolean" },
                    "add_ids": { "type": "array", "items": { "type": "string" } },
                    "remove_ids": { "type": "array", "items": { "type": "string" } },
                    "pql": { "type": "string" },
                    "order_by": { "type": "string" }
                },
                "required": ["action"]
            }
        },
        {
            "name": "module",
            "description": "Módulos (agrupamentos de funcionalidade, N:N com itens). Actions: list, retrieve, create, update, delete, list_workitems, manage_workitems, archive, unarchive.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "action": { "type": "string", "enum": ["list", "retrieve", "create", "update", "delete", "list_workitems", "manage_workitems", "archive", "unarchive"] },
                    "project_id": { "type": "string" },
                    "module_id": { "type": "string" },
                    "name": { "type": "string" },
                    "description": { "type": "string" },
                    "status": { "type": "string", "enum": ["backlog", "planned", "in-progress", "paused", "completed", "cancelled"] },
                    "start_date": { "type": ["string", "null"] },
                    "target_date": { "type": ["string", "null"] },
                    "archived": { "type": "boolean" },
                    "add_ids": { "type": "array", "items": { "type": "string" } },
                    "remove_ids": { "type": "array", "items": { "type": "string" } },
                    "pql": { "type": "string" },
                    "order_by": { "type": "string" }
                },
                "required": ["action"]
            }
        },
        {
            "name": "workitem_relation",
            "description": "Relações entre itens (aparecem nos dois lados com o rótulo inverso). Actions: list, create, delete.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "action": { "type": "string", "enum": ["list", "create", "delete"] },
                    "project_id": { "type": "string" },
                    "workitem_id": { "type": "string" },
                    "workitem_ids": { "type": "array", "items": { "type": "string" } },
                    "related_workitem_id": { "type": "string" },
                    "relation_type": { "type": "string", "enum": ["blocked_by", "blocking", "relates_to", "duplicate", "start_before", "start_after", "finish_before", "finish_after", "implemented_by", "implements"] }
                },
                "required": ["action"]
            }
        },
        {
            "name": "project_estimate",
            "description": "Sistema de estimativa do projeto (pré-definido). Actions: retrieve, list_points, create/update (troca o sistema), delete.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "action": { "type": "string", "enum": ["retrieve", "list_points", "create", "update", "delete"] },
                    "project_id": { "type": "string" },
                    "type": { "type": "string", "enum": ["none", "fibonacci", "linear", "squares", "tshirt"] }
                },
                "required": ["action"]
            }
        },
        {
            "name": "get_pql_reference",
            "description": "Referência de sintaxe da Plane Query Language (PQL) suportada pelo filtro pql.",
            "inputSchema": { "type": "object", "properties": {} }
        }
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mcp_lifecycle_and_legacy_alias() {
        let db = Db::open_in_memory().unwrap();
        let init = handle_mcp_raw(&db, r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}"#);
        assert!(init.response.unwrap()["result"]["serverInfo"]["name"] == "nexo-mcp");

        // Legacy alias list_projects
        let list_p = handle_mcp_raw(
            &db,
            r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"list_projects","arguments":{}}}"#,
        );
        let resp = list_p.response.unwrap();
        assert_eq!(resp["result"]["isError"], false);

        // Create work item via modern resource-action tool
        let projs = db.list_projects(false).unwrap();
        let pid = &projs[0].id;
        let call = json!({
            "jsonrpc": "2.0",
            "id": 3,
            "method": "tools/call",
            "params": {
                "name": "workitem",
                "arguments": {
                    "action": "create",
                    "project_id": pid,
                    "name": "Criado via MCP",
                    "priority": "urgent"
                }
            }
        });
        let out = handle_mcp_value(&db, &call);
        assert!(out.mutated);
        assert_eq!(out.response.unwrap()["result"]["isError"], false);

        // Ciclo pelo alias legado + vínculo pelo workitem
        let (c, m) = dispatch_tool(&db, "create_cycle", json!({ "project_id": pid, "name": "Sprint 1" }));
        assert!(m);
        let cid = c.unwrap()["id"].as_str().unwrap().to_string();
        let wid = db.list_issues(&IssueFilter::default()).unwrap()[0].id.clone();
        let (r, _) = dispatch_tool(&db, "workitem", json!({ "action": "update", "workitem_id": wid, "cycle_id": cid }));
        assert_eq!(r.unwrap()["cycle_id"], cid);
        let (r, _) = dispatch_tool(&db, "cycle", json!({ "action": "list_workitems", "cycle_id": cid }));
        assert_eq!(r.unwrap()["count"], 1);
        let (r, _) = dispatch_tool(&db, "cycle", json!({ "action": "frobnicate" }));
        assert!(r.is_err());
    }
}
