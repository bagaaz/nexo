#![cfg_attr(all(target_os = "windows", not(debug_assertions)), windows_subsystem = "windows")]

use nexo::api::spawn_http_server;
use nexo::db::{
    estimate_values, iso_to_date_br, mask_date_br, mask_hex_color, mask_project_ident,
    parse_date_br_to_iso, priority_label_pt, relation_label_pt, suggest_project_ident,
    validate_hex_color, BurndownPoint, CreateIssueInput, Db, IssueFilter, UpdateIssueInput,
};
use nexo::mcp::run_stdio;
use slint::{Color, ComponentHandle, LogicalSize, Model, ModelRc, VecModel};
use std::cell::RefCell;
use std::collections::HashSet;
use std::rc::Rc;
use std::sync::Arc;

slint::include_modules!();

struct UiController {
    db: Db,
    collapsed_states: HashSet<String>,
    last_data_version: i64,
    last_win_size: (u32, u32),
    actual_port: u16,
    cal_offset: i32, // meses a partir do mês atual no layout Calendário
}

fn notify(ui: &AppWindow, msg: impl Into<slint::SharedString>, is_error: bool) {
    ui.set_toast_is_error(is_error);
    ui.set_toast_message(msg.into());
    ui.set_toast_ttl(if is_error { 7 } else { 5 });
}

fn parse_hex_color(hex: &str) -> Color {
    let s = hex.trim().trim_start_matches('#');
    if s.len() == 6 {
        if let (Ok(r), Ok(g), Ok(b)) = (
            u8::from_str_radix(&s[0..2], 16),
            u8::from_str_radix(&s[2..4], 16),
            u8::from_str_radix(&s[4..6], 16),
        ) {
            return Color::from_rgb_u8(r, g, b);
        }
    }
    Color::from_rgb_u8(0x3F, 0x76, 0xFF)
}

fn short_time(iso: &str) -> String {
    if iso.len() >= 16 {
        iso[0..16].replace('T', " ")
    } else {
        iso.to_string()
    }
}

fn build_mcp_json_snippet(port: u16, api_key: &str) -> String {
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()))
        .unwrap_or_else(|| std::path::PathBuf::from("."));
    #[cfg(target_os = "windows")]
    let mcp_bin = exe_dir.join("nexo-mcp.exe");
    #[cfg(not(target_os = "windows"))]
    let mcp_bin = exe_dir.join("nexo-mcp");

    let bin_escaped = mcp_bin.display().to_string().replace('\\', "\\\\");
    format!(
        "{{\n  \"mcpServers\": {{\n    \"nexo-stdio\": {{\n      \"command\": \"{bin_escaped}\"\n    }},\n    \"nexo-http\": {{\n      \"url\": \"http://127.0.0.1:{port}/mcp\",\n      \"headers\": {{ \"X-API-Key\": \"{api_key}\" }}\n    }}\n  }}\n}}"
    )
}

impl UiController {
    fn save_kv(&mut self, key: &str, val: &str) {
        let _ = self.db.set_kv(key, val);
        self.last_data_version = self.db.data_version();
    }

    fn restore_saved_ui_state(&mut self, ui: &AppWindow) {
        if let Some(scr) = self.db.get_kv("ui_screen") {
            if ["home", "issues", "cycles", "modules", "pages", "settings"].contains(&scr.as_str()) {
                ui.set_active_screen(scr.into());
            }
        }
        if let Some(lay) = self.db.get_kv("ui_layout") {
            if ["list", "kanban", "spreadsheet", "calendar"].contains(&lay.as_str()) {
                ui.set_layout_mode(lay.into());
            }
        }
        if let Some(pid) = self.db.get_kv("ui_project_id") {
            if !pid.is_empty() {
                ui.set_current_project_id(pid.into());
            }
        }
        if let Some(col) = self.db.get_kv("ui_sidebar_collapsed") {
            ui.set_sidebar_collapsed(col == "1");
        }
        if let Some(stab) = self.db.get_kv("ui_settings_tab") {
            if ["project", "mcp", "system"].contains(&stab.as_str()) {
                ui.set_settings_tab(stab.into());
            }
        }
        if let Some(pgid) = self.db.get_kv("ui_page_id") {
            if !pgid.is_empty() {
                ui.set_current_page_id(pgid.into());
            }
        }
        if let Some(arch) = self.db.get_kv("ui_show_archived") {
            ui.set_show_archived(arch == "1");
        }
        if let Some(prio) = self.db.get_kv("ui_filter_priority") {
            if !prio.is_empty() {
                ui.set_filter_priority_label(priority_label_pt(&prio).into());
                ui.set_filter_priority(prio.into());
            }
        }
        if let Some(sid) = self.db.get_kv("ui_filter_state_id") {
            ui.set_filter_state_id(sid.into());
        }
        if let Some(lid) = self.db.get_kv("ui_filter_label_id") {
            ui.set_filter_label_id(lid.into());
        }
        if let Some(csv) = self.db.get_kv("ui_collapsed_states") {
            self.collapsed_states = csv
                .split(',')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .collect();
        }
        if let (Some(w), Some(h)) = (
            self.db.get_kv("ui_win_w").and_then(|s| s.parse::<u32>().ok()),
            self.db.get_kv("ui_win_h").and_then(|s| s.parse::<u32>().ok()),
        ) {
            if (760..=3840).contains(&w) && (480..=2160).contains(&h) {
                self.last_win_size = (w, h);
                ui.window().set_size(LogicalSize::new(w as f32, h as f32));
            }
        }
    }

    fn refresh_all(&mut self, ui: &AppWindow) {
        self.last_data_version = self.db.data_version();
        let ws = self.db.get_workspace();
        let settings = self.db.get_settings();
        ui.set_workspace_name(ws.name.into());
        ui.set_dark_mode(settings.theme != "light");
        ui.set_api_key(settings.api_key.clone().into());
        ui.set_db_path(settings.db_path.into());
        ui.set_api_base_url(format!("http://127.0.0.1:{}/api/v1", self.actual_port).into());
        ui.set_mcp_http_url(format!("http://127.0.0.1:{}/mcp", self.actual_port).into());
        ui.set_mcp_json_config(build_mcp_json_snippet(self.actual_port, &settings.api_key).into());

        // KPIs globais
        let stats = self.db.dashboard_stats();
        ui.set_stat_total(stats.total_issues as i32);
        ui.set_stat_open(stats.open_issues as i32);
        ui.set_stat_started(stats.started_issues as i32);
        ui.set_stat_completed(stats.completed_issues as i32);
        ui.set_stat_overdue(stats.overdue_issues as i32);
        ui.set_stat_pages(stats.total_pages as i32);

        // Projetos
        let projects = self.db.list_projects(false).unwrap_or_default();
        let mut cur_pid = ui.get_current_project_id().to_string();
        if cur_pid.is_empty() || !projects.iter().any(|p| p.id == cur_pid) {
            cur_pid = projects.first().map(|p| p.id.clone()).unwrap_or_default();
            ui.set_current_project_id(cur_pid.clone().into());
        }
        if let Some(cp) = projects.iter().find(|p| p.id == cur_pid) {
            ui.set_current_project_name(cp.name.clone().into());
            ui.set_current_project_ident(cp.identifier.clone().into());
            ui.set_current_project_emoji(cp.emoji.clone().into());
            ui.set_current_project_desc(cp.description.clone().into());
        }

        let ui_projects: Vec<UiProject> = projects
            .iter()
            .map(|p| UiProject {
                id: p.id.clone().into(),
                name: p.name.clone().into(),
                identifier: p.identifier.clone().into(),
                emoji: p.emoji.clone().into(),
                description: p.description.clone().into(),
                open_count: p.open_issues as i32,
                total_count: p.total_issues as i32,
            })
            .collect();
        ui.set_projects(ModelRc::new(VecModel::from(ui_projects)));

        // Itens recentes para a tela Início
        let recent = self
            .db
            .list_issues(&IssueFilter {
                order_by: Some("-updated_at".into()),
                ..Default::default()
            })
            .unwrap_or_default();
        let ui_recent: Vec<UiIssue> = recent.iter().take(8).map(to_ui_issue).collect();
        ui.set_recent_issues(ModelRc::new(VecModel::from(ui_recent)));

        if !cur_pid.is_empty() {
            self.refresh_project_board(ui, &cur_pid);
        }
        self.refresh_pages(ui);
        if ui.get_peek_open() {
            let peek_id = ui.get_peek_id().to_string();
            if !peek_id.is_empty() {
                self.populate_peek(ui, &peek_id);
            }
        }
    }

    fn refresh_project_board(&self, ui: &AppWindow, project_id: &str) {
        let states = self.db.list_states(project_id).unwrap_or_default();
        let labels = self.db.list_labels(project_id).unwrap_or_default();

        let prio_flt = {
            let s = ui.get_filter_priority().to_string();
            if s.is_empty() {
                ui.set_filter_priority_label("".into());
                None
            } else {
                ui.set_filter_priority_label(priority_label_pt(&s).into());
                Some(s)
            }
        };
        let state_flt = {
            let s = ui.get_filter_state_id().to_string();
            if s.is_empty() {
                ui.set_filter_state_name("".into());
                None
            } else if let Some(found) = states.iter().find(|st| st.id == s) {
                ui.set_filter_state_name(found.name.clone().into());
                Some(s)
            } else {
                ui.set_filter_state_id("".into());
                ui.set_filter_state_name("".into());
                None
            }
        };
        let label_flt = {
            let s = ui.get_filter_label_id().to_string();
            if s.is_empty() {
                ui.set_filter_label_name("".into());
                None
            } else if let Some(found) = labels.iter().find(|lb| lb.id == s) {
                ui.set_filter_label_name(found.name.clone().into());
                Some(s)
            } else {
                ui.set_filter_label_id("".into());
                ui.set_filter_label_name("".into());
                None
            }
        };
        let cycles = self.db.list_cycles(project_id, false).unwrap_or_default();
        let modules = self.db.list_modules(project_id, false).unwrap_or_default();
        let cycle_flt = {
            let s = ui.get_filter_cycle_id().to_string();
            match cycles.iter().find(|c| !s.is_empty() && c.id == s) {
                Some(c) => {
                    ui.set_filter_cycle_name(c.name.clone().into());
                    Some(s)
                }
                None => {
                    ui.set_filter_cycle_id("".into());
                    ui.set_filter_cycle_name("".into());
                    None
                }
            }
        };
        let module_flt = {
            let s = ui.get_filter_module_id().to_string();
            match modules.iter().find(|m| !s.is_empty() && m.id == s) {
                Some(m) => {
                    ui.set_filter_module_name(m.name.clone().into());
                    Some(s)
                }
                None => {
                    ui.set_filter_module_id("".into());
                    ui.set_filter_module_name("".into());
                    None
                }
            }
        };
        self.refresh_planning(ui, project_id, &cycles, &modules);
        let search_flt = {
            let s = ui.get_search_query().to_string();
            if s.trim().is_empty() { None } else { Some(s) }
        };
        let issues = self
            .db
            .list_issues(&IssueFilter {
                project_id: Some(project_id.to_string()),
                state_id: state_flt.clone(),
                priority: prio_flt,
                label_id: label_flt,
                cycle_id: cycle_flt,
                module_id: module_flt,
                search: search_flt,
                include_archived: ui.get_show_archived(),
                ..Default::default()
            })
            .unwrap_or_default();

        let mut ui_states = Vec::with_capacity(states.len());
        let mut columns = Vec::with_capacity(states.len());

        for st in &states {
            let group_items: Vec<UiIssue> = issues
                .iter()
                .filter(|i| i.state == st.id)
                .map(to_ui_issue)
                .collect();
            let count = group_items.len() as i32;
            let col_color = parse_hex_color(&st.color);
            ui_states.push(UiState {
                id: st.id.clone().into(),
                name: st.name.clone().into(),
                group: st.group.clone().into(),
                color: col_color,
                color_hex: st.color.clone().into(),
                count,
                is_default: st.default,
            });
            if state_flt.as_deref().map(|sf| sf == st.id).unwrap_or(true) {
                columns.push(UiStateColumn {
                    state_id: st.id.clone().into(),
                    state_name: st.name.clone().into(),
                    state_group: st.group.clone().into(),
                    state_color: col_color,
                    count,
                    collapsed: self.collapsed_states.contains(&st.id),
                    items: ModelRc::new(VecModel::from(group_items)),
                });
            }
        }

        let ui_labels: Vec<UiLabel> = labels
            .iter()
            .map(|l| UiLabel {
                id: l.id.clone().into(),
                name: l.name.clone().into(),
                color: parse_hex_color(&l.color),
                color_hex: l.color.clone().into(),
                selected: false,
            })
            .collect();

        ui.set_project_states(ModelRc::new(VecModel::from(ui_states)));
        ui.set_project_labels(ModelRc::new(VecModel::from(ui_labels)));
        ui.set_state_columns(ModelRc::new(VecModel::from(columns)));

        let (title, days, undated) =
            build_calendar(&issues, self.cal_offset, chrono::Local::now().date_naive());
        ui.set_cal_title(title.into());
        ui.set_cal_days(ModelRc::new(VecModel::from(days)));
        ui.set_cal_undated(undated);
    }

    fn refresh_planning(
        &self,
        ui: &AppWindow,
        project_id: &str,
        cycles: &[nexo::db::Cycle],
        modules: &[nexo::db::Module],
    ) {
        let est = self.db.get_project(project_id).map(|p| p.estimate_system).unwrap_or_default();
        ui.set_project_estimate_system(est.into());
        let ui_cycles: Vec<UiCycle> = cycles
            .iter()
            .map(|c| {
                let (ideal, actual) = self
                    .db
                    .cycle_burndown(&c.id)
                    .map(|pts| burndown_paths(&pts))
                    .unwrap_or_default();
                UiCycle {
                    id: c.id.clone().into(),
                    name: c.name.clone().into(),
                    description: c.description.clone().into(),
                    dates: date_range_br(c.start_date.as_deref(), c.end_date.as_deref()).into(),
                    status: c.status.clone().into(),
                    status_label: match c.status.as_str() {
                        "current" => "Em andamento",
                        "upcoming" => "Próximo",
                        "completed" => "Encerrado",
                        _ => "Rascunho",
                    }
                    .into(),
                    total: c.total_issues as i32,
                    completed: c.completed_issues as i32,
                    started: c.started_issues as i32,
                    pending: c.pending_issues as i32,
                    progress: progress(c.completed_issues, c.total_issues - c.cancelled_issues),
                    burndown_ideal: ideal.into(),
                    burndown_actual: actual.into(),
                    can_transfer: c.status == "completed" && c.pending_issues + c.started_issues > 0,
                }
            })
            .collect();
        let open: Vec<UiLabel> = cycles
            .iter()
            .filter(|c| c.status != "completed")
            .map(|c| accent_option(&c.id, &c.name, false))
            .collect();
        let ui_modules: Vec<UiModule> = modules
            .iter()
            .map(|m| UiModule {
                id: m.id.clone().into(),
                name: m.name.clone().into(),
                description: m.description.clone().into(),
                dates: date_range_br(m.start_date.as_deref(), m.target_date.as_deref()).into(),
                status: m.status.clone().into(),
                total: m.total_issues as i32,
                completed: m.completed_issues as i32,
                started: m.started_issues as i32,
                pending: m.pending_issues as i32,
                progress: progress(m.completed_issues, m.total_issues - m.cancelled_issues),
            })
            .collect();
        ui.set_cycles(ModelRc::new(VecModel::from(ui_cycles)));
        ui.set_open_cycles(ModelRc::new(VecModel::from(open)));
        ui.set_modules(ModelRc::new(VecModel::from(ui_modules)));
    }

    fn populate_peek(&self, ui: &AppWindow, issue_id: &str) {
        let Ok(issue) = self.db.get_issue(issue_id) else {
            ui.set_peek_open(false);
            return;
        };
        ui.set_peek_id(issue.id.clone().into());
        ui.set_peek_key(issue.key.clone().into());
        ui.set_peek_title(issue.name.clone().into());
        ui.set_peek_desc(issue.description_html.clone().into());
        ui.set_peek_state_id(issue.state.clone().into());
        ui.set_peek_state_name(issue.state_name.clone().into());
        ui.set_peek_state_group(issue.state_group.clone().into());
        ui.set_peek_state_color(parse_hex_color(&issue.state_color));
        ui.set_peek_priority(issue.priority.clone().into());
        ui.set_peek_start_date(
            issue
                .start_date
                .as_deref()
                .map(iso_to_date_br)
                .unwrap_or_default()
                .into(),
        );
        ui.set_peek_due_date(
            issue
                .target_date
                .as_deref()
                .map(iso_to_date_br)
                .unwrap_or_default()
                .into(),
        );
        ui.set_peek_archived(issue.archived_at.is_some());

        let all_labels = self.db.list_labels(&issue.project_id).unwrap_or_default();
        let peek_labels: Vec<UiLabel> = all_labels
            .iter()
            .map(|l| UiLabel {
                id: l.id.clone().into(),
                name: l.name.clone().into(),
                color: parse_hex_color(&l.color),
                color_hex: l.color.clone().into(),
                selected: issue.labels.contains(&l.id),
            })
            .collect();
        ui.set_peek_labels(ModelRc::new(VecModel::from(peek_labels)));

        let est_system = self.db.get_project(&issue.project_id).map(|p| p.estimate_system).unwrap_or_default();
        let est_vals: Vec<slint::SharedString> = estimate_values(&est_system).iter().map(|v| (*v).into()).collect();
        ui.set_peek_estimate_values(ModelRc::new(VecModel::from(est_vals)));
        ui.set_peek_estimate(issue.estimate_point.clone().unwrap_or_default().into());
        let cur_cycle = issue.cycle_id.clone().unwrap_or_default();
        let peek_cycles: Vec<UiLabel> = self
            .db
            .list_cycles(&issue.project_id, false)
            .unwrap_or_default()
            .iter()
            .filter(|c| c.status != "completed" || c.id == cur_cycle)
            .map(|c| accent_option(&c.id, &c.name, c.id == cur_cycle))
            .collect();
        ui.set_peek_cycles(ModelRc::new(VecModel::from(peek_cycles)));
        ui.set_peek_cycles_none(issue.cycle_id.is_none());
        let peek_modules: Vec<UiLabel> = self
            .db
            .list_modules(&issue.project_id, false)
            .unwrap_or_default()
            .iter()
            .map(|m| accent_option(&m.id, &m.name, issue.module_ids.contains(&m.id)))
            .collect();
        ui.set_peek_modules(ModelRc::new(VecModel::from(peek_modules)));
        let rels: Vec<UiRelation> = self
            .db
            .list_relations(&issue.id)
            .unwrap_or_default()
            .iter()
            .map(|r| UiRelation {
                related_id: r.related_issue_id.clone().into(),
                key: r.related_key.clone().into(),
                title: r.related_name.clone().into(),
                type_label: relation_label_pt(&r.relation_type).into(),
                state_group: r.related_state_group.clone().into(),
                state_color: parse_hex_color(&r.related_state_color),
            })
            .collect();
        ui.set_peek_relations(ModelRc::new(VecModel::from(rels)));

        let subs = self
            .db
            .list_issues(&IssueFilter {
                parent_id: Some(issue.id.clone()),
                include_archived: true,
                ..Default::default()
            })
            .unwrap_or_default();
        let ui_subs: Vec<UiIssue> = subs.iter().map(to_ui_issue).collect();
        ui.set_peek_subissues(ModelRc::new(VecModel::from(ui_subs)));

        let comments = self.db.list_comments(&issue.id).unwrap_or_default();
        let ui_comments: Vec<UiComment> = comments
            .iter()
            .map(|c| UiComment {
                id: c.id.clone().into(),
                author: c.actor_name.clone().into(),
                text: c.comment_stripped.clone().into(),
                time: short_time(&c.created_at).into(),
            })
            .collect();
        ui.set_peek_comments(ModelRc::new(VecModel::from(ui_comments)));

        let acts = self.db.list_activities(&issue.id).unwrap_or_default();
        let ui_acts: Vec<UiActivity> = acts
            .iter()
            .map(|a| UiActivity {
                id: a.id.clone().into(),
                text: format!("{} {}", a.actor_name, a.comment).into(),
                time: short_time(&a.created_at).into(),
            })
            .collect();
        ui.set_peek_activities(ModelRc::new(VecModel::from(ui_acts)));

        let links = self.db.list_links(&issue.id).unwrap_or_default();
        let ui_links: Vec<UiLink> = links
            .iter()
            .map(|l| UiLink {
                id: l.id.clone().into(),
                title: l.title.clone().into(),
                url: l.url.clone().into(),
            })
            .collect();
        ui.set_peek_links(ModelRc::new(VecModel::from(ui_links)));
        ui.set_peek_open(true);
    }

    fn refresh_pages(&self, ui: &AppWindow) {
        let cur_pid = ui.get_current_project_id().to_string();
        let pages = self
            .db
            .list_pages(if cur_pid.is_empty() { None } else { Some(&cur_pid) }, false)
            .unwrap_or_default();
        let mut selected_page_id = ui.get_current_page_id().to_string();
        if selected_page_id.is_empty() || !pages.iter().any(|p| p.id == selected_page_id) {
            selected_page_id = pages.first().map(|p| p.id.clone()).unwrap_or_default();
            ui.set_current_page_id(selected_page_id.clone().into());
            if let Some(pg) = pages.first() {
                ui.set_current_page_title(pg.name.clone().into());
                ui.set_current_page_body(pg.description_html.clone().into());
                ui.set_current_page_locked(pg.is_locked);
                ui.set_current_page_archived(pg.archived_at.is_some());
                ui.set_current_page_updated(short_time(&pg.updated_at).into());
            } else {
                ui.set_current_page_title("".into());
                ui.set_current_page_body("".into());
            }
        }
        let ui_pages: Vec<UiPage> = pages
            .iter()
            .map(|p| UiPage {
                id: p.id.clone().into(),
                name: p.name.clone().into(),
                preview: p.description_stripped.chars().take(60).collect::<String>().into(),
                updated: short_time(&p.updated_at).into(),
                locked: p.is_locked,
                archived: p.archived_at.is_some(),
            })
            .collect();
        ui.set_pages_list(ModelRc::new(VecModel::from(ui_pages)));
    }

    fn populate_palette(&self, ui: &AppWindow, query: &str) {
        let q = query.trim();
        let q_low = q.to_lowercase();
        let mut out: Vec<UiPaletteItem> = Vec::new();

        let actions = [
            ("create_issue", "AÇÃO", "Criar novo item de trabalho", "Ctrl+N"),
            ("create_project", "AÇÃO", "Criar novo projeto", "Projeto"),
            ("create_page", "AÇÃO", "Criar nova página Wiki", "Página"),
            ("toggle_layout", "VISÃO", "Alternar entre Lista e Kanban", "Layout"),
            ("toggle_theme", "TEMA", "Alternar modo Escuro / Claro", "Aparência"),
            ("go_home", "IR PARA", "Abrir painel Início", "Workspace"),
            ("go_mcp", "MCP", "Ver chave de API e JSON do Servidor MCP", "Configurações"),
        ];
        for (id, badge, title, sub) in actions {
            if q.is_empty() || title.to_lowercase().contains(&q_low) || badge.to_lowercase().contains(&q_low) {
                out.push(UiPaletteItem {
                    id: id.into(),
                    kind: "action".into(),
                    badge: badge.into(),
                    title: title.into(),
                    subtitle: sub.into(),
                });
            }
        }

        let issues = self
            .db
            .list_issues(&IssueFilter {
                search: if q.is_empty() { None } else { Some(q.to_string()) },
                ..Default::default()
            })
            .unwrap_or_default();
        for iss in issues.into_iter().take(12) {
            out.push(UiPaletteItem {
                id: iss.id.into(),
                kind: "issue".into(),
                badge: iss.key.into(),
                title: iss.name.into(),
                subtitle: iss.state_name.into(),
            });
        }

        let pages = if q.is_empty() {
            self.db.list_pages(None, false).unwrap_or_default()
        } else {
            self.db.search_pages(q).unwrap_or_default()
        };
        for pg in pages.into_iter().take(6) {
            out.push(UiPaletteItem {
                id: pg.id.into(),
                kind: "page".into(),
                badge: "PÁGINA".into(),
                title: pg.name.into(),
                subtitle: "Wiki".into(),
            });
        }

        ui.set_palette_items(ModelRc::new(VecModel::from(out)));
    }
}

/// Grade de 6 semanas (domingo primeiro) do mês `offset` meses após `today`, com os itens pela data de vencimento.
fn build_calendar(
    issues: &[nexo::db::Issue],
    offset: i32,
    today: chrono::NaiveDate,
) -> (String, Vec<UiCalDay>, i32) {
    use chrono::{Datelike, Duration, NaiveDate};
    const MESES: [&str; 12] = [
        "Janeiro", "Fevereiro", "Março", "Abril", "Maio", "Junho",
        "Julho", "Agosto", "Setembro", "Outubro", "Novembro", "Dezembro",
    ];
    let m0 = today.year() * 12 + today.month0() as i32 + offset;
    let (year, month0) = (m0.div_euclid(12), m0.rem_euclid(12) as u32);
    let first = NaiveDate::from_ymd_opt(year, month0 + 1, 1).unwrap_or(today);
    let start = first - Duration::days(first.weekday().num_days_from_sunday() as i64);
    let days = (0..42)
        .map(|n| {
            let d = start + Duration::days(n);
            let iso = d.format("%Y-%m-%d").to_string();
            let items: Vec<UiIssue> = issues
                .iter()
                .filter(|i| i.target_date.as_deref().map(|t| t.starts_with(&iso)).unwrap_or(false))
                .map(to_ui_issue)
                .collect();
            UiCalDay {
                day: d.day() as i32,
                in_month: d.month0() == month0,
                today: d == today,
                items: ModelRc::new(VecModel::from(items)),
            }
        })
        .collect();
    let undated = issues.iter().filter(|i| i.target_date.as_deref().map_or(true, str::is_empty)).count() as i32;
    (format!("{} de {}", MESES[month0 as usize], year), days, undated)
}

fn to_ui_issue(i: &nexo::db::Issue) -> UiIssue {
    let has_label = !i.label_names.is_empty();
    let label_name = if i.label_names.len() > 1 {
        format!("{} +{}", i.label_names[0], i.label_names.len() - 1)
    } else {
        i.label_names.first().cloned().unwrap_or_default()
    };
    let label_color = i
        .label_colors
        .first()
        .map(|c| parse_hex_color(c))
        .unwrap_or_else(|| Color::from_rgb_u8(0x00, 0x9F, 0xF5));
    UiIssue {
        id: i.id.clone().into(),
        key: i.key.clone().into(),
        title: i.name.clone().into(),
        state_id: i.state.clone().into(),
        state_name: i.state_name.clone().into(),
        state_group: i.state_group.clone().into(),
        state_color: parse_hex_color(&i.state_color),
        priority: i.priority.clone().into(),
        priority_label: priority_label_pt(&i.priority).into(),
        due_date: i
            .target_date
            .as_deref()
            .map(iso_to_date_br)
            .unwrap_or_default()
            .into(),
        label_name: label_name.into(),
        label_color,
        has_label,
        sub_count: i.sub_issues_count as i32,
        is_archived: i.archived_at.is_some(),
        estimate: i.estimate_point.clone().unwrap_or_default().into(),
        is_blocked: i.is_blocked,
        cycle_name: i.cycle_name.clone().unwrap_or_default().into(),
    }
}

fn accent_option(id: &str, name: &str, selected: bool) -> UiLabel {
    UiLabel {
        id: id.into(),
        name: name.into(),
        color: parse_hex_color("#204AE3"),
        color_hex: "#204AE3".into(),
        selected,
    }
}

fn progress(done: i64, total: i64) -> f32 {
    if total <= 0 { 0.0 } else { (done as f32 / total as f32).clamp(0.0, 1.0) }
}

fn date_range_br(start: Option<&str>, end: Option<&str>) -> String {
    match (start, end) {
        (Some(s), Some(e)) => format!("{} – {}", iso_to_date_br(s), iso_to_date_br(e)),
        (Some(s), None) => format!("desde {}", iso_to_date_br(s)),
        (None, Some(e)) => format!("até {}", iso_to_date_br(e)),
        _ => String::new(),
    }
}

/// Comandos de Path (viewbox 100×100) para a linha ideal e a real do burndown.
fn burndown_paths(points: &[BurndownPoint]) -> (String, String) {
    let total = points.first().map(|p| p.ideal).unwrap_or(0.0);
    if points.is_empty() || total <= 0.0 {
        return (String::new(), String::new());
    }
    let span = (points.len().max(2) - 1) as f64;
    let xy = |i: usize, v: f64| format!("{:.2} {:.2}", i as f64 / span * 100.0, 100.0 - v / total * 100.0);
    let line = |vals: Vec<(usize, f64)>| -> String {
        vals.iter()
            .enumerate()
            .map(|(n, (i, v))| format!("{} {}", if n == 0 { "M" } else { "L" }, xy(*i, *v)))
            .collect::<Vec<_>>()
            .join(" ")
    };
    let ideal = line(points.iter().enumerate().map(|(i, p)| (i, p.ideal)).collect());
    let real: Vec<(usize, f64)> = points.iter().enumerate().filter_map(|(i, p)| p.remaining.map(|r| (i, r))).collect();
    let actual = if real.len() >= 2 { line(real) } else { String::new() };
    (ideal, actual)
}

/// "M x y L x y ..." em 0..100 → coordenadas em pixels.
fn scale_path(cmds: &str, w: f32, h: f32) -> String {
    let mut out = Vec::new();
    let mut nums = Vec::new();
    for tok in cmds.split_whitespace() {
        match tok.parse::<f32>() {
            Ok(v) => {
                nums.push(v);
                if nums.len() == 2 {
                    out.push(format!("{:.1} {:.1}", nums[0] / 100.0 * w, nums[1] / 100.0 * h));
                    nums.clear();
                }
            }
            Err(_) => out.push(tok.to_string()),
        }
    }
    out.join(" ")
}

/// Mostra o resultado de uma ação no toast e recarrega a tela.
fn finish(app: &AppWindow, c: &Rc<RefCell<UiController>>, res: Result<String, String>) {
    match res {
        Ok(msg) if !msg.is_empty() => notify(app, msg, false),
        Ok(_) => {}
        Err(e) => notify(app, e, true),
    }
    c.borrow_mut().refresh_all(app);
}

/// Abre só para leitura (sem migrar nem alterar o arquivo) e confere que é um banco do Nexo.
fn backup_is_valid(path: &str) -> bool {
    rusqlite::Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
        .and_then(|c| c.query_row("SELECT COUNT(*) FROM projects", [], |r| r.get::<_, i64>(0)))
        .is_ok()
}

fn main() {
    let args: Vec<String> = std::env::args().collect();

    // Modo CLI MCP stdio direto (ex.: `nexo mcp`)
    if args.get(1).map(String::as_str) == Some("mcp") {
        let db = Db::open_default().expect("Falha ao abrir banco SQLite");
        let _ = db.backup_daily();
        run_stdio(&db).expect("Erro no loop MCP stdio");
        nexo::webhook::flush(std::time::Duration::from_secs(15));
        return;
    }

    // `nexo --restore <backup.db>`: com o app FECHADO, troca o banco atual pelo backup (o antigo vira .antes-restore).
    if let Some(i) = args.iter().position(|a| a == "--restore") {
        let src = args.get(i + 1).expect("uso: nexo --restore <arquivo.db>");
        let dst = nexo::db::default_db_path();
        // valida o backup ANTES de mexer no banco atual: um caminho errado não pode deixar o app sem dados
        if !backup_is_valid(src) {
            eprintln!("Backup inválido ou não encontrado: {src}. Nada foi alterado.");
            std::process::exit(1);
        }
        if dst.exists() {
            std::fs::rename(&dst, dst.with_extension("db.antes-restore")).expect("não foi possível guardar o banco atual");
        }
        for ext in ["db-wal", "db-shm"] {
            let _ = std::fs::remove_file(dst.with_extension(ext));
        }
        std::fs::copy(src, &dst).expect("falha ao copiar o backup");
        println!("Banco restaurado de {src}. O anterior foi guardado em {}", dst.with_extension("db.antes-restore").display());
        return;
    }

    let db = Db::open_default().expect("Falha ao inicializar banco Nexo");
    if let Err(e) = db.backup_daily() {
        eprintln!("Backup diário falhou: {e}");
    }
    let settings = db.get_settings();
    let desired_port: u16 = nexo::db::env_var("PORT")
        .and_then(|s| s.parse().ok())
        .unwrap_or(settings.http_port);

    // Modo servidor headless (útil para testes de integração e automação)
    if args.iter().any(|a| a == "--headless") {
        let port = spawn_http_server(db.path.clone(), desired_port, Arc::new(|| {}))
            .expect("Falha ao iniciar servidor HTTP");
        println!("Nexo headless ativo em http://127.0.0.1:{port} (API /api/v1 & MCP /mcp)");
        loop {
            std::thread::park();
        }
    }

    let ui = AppWindow::new().expect("Falha ao criar janela nativa Slint");
    let weak_for_http = ui.as_weak();
    let actual_port = spawn_http_server(
        db.path.clone(),
        desired_port,
        Arc::new(move || {
            let w = weak_for_http.clone();
            let _ = slint::invoke_from_event_loop(move || {
                if let Some(app) = w.upgrade() {
                    app.invoke_check_external_updates();
                }
            });
        }),
    )
    .unwrap_or(desired_port);

    let ctrl = Rc::new(RefCell::new(UiController {
        db,
        collapsed_states: HashSet::new(),
        last_data_version: 0,
        last_win_size: (0, 0),
        actual_port,
        cal_offset: 0,
    }));

    // Máscaras automáticas em tempo real (DD/MM/AAAA, SIGLA e #HEX)
    InputMasks::get(&ui).on_apply(|kind, val| match kind.as_str() {
        "date" => mask_date_br(val.as_str()).into(),
        "ident" => mask_project_ident(val.as_str()).into(),
        "hex" => mask_hex_color(val.as_str()).into(),
        _ => val,
    });
    ui.on_suggest_project_sigla(|name| suggest_project_ident(name.as_str()).into());
    ui.on_scale_path(|cmds, w, h| scale_path(cmds.as_str(), w, h).into());

    ctrl.borrow_mut().restore_saved_ui_state(&ui);
    ctrl.borrow_mut().refresh_all(&ui);

    // Ciclos, módulos, estimativas e relações
    {
        let c = ctrl.clone();
        let w = ui.as_weak();
        ui.on_create_cycle(move |name, start, end| {
            let Some(app) = w.upgrade() else { return };
            let dates = parse_date_br_to_iso(start.as_str())
                .map_err(|e| format!("Início: {e}"))
                .and_then(|s| parse_date_br_to_iso(end.as_str()).map(|e| (s, e)).map_err(|e| format!("Fim: {e}")));
            let pid = app.get_current_project_id().to_string();
            let res = dates.and_then(|(s, e)| c.borrow().db.create_cycle(&pid, name.as_str(), "", s, e));
            if res.is_ok() {
                app.set_new_cycle_name("".into());
                app.set_new_cycle_start("".into());
                app.set_new_cycle_end("".into());
            }
            finish(&app, &c, res.map(|cy| format!("Ciclo '{}' criado.", cy.name)));
        });
    }
    {
        let c = ctrl.clone();
        let w = ui.as_weak();
        ui.on_delete_cycle(move |id| {
            let Some(app) = w.upgrade() else { return };
            let res = c.borrow().db.delete_cycle(id.as_str());
            finish(&app, &c, res.map(|_| "Ciclo excluído. Os itens continuam no projeto.".into()));
        });
    }
    {
        let c = ctrl.clone();
        let w = ui.as_weak();
        ui.on_archive_cycle(move |id| {
            let Some(app) = w.upgrade() else { return };
            let res = c.borrow().db.set_cycle_archived(id.as_str(), true);
            finish(&app, &c, res.map(|cy| format!("Ciclo '{}' arquivado.", cy.name)));
        });
    }
    {
        let c = ctrl.clone();
        let w = ui.as_weak();
        ui.on_transfer_cycle(move |from, to| {
            let Some(app) = w.upgrade() else { return };
            let res = c.borrow().db.transfer_cycle_issues(from.as_str(), to.as_str());
            finish(&app, &c, res.map(|n| format!("{n} itens transferidos.")));
        });
    }
    {
        let c = ctrl.clone();
        let w = ui.as_weak();
        ui.on_create_module(move |name, start, target| {
            let Some(app) = w.upgrade() else { return };
            let dates = parse_date_br_to_iso(start.as_str())
                .map_err(|e| format!("Início: {e}"))
                .and_then(|s| parse_date_br_to_iso(target.as_str()).map(|t| (s, t)).map_err(|e| format!("Alvo: {e}")));
            let pid = app.get_current_project_id().to_string();
            let res = dates.and_then(|(s, t)| c.borrow().db.create_module(&pid, name.as_str(), "", None, s, t));
            if res.is_ok() {
                app.set_new_module_name("".into());
                app.set_new_module_start("".into());
                app.set_new_module_target("".into());
            }
            finish(&app, &c, res.map(|m| format!("Módulo '{}' criado.", m.name)));
        });
    }
    {
        let c = ctrl.clone();
        let w = ui.as_weak();
        ui.on_set_module_status(move |id, status| {
            let Some(app) = w.upgrade() else { return };
            let res = c.borrow().db.update_module(id.as_str(), None, None, Some(status.as_str()), None, None);
            finish(&app, &c, res.map(|_| String::new()));
        });
    }
    {
        let c = ctrl.clone();
        let w = ui.as_weak();
        ui.on_delete_module(move |id| {
            let Some(app) = w.upgrade() else { return };
            let res = c.borrow().db.delete_module(id.as_str());
            finish(&app, &c, res.map(|_| "Módulo excluído. Os itens continuam no projeto.".into()));
        });
    }
    {
        let c = ctrl.clone();
        let w = ui.as_weak();
        ui.on_set_filter_cycle(move |id, name| {
            let Some(app) = w.upgrade() else { return };
            app.set_filter_cycle_id(id.clone());
            app.set_filter_cycle_name(name);
            if !id.is_empty() {
                app.set_active_screen("issues".into());
                c.borrow_mut().save_kv("ui_screen", "issues");
            }
            c.borrow_mut().refresh_all(&app);
        });
    }
    {
        let c = ctrl.clone();
        let w = ui.as_weak();
        ui.on_set_filter_module(move |id, name| {
            let Some(app) = w.upgrade() else { return };
            app.set_filter_module_id(id.clone());
            app.set_filter_module_name(name);
            if !id.is_empty() {
                app.set_active_screen("issues".into());
                c.borrow_mut().save_kv("ui_screen", "issues");
            }
            c.borrow_mut().refresh_all(&app);
        });
    }
    {
        let c = ctrl.clone();
        let w = ui.as_weak();
        ui.on_set_estimate_system(move |system| {
            let Some(app) = w.upgrade() else { return };
            let pid = app.get_current_project_id().to_string();
            let res = c.borrow().db.set_project_estimate_system(&pid, system.as_str());
            finish(&app, &c, res.map(|_| "Escala de estimativa atualizada.".into()));
        });
    }
    {
        let c = ctrl.clone();
        let w = ui.as_weak();
        ui.on_peek_set_estimate(move |v| {
            let Some(app) = w.upgrade() else { return };
            let iid = app.get_peek_id().to_string();
            let res = c.borrow().db.set_issue_estimate(&iid, Some(v.as_str()));
            finish(&app, &c, res.map(|_| String::new()));
        });
    }
    {
        let c = ctrl.clone();
        let w = ui.as_weak();
        ui.on_peek_set_cycle(move |cid| {
            let Some(app) = w.upgrade() else { return };
            let iid = app.get_peek_id().to_string();
            let res = c.borrow().db.set_issue_cycle(&iid, Some(cid.as_str()));
            finish(&app, &c, res.map(|_| String::new()));
        });
    }
    {
        let c = ctrl.clone();
        let w = ui.as_weak();
        ui.on_peek_toggle_module(move |mid| {
            let Some(app) = w.upgrade() else { return };
            let iid = app.get_peek_id().to_string();
            let res = {
                let guard = c.borrow();
                guard.db.get_issue(&iid).and_then(|iss| {
                    let has = iss.module_ids.iter().any(|m| m == mid.as_str());
                    guard.db.set_issue_module(&iid, mid.as_str(), !has)
                })
            };
            finish(&app, &c, res.map(|_| String::new()));
        });
    }
    {
        let c = ctrl.clone();
        let w = ui.as_weak();
        ui.on_peek_add_relation(move |rtype, key| {
            let Some(app) = w.upgrade() else { return };
            if key.trim().is_empty() {
                notify(&app, "Digite a chave do item a relacionar (ex.: APP-3).", true);
                return;
            }
            let iid = app.get_peek_id().to_string();
            let res = {
                let guard = c.borrow();
                guard
                    .db
                    .get_issue_by_identifier(key.as_str())
                    .and_then(|other| guard.db.create_relation(&iid, &other.id, rtype.as_str()))
            };
            if res.is_ok() {
                app.set_new_relation_key("".into());
            }
            finish(&app, &c, res.map(|r| format!("{} agora: {} {}.", app.get_peek_key(), relation_label_pt(&r.relation_type).to_lowercase(), r.related_key)));
        });
    }
    {
        let c = ctrl.clone();
        let w = ui.as_weak();
        ui.on_peek_remove_relation(move |related| {
            let Some(app) = w.upgrade() else { return };
            let iid = app.get_peek_id().to_string();
            let res = c.borrow().db.delete_relation(&iid, related.as_str());
            finish(&app, &c, res.map(|_| "Relação removida.".into()));
        });
    }

    // Wiring conciso de todos os callbacks da interface (com persistência e validação explícita)
    {
        let c = ctrl.clone();
        let w = ui.as_weak();
        ui.on_select_project(move |pid| {
            if let Some(app) = w.upgrade() {
                app.set_current_project_id(pid.clone());
                app.set_peek_open(false);
                if app.get_active_screen() == "home" {
                    app.set_active_screen("issues".into());
                }
                let mut guard = c.borrow_mut();
                guard.save_kv("ui_project_id", pid.as_str());
                guard.save_kv("ui_screen", app.get_active_screen().as_str());
                guard.refresh_all(&app);
            }
        });
    }
    {
        let c = ctrl.clone();
        let w = ui.as_weak();
        ui.on_set_screen(move |scr| {
            if let Some(app) = w.upgrade() {
                app.set_filter_popover_open(false);
                app.set_active_screen(scr.clone());
                let mut guard = c.borrow_mut();
                guard.save_kv("ui_screen", scr.as_str());
                guard.refresh_all(&app);
            }
        });
    }
    {
        let c = ctrl.clone();
        let w = ui.as_weak();
        ui.on_set_settings_tab(move |tab| {
            if let Some(app) = w.upgrade() {
                app.set_settings_tab(tab.clone());
                c.borrow_mut().save_kv("ui_settings_tab", tab.as_str());
            }
        });
    }
    {
        let c = ctrl.clone();
        let w = ui.as_weak();
        ui.on_toggle_sidebar_collapsed(move || {
            if let Some(app) = w.upgrade() {
                let next = !app.get_sidebar_collapsed();
                app.set_sidebar_collapsed(next);
                c.borrow_mut()
                    .save_kv("ui_sidebar_collapsed", if next { "1" } else { "0" });
            }
        });
    }
    {
        let c = ctrl.clone();
        let w = ui.as_weak();
        ui.on_toggle_theme(move || {
            if let Some(app) = w.upgrade() {
                let next_dark = !app.get_dark_mode();
                app.set_dark_mode(next_dark);
                c.borrow_mut()
                    .save_kv("theme", if next_dark { "dark" } else { "light" });
            }
        });
    }
    {
        let c = ctrl.clone();
        let w = ui.as_weak();
        ui.on_cal_shift(move |d| {
            if let Some(app) = w.upgrade() {
                {
                    let mut ctl = c.borrow_mut();
                    ctl.cal_offset = if d == 0 { 0 } else { ctl.cal_offset + d };
                }
                c.borrow_mut().refresh_all(&app);
            }
        });
    }
    {
        let c = ctrl.clone();
        let w = ui.as_weak();
        ui.on_set_layout_mode(move |m| {
            if let Some(app) = w.upgrade() {
                app.set_layout_mode(m.clone());
                c.borrow_mut().save_kv("ui_layout", m.as_str());
            }
        });
    }
    {
        let c = ctrl.clone();
        let w = ui.as_weak();
        ui.on_set_filter_priority(move |p| {
            if let Some(app) = w.upgrade() {
                app.set_filter_priority(p.clone());
                let pid = app.get_current_project_id().to_string();
                let mut guard = c.borrow_mut();
                guard.save_kv("ui_filter_priority", p.as_str());
                guard.refresh_project_board(&app, &pid);
            }
        });
    }
    {
        let c = ctrl.clone();
        let w = ui.as_weak();
        ui.on_set_filter_state(move |sid, sname| {
            if let Some(app) = w.upgrade() {
                app.set_filter_state_id(sid.clone());
                app.set_filter_state_name(sname);
                let pid = app.get_current_project_id().to_string();
                let mut guard = c.borrow_mut();
                guard.save_kv("ui_filter_state_id", sid.as_str());
                guard.refresh_project_board(&app, &pid);
            }
        });
    }
    {
        let c = ctrl.clone();
        let w = ui.as_weak();
        ui.on_set_filter_label(move |lid, lname| {
            if let Some(app) = w.upgrade() {
                app.set_filter_label_id(lid.clone());
                app.set_filter_label_name(lname);
                let pid = app.get_current_project_id().to_string();
                let mut guard = c.borrow_mut();
                guard.save_kv("ui_filter_label_id", lid.as_str());
                guard.refresh_project_board(&app, &pid);
            }
        });
    }
    {
        let c = ctrl.clone();
        let w = ui.as_weak();
        ui.on_clear_all_filters(move || {
            if let Some(app) = w.upgrade() {
                app.set_filter_priority("".into());
                app.set_filter_priority_label("".into());
                app.set_filter_state_id("".into());
                app.set_filter_state_name("".into());
                app.set_filter_label_id("".into());
                app.set_filter_label_name("".into());
                app.set_show_archived(false);
                let pid = app.get_current_project_id().to_string();
                let mut guard = c.borrow_mut();
                guard.save_kv("ui_filter_priority", "");
                guard.save_kv("ui_filter_state_id", "");
                guard.save_kv("ui_filter_label_id", "");
                guard.save_kv("ui_show_archived", "0");
                guard.refresh_project_board(&app, &pid);
            }
        });
    }
    {
        let c = ctrl.clone();
        let w = ui.as_weak();
        ui.on_set_search_query(move |q| {
            if let Some(app) = w.upgrade() {
                app.set_search_query(q);
                let pid = app.get_current_project_id().to_string();
                c.borrow().refresh_project_board(&app, &pid);
            }
        });
    }
    {
        let c = ctrl.clone();
        let w = ui.as_weak();
        ui.on_toggle_show_archived(move || {
            if let Some(app) = w.upgrade() {
                let next = !app.get_show_archived();
                app.set_show_archived(next);
                let pid = app.get_current_project_id().to_string();
                let mut guard = c.borrow_mut();
                guard.save_kv("ui_show_archived", if next { "1" } else { "0" });
                guard.refresh_project_board(&app, &pid);
            }
        });
    }
    {
        let c = ctrl.clone();
        let w = ui.as_weak();
        ui.on_toggle_group_collapse(move |sid| {
            if let Some(app) = w.upgrade() {
                let s = sid.to_string();
                {
                    let mut guard = c.borrow_mut();
                    if !guard.collapsed_states.remove(&s) {
                        guard.collapsed_states.insert(s);
                    }
                    let csv: Vec<String> = guard.collapsed_states.iter().cloned().collect();
                    guard.save_kv("ui_collapsed_states", &csv.join(","));
                }
                let pid = app.get_current_project_id().to_string();
                c.borrow().refresh_project_board(&app, &pid);
            }
        });
    }
    {
        let w = ui.as_weak();
        ui.on_open_create_issue(move |state_id| {
            if let Some(app) = w.upgrade() {
                app.set_modal_issue_title("".into());
                app.set_modal_issue_desc("".into());
                app.set_modal_issue_state_id(state_id);
                app.set_modal_issue_priority("none".into());
                app.set_modal_issue_due("".into());
                app.set_modal_issue_error("".into());
                app.set_modal_issue_title_err(false);
                app.set_modal_issue_due_err(false);
                app.set_create_issue_modal_open(true);
            }
        });
    }
    {
        let c = ctrl.clone();
        let w = ui.as_weak();
        ui.on_submit_create_issue(move |title, desc, state_id, prio, due| {
            if let Some(app) = w.upgrade() {
                app.set_modal_issue_title_err(false);
                app.set_modal_issue_due_err(false);
                if title.trim().is_empty() {
                    app.set_modal_issue_title_err(true);
                    app.set_modal_issue_error("Informe o título do item de trabalho.".into());
                    return;
                }
                let iso_due = match parse_date_br_to_iso(due.as_str()) {
                    Ok(d) => d,
                    Err(msg) => {
                        app.set_modal_issue_due_err(true);
                        app.set_modal_issue_error(msg.into());
                        return;
                    }
                };
                let pid = app.get_current_project_id().to_string();
                let res = c.borrow().db.create_issue(CreateIssueInput {
                    project_id: pid,
                    name: title.trim().to_string(),
                    description_html: Some(desc.to_string()),
                    state: if state_id.is_empty() { None } else { Some(state_id.to_string()) },
                    priority: Some(prio.to_string()),
                    target_date: iso_due,
                    ..Default::default()
                });
                match res {
                    Ok(created) => {
                        app.set_modal_issue_error("".into());
                        app.set_modal_issue_title("".into());
                        app.set_modal_issue_desc("".into());
                        app.set_modal_issue_due("".into());
                        if !app.get_create_more() {
                            app.set_create_issue_modal_open(false);
                        }
                        notify(&app, format!("Item {} criado com sucesso!", created.key), false);
                        c.borrow_mut().refresh_all(&app);
                    }
                    Err(e) => {
                        app.set_modal_issue_error(e.into());
                    }
                }
            }
        });
    }
    {
        let c = ctrl.clone();
        let w = ui.as_weak();
        ui.on_quick_create_issue(move |title, state_id| {
            if let Some(app) = w.upgrade() {
                if title.trim().is_empty() {
                    notify(&app, "Digite o título do item antes de clicar em Criar.", true);
                    return;
                }
                let pid = app.get_current_project_id().to_string();
                match c.borrow().db.create_issue(CreateIssueInput {
                    project_id: pid,
                    name: title.trim().to_string(),
                    state: if state_id.is_empty() { None } else { Some(state_id.to_string()) },
                    ..Default::default()
                }) {
                    Ok(iss) => {
                        app.set_quick_add_title("".into());
                        notify(&app, format!("Item {} criado!", iss.key), false);
                        c.borrow_mut().refresh_all(&app);
                    }
                    Err(e) => notify(&app, e, true),
                }
            }
        });
    }
    {
        let c = ctrl.clone();
        let w = ui.as_weak();
        ui.on_open_issue_peek(move |iid| {
            if let Some(app) = w.upgrade() {
                c.borrow().populate_peek(&app, iid.as_str());
            }
        });
    }
    {
        let w = ui.as_weak();
        ui.on_close_peek(move || {
            if let Some(app) = w.upgrade() {
                app.set_peek_open(false);
            }
        });
    }
    {
        let c = ctrl.clone();
        let w = ui.as_weak();
        ui.on_cycle_issue_state(move |iid| {
            if let Some(app) = w.upgrade() {
                let guard = c.borrow();
                if let Ok(iss) = guard.db.get_issue(iid.as_str()) {
                    if let Ok(states) = guard.db.list_states(&iss.project_id) {
                        if !states.is_empty() {
                            let idx = states.iter().position(|s| s.id == iss.state).unwrap_or(0);
                            let next = &states[(idx + 1) % states.len()];
                            let _ = guard.db.update_issue(
                                &iss.id,
                                UpdateIssueInput {
                                    state: Some(next.id.clone()),
                                    ..Default::default()
                                },
                            );
                        }
                    }
                }
                drop(guard);
                c.borrow_mut().refresh_all(&app);
            }
        });
    }
    {
        let c = ctrl.clone();
        let w = ui.as_weak();
        ui.on_move_issue_column(move |iid, delta| {
            if let Some(app) = w.upgrade() {
                let guard = c.borrow();
                if let Ok(iss) = guard.db.get_issue(iid.as_str()) {
                    if let Ok(states) = guard.db.list_states(&iss.project_id) {
                        if let Some(idx) = states.iter().position(|s| s.id == iss.state) {
                            let next_idx = (idx as i32 + delta).clamp(0, states.len() as i32 - 1) as usize;
                            if next_idx != idx {
                                let _ = guard.db.update_issue(
                                    &iss.id,
                                    UpdateIssueInput {
                                        state: Some(states[next_idx].id.clone()),
                                        ..Default::default()
                                    },
                                );
                            }
                        }
                    }
                }
                drop(guard);
                c.borrow_mut().refresh_all(&app);
            }
        });
    }
    {
        let c = ctrl.clone();
        let w = ui.as_weak();
        ui.on_move_issue_to_state(move |iid, target_sid| {
            if let Some(app) = w.upgrade() {
                if !iid.is_empty() && !target_sid.is_empty() {
                    let _ = c.borrow().db.update_issue(
                        iid.as_str(),
                        UpdateIssueInput {
                            state: Some(target_sid.to_string()),
                            ..Default::default()
                        },
                    );
                    c.borrow_mut().refresh_all(&app);
                }
            }
        });
    }
    {
        let w = ui.as_weak();
        ui.on_hover_list_drag(move |rel_y| {
            if let Some(app) = w.upgrade() {
                let cols = app.get_state_columns();
                let n = cols.row_count();
                let mut cur_y: f32 = 62.0; // padding(16) + quick-add(32) + spacing(14)
                for idx in 0..n {
                    if let Some(col) = cols.row_data(idx) {
                        let rows_h = if col.collapsed {
                            0.0
                        } else {
                            col.items.row_count() as f32 * 39.0
                        };
                        let group_h = 38.0 + rows_h;
                        if rel_y <= cur_y + group_h + 7.0 || idx + 1 == n {
                            app.set_drag_target_state_id(col.state_id);
                            app.set_drag_target_state_name(col.state_name);
                            break;
                        }
                        cur_y += group_h + 14.0;
                    }
                }
            }
        });
    }
    {
        let c = ctrl.clone();
        let w = ui.as_weak();
        ui.on_cycle_issue_priority(move |iid| {
            if let Some(app) = w.upgrade() {
                let order = ["none", "low", "medium", "high", "urgent"];
                let guard = c.borrow();
                if let Ok(iss) = guard.db.get_issue(iid.as_str()) {
                    let idx = order.iter().position(|p| *p == iss.priority).unwrap_or(0);
                    let next = order[(idx + 1) % order.len()];
                    let _ = guard.db.update_issue(
                        &iss.id,
                        UpdateIssueInput {
                            priority: Some(next.to_string()),
                            ..Default::default()
                        },
                    );
                }
                drop(guard);
                c.borrow_mut().refresh_all(&app);
            }
        });
    }
    {
        let c = ctrl.clone();
        let w = ui.as_weak();
        ui.on_save_peek_issue(move |title, desc, start, due| {
            if let Some(app) = w.upgrade() {
                if title.trim().is_empty() {
                    notify(&app, "O título do item não pode ficar vazio.", true);
                    return;
                }
                let iso_start = match parse_date_br_to_iso(start.as_str()) {
                    Ok(d) => d,
                    Err(e) => {
                        notify(&app, format!("Data Inicial: {e}"), true);
                        return;
                    }
                };
                let iso_due = match parse_date_br_to_iso(due.as_str()) {
                    Ok(d) => d,
                    Err(e) => {
                        notify(&app, format!("Data Limite: {e}"), true);
                        return;
                    }
                };
                let iid = app.get_peek_id().to_string();
                let res = c.borrow().db.update_issue(
                    &iid,
                    UpdateIssueInput {
                        name: Some(title.trim().to_string()),
                        description_html: Some(desc.to_string()),
                        start_date: Some(iso_start),
                        target_date: Some(iso_due),
                        ..Default::default()
                    },
                );
                match res {
                    Ok(_) => notify(&app, "Item atualizado com sucesso!", false),
                    Err(e) => notify(&app, e, true),
                }
                c.borrow_mut().refresh_all(&app);
            }
        });
    }
    {
        let c = ctrl.clone();
        let w = ui.as_weak();
        ui.on_peek_set_state(move |sid| {
            if let Some(app) = w.upgrade() {
                let iid = app.get_peek_id().to_string();
                let _ = c.borrow().db.update_issue(
                    &iid,
                    UpdateIssueInput {
                        state: Some(sid.to_string()),
                        ..Default::default()
                    },
                );
                c.borrow_mut().refresh_all(&app);
            }
        });
    }
    {
        let c = ctrl.clone();
        let w = ui.as_weak();
        ui.on_peek_set_priority(move |prio| {
            if let Some(app) = w.upgrade() {
                let iid = app.get_peek_id().to_string();
                let _ = c.borrow().db.update_issue(
                    &iid,
                    UpdateIssueInput {
                        priority: Some(prio.to_string()),
                        ..Default::default()
                    },
                );
                c.borrow_mut().refresh_all(&app);
            }
        });
    }
    {
        let c = ctrl.clone();
        let w = ui.as_weak();
        ui.on_peek_toggle_label(move |lid| {
            if let Some(app) = w.upgrade() {
                let iid = app.get_peek_id().to_string();
                let _ = c.borrow().db.toggle_issue_label(&iid, lid.as_str());
                c.borrow_mut().refresh_all(&app);
            }
        });
    }
    {
        let c = ctrl.clone();
        let w = ui.as_weak();
        ui.on_peek_toggle_archive(move || {
            if let Some(app) = w.upgrade() {
                let iid = app.get_peek_id().to_string();
                let next_arch = !app.get_peek_archived();
                match c.borrow().db.update_issue(
                    &iid,
                    UpdateIssueInput {
                        archived: Some(next_arch),
                        ..Default::default()
                    },
                ) {
                    Ok(_) => {
                        if next_arch && !app.get_show_archived() {
                            app.set_peek_open(false);
                        }
                        notify(
                            &app,
                            if next_arch { "Item arquivado." } else { "Item restaurado." },
                            false,
                        );
                    }
                    Err(e) => notify(&app, e, true),
                }
                c.borrow_mut().refresh_all(&app);
            }
        });
    }
    {
        let c = ctrl.clone();
        let w = ui.as_weak();
        ui.on_peek_delete_issue(move || {
            if let Some(app) = w.upgrade() {
                let iid = app.get_peek_id().to_string();
                let key = app.get_peek_key().to_string();
                match c.borrow().db.delete_issue(&iid) {
                    Ok(_) => {
                        app.set_peek_open(false);
                        notify(&app, format!("Item {key} excluído."), false);
                    }
                    Err(e) => notify(&app, e, true),
                }
                c.borrow_mut().refresh_all(&app);
            }
        });
    }
    {
        let c = ctrl.clone();
        let w = ui.as_weak();
        ui.on_peek_add_subissue(move |title| {
            if let Some(app) = w.upgrade() {
                if title.trim().is_empty() {
                    notify(&app, "Digite o título do sub-item antes de criar.", true);
                    return;
                }
                let pid = app.get_current_project_id().to_string();
                let parent_id = app.get_peek_id().to_string();
                match c.borrow().db.create_issue(CreateIssueInput {
                    project_id: pid,
                    name: title.trim().to_string(),
                    parent: Some(parent_id),
                    ..Default::default()
                }) {
                    Ok(sub) => {
                        app.set_new_subissue_title("".into());
                        notify(&app, format!("Sub-item {} adicionado!", sub.key), false);
                        c.borrow_mut().refresh_all(&app);
                    }
                    Err(e) => notify(&app, e, true),
                }
            }
        });
    }
    {
        let c = ctrl.clone();
        let w = ui.as_weak();
        ui.on_peek_add_comment(move |txt| {
            if let Some(app) = w.upgrade() {
                if txt.trim().is_empty() {
                    notify(&app, "Digite um comentário antes de enviar.", true);
                    return;
                }
                let iid = app.get_peek_id().to_string();
                match c.borrow().db.create_comment(&iid, txt.trim()) {
                    Ok(_) => {
                        app.set_new_comment_text("".into());
                        notify(&app, "Comentário adicionado!", false);
                        c.borrow_mut().refresh_all(&app);
                    }
                    Err(e) => notify(&app, e, true),
                }
            }
        });
    }
    {
        let c = ctrl.clone();
        let w = ui.as_weak();
        ui.on_peek_delete_comment(move |cid| {
            if let Some(app) = w.upgrade() {
                let _ = c.borrow().db.delete_comment(cid.as_str());
                c.borrow_mut().refresh_all(&app);
            }
        });
    }
    {
        let c = ctrl.clone();
        let w = ui.as_weak();
        ui.on_peek_add_link(move |title, url| {
            if let Some(app) = w.upgrade() {
                let raw_url = url.trim();
                if raw_url.is_empty() {
                    notify(&app, "Informe a URL do link (ex.: https://exemplo.com).", true);
                    return;
                }
                let final_url = if raw_url.starts_with("http://") || raw_url.starts_with("https://") {
                    raw_url.to_string()
                } else {
                    format!("https://{raw_url}")
                };
                let final_title = if title.trim().is_empty() {
                    final_url.clone()
                } else {
                    title.trim().to_string()
                };
                let iid = app.get_peek_id().to_string();
                match c.borrow().db.create_link(&iid, &final_title, &final_url) {
                    Ok(_) => {
                        app.set_new_link_title("".into());
                        app.set_new_link_url("".into());
                        notify(&app, "Link externo adicionado!", false);
                        c.borrow_mut().refresh_all(&app);
                    }
                    Err(e) => notify(&app, e, true),
                }
            }
        });
    }
    {
        let c = ctrl.clone();
        let w = ui.as_weak();
        ui.on_peek_delete_link(move |lid| {
            if let Some(app) = w.upgrade() {
                let _ = c.borrow().db.delete_link(lid.as_str());
                c.borrow_mut().refresh_all(&app);
            }
        });
    }

    // Projetos, Estados e Etiquetas
    {
        let c = ctrl.clone();
        let w = ui.as_weak();
        ui.on_submit_create_project(move |name, ident, emoji, desc| {
            if let Some(app) = w.upgrade() {
                app.set_modal_proj_name_err(false);
                app.set_modal_proj_ident_err(false);
                if name.trim().is_empty() {
                    app.set_modal_proj_name_err(true);
                    app.set_modal_proj_error("Informe o nome do projeto.".into());
                    return;
                }
                let clean_ident = mask_project_ident(ident.as_str());
                if clean_ident.len() < 2 {
                    app.set_modal_proj_ident_err(true);
                    app.set_modal_proj_error("Informe de 2 a 10 letras (ex.: WEB).".into());
                    return;
                }
                let res = c
                    .borrow()
                    .db
                    .create_project(name.trim(), &clean_ident, desc.as_str(), emoji.as_str());
                match res {
                    Ok(p) => {
                        app.set_modal_proj_error("".into());
                        app.set_create_project_modal_open(false);
                        app.set_current_project_id(p.id.clone().into());
                        app.set_active_screen("issues".into());
                        let mut guard = c.borrow_mut();
                        guard.save_kv("ui_project_id", &p.id);
                        guard.save_kv("ui_screen", "issues");
                        guard.refresh_all(&app);
                        notify(
                            &app,
                            format!("Projeto '{}' ({}) criado com sucesso!", p.name, p.identifier),
                            false,
                        );
                    }
                    Err(e) => {
                        app.set_modal_proj_ident_err(true);
                        app.set_modal_proj_error(e.into());
                    }
                }
            }
        });
    }
    {
        let c = ctrl.clone();
        let w = ui.as_weak();
        ui.on_save_current_project(move |name, emoji, desc| {
            if let Some(app) = w.upgrade() {
                if name.trim().is_empty() {
                    notify(&app, "O nome do projeto não pode ficar vazio.", true);
                    return;
                }
                let pid = app.get_current_project_id().to_string();
                match c.borrow().db.update_project(
                    &pid,
                    Some(name.trim()),
                    Some(desc.as_str()),
                    Some(emoji.as_str()),
                    None,
                ) {
                    Ok(_) => notify(&app, "Projeto salvo com sucesso!", false),
                    Err(e) => notify(&app, e, true),
                }
                c.borrow_mut().refresh_all(&app);
            }
        });
    }
    {
        let c = ctrl.clone();
        let w = ui.as_weak();
        ui.on_create_project_state(move |name, group, color| {
            if let Some(app) = w.upgrade() {
                if name.trim().is_empty() {
                    notify(&app, "Informe o nome do novo estado.", true);
                    return;
                }
                let hex = match validate_hex_color(color.as_str()) {
                    Ok(h) => h,
                    Err(e) => {
                        notify(&app, e, true);
                        return;
                    }
                };
                let pid = app.get_current_project_id().to_string();
                match c
                    .borrow()
                    .db
                    .create_state(&pid, name.trim(), &hex, group.as_str(), false)
                {
                    Ok(st) => {
                        app.set_new_state_name("".into());
                        notify(&app, format!("Estado '{}' criado!", st.name), false);
                        c.borrow_mut().refresh_all(&app);
                    }
                    Err(e) => notify(&app, e, true),
                }
            }
        });
    }
    {
        let c = ctrl.clone();
        let w = ui.as_weak();
        ui.on_delete_project_state(move |sid| {
            if let Some(app) = w.upgrade() {
                match c.borrow().db.delete_state(sid.as_str()) {
                    Ok(_) => {
                        notify(&app, "Estado removido.", false);
                        c.borrow_mut().refresh_all(&app);
                    }
                    Err(e) => notify(&app, e, true),
                }
            }
        });
    }
    {
        let c = ctrl.clone();
        let w = ui.as_weak();
        ui.on_create_project_label(move |name, color| {
            if let Some(app) = w.upgrade() {
                if name.trim().is_empty() {
                    notify(&app, "Informe o nome da nova etiqueta.", true);
                    return;
                }
                let hex = match validate_hex_color(color.as_str()) {
                    Ok(h) => h,
                    Err(e) => {
                        notify(&app, e, true);
                        return;
                    }
                };
                let pid = app.get_current_project_id().to_string();
                match c
                    .borrow()
                    .db
                    .create_label(&pid, name.trim(), &hex, "", None)
                {
                    Ok(lb) => {
                        app.set_new_label_name("".into());
                        notify(&app, format!("Etiqueta '{}' criada!", lb.name), false);
                        c.borrow_mut().refresh_all(&app);
                    }
                    Err(e) => notify(&app, e, true),
                }
            }
        });
    }
    {
        let c = ctrl.clone();
        let w = ui.as_weak();
        ui.on_delete_project_label(move |lid| {
            if let Some(app) = w.upgrade() {
                let _ = c.borrow().db.delete_label(lid.as_str());
                notify(&app, "Etiqueta removida.", false);
                c.borrow_mut().refresh_all(&app);
            }
        });
    }

    // Páginas (Wiki)
    {
        let c = ctrl.clone();
        let w = ui.as_weak();
        ui.on_select_page(move |pgid| {
            if let Some(app) = w.upgrade() {
                if let Ok(pg) = c.borrow().db.get_page(pgid.as_str()) {
                    app.set_current_page_id(pg.id.clone().into());
                    app.set_current_page_title(pg.name.into());
                    app.set_current_page_body(pg.description_html.into());
                    app.set_current_page_locked(pg.is_locked);
                    app.set_current_page_archived(pg.archived_at.is_some());
                    app.set_current_page_updated(short_time(&pg.updated_at).into());
                    c.borrow_mut().save_kv("ui_page_id", &pg.id);
                }
            }
        });
    }
    {
        let c = ctrl.clone();
        let w = ui.as_weak();
        ui.on_create_new_page(move || {
            if let Some(app) = w.upgrade() {
                let pid = app.get_current_project_id().to_string();
                match c.borrow().db.create_page(
                    if pid.is_empty() { None } else { Some(&pid) },
                    None,
                    "Nova Página",
                    "# Nova Página\n\nComece a escrever aqui...",
                ) {
                    Ok(pg) => {
                        app.set_current_page_id(pg.id.clone().into());
                        app.set_current_page_title(pg.name.into());
                        app.set_current_page_body(pg.description_html.into());
                        app.set_current_page_locked(false);
                        let mut guard = c.borrow_mut();
                        guard.save_kv("ui_page_id", &pg.id);
                        guard.refresh_all(&app);
                        notify(&app, "Nova página criada!", false);
                    }
                    Err(e) => notify(&app, e, true),
                }
            }
        });
    }
    {
        let c = ctrl.clone();
        let w = ui.as_weak();
        ui.on_save_current_page(move |title, body| {
            if let Some(app) = w.upgrade() {
                if app.get_current_page_locked() {
                    notify(
                        &app,
                        "Esta página está bloqueada. Clique em 'Desbloquear' antes de editar.",
                        true,
                    );
                    return;
                }
                if title.trim().is_empty() {
                    notify(&app, "Informe um título para a página.", true);
                    return;
                }
                let pgid = app.get_current_page_id().to_string();
                match c
                    .borrow()
                    .db
                    .update_page(&pgid, Some(title.trim()), Some(body.as_str()))
                {
                    Ok(_) => notify(&app, "Página salva com sucesso!", false),
                    Err(e) => notify(&app, e, true),
                }
                c.borrow_mut().refresh_all(&app);
            }
        });
    }
    {
        let c = ctrl.clone();
        let w = ui.as_weak();
        ui.on_toggle_current_page_lock(move || {
            if let Some(app) = w.upgrade() {
                let pgid = app.get_current_page_id().to_string();
                let next = !app.get_current_page_locked();
                if let Ok(pg) = c.borrow().db.set_page_locked(&pgid, next) {
                    app.set_current_page_locked(pg.is_locked);
                    notify(
                        &app,
                        if next { "Página bloqueada." } else { "Página desbloqueada." },
                        false,
                    );
                }
                c.borrow_mut().refresh_all(&app);
            }
        });
    }
    {
        let c = ctrl.clone();
        let w = ui.as_weak();
        ui.on_toggle_current_page_archive(move || {
            if let Some(app) = w.upgrade() {
                let pgid = app.get_current_page_id().to_string();
                let next = !app.get_current_page_archived();
                let _ = c.borrow().db.set_page_archived(&pgid, next);
                c.borrow_mut().refresh_all(&app);
            }
        });
    }
    {
        let c = ctrl.clone();
        let w = ui.as_weak();
        ui.on_delete_current_page(move || {
            if let Some(app) = w.upgrade() {
                let pgid = app.get_current_page_id().to_string();
                let _ = c.borrow().db.delete_page(&pgid);
                app.set_current_page_id("".into());
                let mut guard = c.borrow_mut();
                guard.save_kv("ui_page_id", "");
                guard.refresh_all(&app);
                notify(&app, "Página excluída.", false);
            }
        });
    }

    {
        let c = ctrl.clone();
        let w = ui.as_weak();
        ui.on_export_data(move || {
            let Some(app) = w.upgrade() else { return };
            let db = &c.borrow().db;
            let dir = nexo::db::default_data_dir().join("exports");
            let file = dir.join(format!("nexo-export-{}.json", chrono::Local::now().format("%Y-%m-%d_%H%M%S")));
            let res = db.export_json().and_then(|v| {
                std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
                std::fs::write(&file, serde_json::to_vec_pretty(&v).map_err(|e| e.to_string())?).map_err(|e| e.to_string())
            });
            let res = res.and_then(|()| std::fs::write(file.with_extension("csv"), db.export_issues_csv()?).map_err(|e| e.to_string()));
            match res {
                Ok(()) => notify(&app, &format!("Exportado (JSON + CSV) em {}", dir.display()), false),
                Err(e) => notify(&app, &format!("Falha ao exportar: {e}"), true),
            }
        });
    }
    {
        let c = ctrl.clone();
        let w = ui.as_weak();
        ui.on_import_csv(move || {
            let Some(app) = w.upgrade() else { return };
            let file = nexo::db::default_data_dir().join("imports").join("importar.csv");
            let pid = app.get_current_project_id().to_string();
            let msg = match std::fs::read_to_string(&file) {
                Err(_) => (format!("Coloque o CSV em {} e clique de novo.", file.display()), true),
                Ok(csv) => match c.borrow().db.import_issues_csv(&pid, &csv, true) {
                    Ok((n, e)) if e.is_empty() => (format!("{n} itens importados no projeto atual (nomes repetidos foram ignorados)."), false),
                    Ok((n, e)) => (format!("{n} importados, {} com erro. Primeiro: {}", e.len(), e[0]), true),
                    Err(e) => (format!("Falha ao importar: {e}"), true),
                },
            };
            notify(&app, &msg.0, msg.1);
            c.borrow_mut().refresh_all(&app);
        });
    }
    {
        let w = ui.as_weak();
        let db_path = ctrl.borrow().db.path.clone();
        ui.on_import_plane(move |url, slug, key| {
            let (w, db_path) = (w.clone(), db_path.clone());
            let (url, slug, key) = (url.to_string(), slug.to_string(), key.to_string());
            // Rede lenta: roda em outra thread, com a própria conexão SQLite (WAL permite).
            std::thread::spawn(move || {
                let say = |w: &slint::Weak<AppWindow>, msg: String, err: bool, done: bool| {
                    let w = w.clone();
                    let _ = slint::invoke_from_event_loop(move || {
                        if let Some(app) = w.upgrade() {
                            notify(&app, msg, err);
                            if done {
                                app.set_plane_busy(false);
                                app.invoke_check_external_updates();
                            }
                        }
                    });
                };
                let res = Db::open(&db_path).and_then(|db| {
                    let w2 = w.clone();
                    nexo::plane_import::import_from_plane(&db, &url, &slug, &key, &move |m| say(&w2, m.to_string(), false, false))
                });
                match res {
                    Ok(r) => {
                        let mut m = format!("Importado do Plane: {} projeto(s), {} itens, {} comentários ({} já existiam).", r.projects, r.issues, r.comments, r.skipped);
                        if let Some(first) = r.warnings.first() {
                            m.push_str(&format!(" {} aviso(s), ex.: {first}", r.warnings.len()));
                        }
                        say(&w, m, !r.warnings.is_empty(), true);
                    }
                    Err(e) => say(&w, format!("Falha ao importar do Plane: {e}"), true, true),
                }
            });
        });
    }
    {
        let c = ctrl.clone();
        let w = ui.as_weak();
        ui.on_backup_now(move || {
            let Some(app) = w.upgrade() else { return };
            match c.borrow().db.backup_daily() {
                Ok(Some(p)) => notify(&app, &format!("Backup salvo em {}", p.display()), false),
                Ok(None) => notify(&app, "O backup de hoje já existe.", false),
                Err(e) => notify(&app, &format!("Falha no backup: {e}"), true),
            }
        });
    }

    // API Key & Command Palette (Ctrl+K)
    {
        let c = ctrl.clone();
        let w = ui.as_weak();
        ui.on_regenerate_api_key(move || {
            if let Some(app) = w.upgrade() {
                if c.borrow().db.regenerate_api_key().is_ok() {
                    notify(&app, "Nova X-API-Key gerada!", false);
                }
                c.borrow_mut().refresh_all(&app);
            }
        });
    }
    {
        let c = ctrl.clone();
        let w = ui.as_weak();
        ui.on_update_palette_query(move |q| {
            if let Some(app) = w.upgrade() {
                c.borrow().populate_palette(&app, q.as_str());
            }
        });
    }
    {
        let c = ctrl.clone();
        let w = ui.as_weak();
        ui.on_activate_palette_item(move |kind, id| {
            if let Some(app) = w.upgrade() {
                match kind.as_str() {
                    "action" => match id.as_str() {
                        "create_issue" => app.invoke_open_create_issue("".into()),
                        "create_project" => {
                            app.set_modal_proj_name("".into());
                            app.set_modal_proj_ident("".into());
                            app.set_modal_proj_desc("".into());
                            app.set_modal_proj_error("".into());
                            app.set_modal_proj_name_err(false);
                            app.set_modal_proj_ident_err(false);
                            app.set_modal_proj_ident_manual(false);
                            app.set_create_project_modal_open(true);
                        }
                        "create_page" => {
                            app.invoke_set_screen("pages".into());
                            app.invoke_create_new_page();
                        }
                        "toggle_layout" => {
                            let next = match app.get_layout_mode().as_str() {
                                "list" => "kanban",
                                "kanban" => "spreadsheet",
                                "spreadsheet" => "calendar",
                                _ => "list",
                            };
                            app.invoke_set_layout_mode(next.into());
                            app.invoke_set_screen("issues".into());
                        }
                        "toggle_theme" => app.invoke_toggle_theme(),
                        "go_home" => app.invoke_set_screen("home".into()),
                        "go_mcp" => {
                            app.invoke_set_settings_tab("mcp".into());
                            app.invoke_set_screen("settings".into());
                        }
                        _ => {}
                    },
                    "issue" => {
                        if let Ok(iss) = c.borrow().db.get_issue(id.as_str()) {
                            app.set_current_project_id(iss.project_id.clone().into());
                            app.set_active_screen("issues".into());
                            {
                                let mut guard = c.borrow_mut();
                                guard.save_kv("ui_project_id", &iss.project_id);
                                guard.save_kv("ui_screen", "issues");
                                guard.refresh_all(&app);
                            }
                            c.borrow().populate_peek(&app, id.as_str());
                        }
                    }
                    "page" => {
                        if let Ok(pg) = c.borrow().db.get_page(id.as_str()) {
                            if let Some(ref pid) = pg.project_id {
                                app.set_current_project_id(pid.clone().into());
                                c.borrow_mut().save_kv("ui_project_id", pid);
                            }
                            app.set_active_screen("pages".into());
                            app.set_current_page_id(pg.id.clone().into());
                            app.set_current_page_title(pg.name.into());
                            app.set_current_page_body(pg.description_html.into());
                            app.set_current_page_locked(pg.is_locked);
                            let mut guard = c.borrow_mut();
                            guard.save_kv("ui_screen", "pages");
                            guard.save_kv("ui_page_id", &pg.id);
                            guard.refresh_all(&app);
                        }
                    }
                    _ => {}
                }
            }
        });
    }
    {
        let c = ctrl.clone();
        let w = ui.as_weak();
        ui.on_check_external_updates(move || {
            if let Some(app) = w.upgrade() {
                // Persiste tamanho lógico da janela caso o usuário tenha redimensionado
                let sf = app.window().scale_factor().max(0.5);
                let phys = app.window().size();
                let lw = (phys.width as f32 / sf).round() as u32;
                let lh = (phys.height as f32 / sf).round() as u32;
                if lw >= 760 && lh >= 480 && c.borrow().last_win_size != (lw, lh) {
                    let mut guard = c.borrow_mut();
                    guard.last_win_size = (lw, lh);
                    guard.save_kv("ui_win_w", &lw.to_string());
                    guard.save_kv("ui_win_h", &lh.to_string());
                }

                let current_v = c.borrow().db.data_version();
                let last_v = c.borrow().last_data_version;
                if current_v != last_v {
                    c.borrow_mut().refresh_all(&app);
                }
            }
        });
    }

    if args.iter().any(|a| a == "--smoke-ui") {
        slint::Timer::single_shot(std::time::Duration::from_millis(400), || {
            let _ = slint::quit_event_loop();
        });
    }

    #[cfg(windows)]
    {
        const KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
        let reg = |args: &[&str]| std::process::Command::new("reg").args(args).creation_flags(0x0800_0000).output().map(|o| o.status.success()).unwrap_or(false);
        use std::os::windows::process::CommandExt;
        ui.set_autostart_supported(true);
        ui.set_autostart(reg(&["query", KEY, "/v", "Nexo"]));
        let w = ui.as_weak();
        ui.on_set_autostart(move |on| {
            let exe = std::env::current_exe().map(|p| format!("\"{}\" --tray", p.display())).unwrap_or_default();
            let ok = if on { reg(&["add", KEY, "/v", "Nexo", "/t", "REG_SZ", "/d", &exe, "/f"]) } else { reg(&["delete", KEY, "/v", "Nexo", "/f"]) };
            if let Some(app) = w.upgrade() {
                if ok { app.set_autostart(on); } else { notify(&app, "Não foi possível alterar a inicialização automática.", true); }
            }
        });
    }
    ui.on_quit_app(|| { let _ = slint::quit_event_loop(); });
    {
        let c = ctrl.clone();
        let w = ui.as_weak();
        ui.on_hide_to_tray(move || {
            let _ = c.borrow().db.set_kv("tray_hint_shown", "1");
            if let Some(app) = w.upgrade() { let _ = app.hide(); }
        });
    }
    // shortcut: bandeja só no Windows (no Linux faltam gtk/appindicator para compilar); lá, fechar a janela encerra o app.
    #[cfg(windows)]
    {
        use tray_icon::{menu::{Menu, MenuEvent, MenuItem}, Icon, MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
        let open = MenuItem::new("Abrir Nexo", true, None);
        let quit = MenuItem::new("Sair", true, None);
        let menu = Menu::new();
        let _ = menu.append_items(&[&open, &quit]);
        // O ícone vem do recurso 1 embutido no .exe (assets/app.rc).
        let tray = Icon::from_resource(1, Some((32, 32))).ok().and_then(|icon| {
            TrayIconBuilder::new().with_menu(Box::new(menu)).with_menu_on_left_click(false).with_tooltip("Nexo").with_icon(icon).build().ok()
        });
        if tray.is_some() {
            // Com a bandeja ativa, fechar a janela só a esconde: API e MCP continuam no ar.
            // Na primeira vez, em vez de esconder em silêncio, pergunta (o aviso fica registrado no banco).
            let (c, w2) = (ctrl.clone(), ui.as_weak());
            ui.window().on_close_requested(move || {
                if c.borrow().db.get_kv("tray_hint_shown").is_some() {
                    return slint::CloseRequestResponse::HideWindow;
                }
                if let Some(u) = w2.upgrade() { u.set_tray_hint_open(true); }
                slint::CloseRequestResponse::KeepWindowShown
            });
            let w = ui.as_weak();
            let (open_id, quit_id) = (open.id().clone(), quit.id().clone());
            let poll = slint::Timer::default();
            poll.start(slint::TimerMode::Repeated, std::time::Duration::from_millis(150), move || {
                let show = || if let Some(u) = w.upgrade() { let _ = u.show(); };
                while let Ok(e) = MenuEvent::receiver().try_recv() {
                    if e.id == open_id { show(); } else if e.id == quit_id { let _ = slint::quit_event_loop(); }
                }
                while let Ok(e) = TrayIconEvent::receiver().try_recv() {
                    if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = e { show(); }
                }
            });
            // --tray (usado na inicialização com o Windows): começa só na bandeja, sem abrir a janela.
            if !args.iter().any(|a| a == "--tray") {
                ui.show().expect("Erro ao exibir a janela");
            }
            slint::run_event_loop_until_quit().expect("Erro ao executar loop da interface Slint");
            drop(tray);
            return;
        }
    }
    ui.run().expect("Erro ao executar loop da interface Slint");
}

#[cfg(test)]
mod cal_tests {
    #[test]
    fn calendar_grid_starts_on_sunday_and_wraps_years() {
        let today = chrono::NaiveDate::from_ymd_opt(2026, 12, 2).unwrap();
        let (title, days, undated) = super::build_calendar(&[], 0, today);
        assert_eq!(title, "Dezembro de 2026");
        assert_eq!(days.len(), 42);
        // 01/12/2026 é terça: a grade começa em 29/11 (domingo)
        assert_eq!((days[0].day, days[0].in_month), (29, false));
        assert!(days[3].today && days[3].day == 2);
        assert_eq!(undated, 0);
        assert_eq!(super::build_calendar(&[], 1, today).0, "Janeiro de 2027");
        assert_eq!(super::build_calendar(&[], -12, today).0, "Dezembro de 2025");
    }
}

#[cfg(test)]
mod ui_tests {
    use super::*;
    use slint::Model;

    fn app() -> (AppWindow, Rc<RefCell<UiController>>) {
        // cada teste roda em sua própria thread; o backend de teste é por thread e dispensa janela/display
        i_slint_backend_testing::init_no_event_loop();
        let ctrl = UiController {
            db: Db::open_in_memory().unwrap(),
            collapsed_states: HashSet::new(),
            last_data_version: 0,
            last_win_size: (0, 0),
            actual_port: 43110,
            cal_offset: 0,
        };
        (AppWindow::new().unwrap(), Rc::new(RefCell::new(ctrl)))
    }

    fn mk(db: &Db, pid: &str, name: &str, due: Option<&str>) -> nexo::db::Issue {
        db.create_issue(CreateIssueInput { project_id: pid.into(), name: name.into(), target_date: due.map(Into::into), ..Default::default() }).unwrap()
    }

    #[test]
    fn hex_colors_fall_back_to_brand_blue() {
        let blue = Color::from_rgb_u8(0x3F, 0x76, 0xFF);
        assert_eq!(parse_hex_color("#204AE3"), Color::from_rgb_u8(0x20, 0x4A, 0xE3));
        assert_eq!(parse_hex_color("  ff0000 "), Color::from_rgb_u8(255, 0, 0));
        for bad in ["", "#abc", "#12345", "#gggggg", "#1234567", "azul"] {
            assert_eq!(parse_hex_color(bad), blue, "{bad}");
        }
    }

    #[test]
    fn small_formatters() {
        assert_eq!(short_time("2026-12-04T09:19:14.478Z"), "2026-12-04 09:19");
        assert_eq!(short_time("2026-12-04"), "2026-12-04");
        assert_eq!((progress(0, 0), progress(-1, -5), progress(5, 10), progress(20, 10)), (0.0, 0.0, 0.5, 1.0));
        assert_eq!(date_range_br(Some("2026-01-05"), Some("2026-01-19")), "05/01/2026 – 19/01/2026");
        assert_eq!(date_range_br(Some("2026-01-05"), None), "desde 05/01/2026");
        assert_eq!(date_range_br(None, Some("2026-01-19")), "até 19/01/2026");
        assert_eq!(date_range_br(None, None), "");
    }

    #[test]
    fn mcp_snippet_is_valid_json_with_port_and_key() {
        let v: serde_json::Value = serde_json::from_str(&build_mcp_json_snippet(43110, "nexo_abc")).unwrap();
        assert_eq!(v["mcpServers"]["nexo-http"]["url"], "http://127.0.0.1:43110/mcp");
        assert_eq!(v["mcpServers"]["nexo-http"]["headers"]["X-API-Key"], "nexo_abc");
        assert!(v["mcpServers"]["nexo-stdio"]["command"].as_str().unwrap().contains("nexo-mcp"));
    }

    #[test]
    fn burndown_and_path_scaling() {
        let pt = |ideal: f64, remaining: Option<f64>| BurndownPoint { date: String::new(), ideal, remaining };
        assert_eq!(burndown_paths(&[]), (String::new(), String::new()));
        assert_eq!(burndown_paths(&[pt(0.0, Some(0.0)), pt(0.0, Some(0.0))]), (String::new(), String::new()), "sem escopo não desenha");
        let (ideal, actual) = burndown_paths(&[pt(10.0, Some(10.0)), pt(5.0, Some(8.0)), pt(0.0, None)]);
        assert_eq!(ideal, "M 0.00 0.00 L 50.00 50.00 L 100.00 100.00");
        assert_eq!(actual, "M 0.00 0.00 L 50.00 20.00", "dias futuros ficam fora da linha real");
        assert_eq!(burndown_paths(&[pt(4.0, Some(4.0)), pt(2.0, None)]).1, "", "um ponto só não faz linha");
        assert_eq!(scale_path("M 0.00 0.00 L 50.00 100.00", 200.0, 40.0), "M 0.0 0.0 L 100.0 40.0");
        assert_eq!(scale_path("", 10.0, 10.0), "");
    }

    #[test]
    fn issue_row_formats_labels_dates_and_fallbacks() {
        let (_, c) = app();
        let db = &c.borrow().db;
        let pid = db.list_projects(false).unwrap()[0].id.clone();
        let l1 = db.create_label(&pid, "bug", "#ff0000", "", None).unwrap().id;
        let l2 = db.create_label(&pid, "ux", "#00ff00", "", None).unwrap().id;
        let l3 = db.create_label(&pid, "api", "#0000ff", "", None).unwrap().id;
        let i = db.create_issue(CreateIssueInput { project_id: pid.clone(), name: "Com etiquetas".into(), target_date: Some("2030-05-09".into()), labels: Some(vec![l1, l2, l3]), ..Default::default() }).unwrap();
        let u = to_ui_issue(&db.get_issue(&i.id).unwrap());
        assert!(u.has_label && u.label_name.ends_with("+2"), "{}", u.label_name);
        assert_eq!(u.due_date, "09/05/2030");
        let plain = to_ui_issue(&mk(db, &pid, "Sem nada", None));
        assert!(!plain.has_label);
        assert_eq!((plain.label_name.as_str(), plain.due_date.as_str(), plain.estimate.as_str()), ("", "", ""));
        assert_eq!(plain.label_color, Color::from_rgb_u8(0x00, 0x9F, 0xF5));
    }

    #[test]
    fn calendar_places_items_by_due_date_and_counts_undated() {
        let (_, c) = app();
        let db = &c.borrow().db;
        let pid = db.list_projects(false).unwrap()[0].id.clone();
        mk(db, &pid, "No dia 15", Some("2026-12-15"));
        mk(db, &pid, "Também 15", Some("2026-12-15"));
        mk(db, &pid, "Fim de nov", Some("2026-11-30")); // aparece na 1ª linha da grade de dezembro
        mk(db, &pid, "Sem prazo", None);
        let all = db.list_issues(&IssueFilter { project_id: Some(pid), ..Default::default() }).unwrap();
        let today = chrono::NaiveDate::from_ymd_opt(2026, 12, 2).unwrap();
        let (_, days, undated) = build_calendar(&all, 0, today);
        let at = |d: usize| days[d].items.iter().map(|i| i.title.to_string()).collect::<Vec<_>>();
        assert_eq!(days.iter().filter(|d| d.in_month).count(), 31);
        assert_eq!(days.iter().find(|d| d.in_month && d.day == 15).unwrap().items.row_count(), 2);
        assert_eq!(at(1), ["Fim de nov"], "30/11 é o 2º dia da grade (domingo 29/11 primeiro)");
        let sem_prazo = all.iter().filter(|i| i.target_date.is_none()).count() as i32;
        assert!(sem_prazo >= 1 && undated == sem_prazo, "{undated} x {sem_prazo}"); // o workspace novo já traz itens de exemplo
        // outro mês: nenhum desses itens aparece
        let (_, jan, _) = build_calendar(&all, 1, today);
        assert!(jan.iter().all(|d| d.items.row_count() == 0 || d.day == 1));
    }

    #[test]
    fn refresh_all_fills_dashboard_projects_and_urls() {
        let (ui, c) = app();
        let (pid, key) = {
            let b = c.borrow();
            let pid = b.db.list_projects(false).unwrap()[0].id.clone();
            mk(&b.db, &pid, "Atrasado", Some("2000-01-01"));
            mk(&b.db, &pid, "Normal", None);
            (pid, b.db.get_settings().api_key)
        };
        c.borrow_mut().refresh_all(&ui);
        assert_eq!(ui.get_workspace_name().to_string(), c.borrow().db.get_workspace().name);
        assert!(ui.get_stat_total() >= 2 && ui.get_stat_overdue() >= 1 && ui.get_stat_open() >= 2);
        assert!(ui.get_projects().row_count() >= 1);
        assert_eq!(ui.get_current_project_id().to_string(), pid, "seleciona o primeiro projeto");
        assert!(ui.get_recent_issues().iter().any(|i| i.title == "Atrasado"));
        assert_eq!(ui.get_api_key().to_string(), key);
        assert_eq!(ui.get_api_base_url().to_string(), "http://127.0.0.1:43110/api/v1");
        assert_eq!(ui.get_mcp_http_url().to_string(), "http://127.0.0.1:43110/mcp");
        assert!(ui.get_mcp_json_config().contains("43110"));

        // projeto atual que deixou de existir: volta para o primeiro
        ui.set_current_project_id("sumiu".into());
        c.borrow_mut().refresh_all(&ui);
        assert_eq!(ui.get_current_project_id().to_string(), pid);
    }

    #[test]
    fn refresh_all_works_on_empty_workspace() {
        let (ui, c) = app();
        let ids: Vec<String> = c.borrow().db.list_projects(false).unwrap().into_iter().map(|p| p.id).collect();
        for id in ids {
            c.borrow().db.delete_project(&id).unwrap();
        }
        c.borrow_mut().refresh_all(&ui);
        assert_eq!(ui.get_projects().row_count(), 0);
        assert_eq!(ui.get_current_project_id().to_string(), "");
        assert_eq!(ui.get_stat_total(), 0);
    }

    #[test]
    fn command_palette_filters_actions_issues_and_pages() {
        let (ui, c) = app();
        let b = c.borrow();
        let pid = b.db.list_projects(false).unwrap()[0].id.clone();
        mk(&b.db, &pid, "Corrigir relatório mensal", None);
        b.db.create_page(None, None, "Manual de relatórios", "<p>texto</p>").unwrap();
        let items = |q: &str| -> Vec<(String, String)> {
            b.populate_palette(&ui, q);
            ui.get_palette_items().iter().map(|i| (i.kind.to_string(), i.title.to_string())).collect()
        };
        let all = items("");
        assert_eq!(all.iter().filter(|(k, _)| k == "action").count(), 7);
        assert!(all.iter().any(|(k, t)| k == "issue" && t.contains("relatório")));
        assert!(all.iter().any(|(k, t)| k == "page" && t.contains("Manual")));
        // filtra por ação (sem diferenciar maiúsculas) e esconde o resto
        let criar = items("CRIAR");
        assert_eq!(criar.iter().filter(|(k, _)| k == "action").count(), 3, "{criar:?}");
        assert!(criar.iter().all(|(k, _)| k == "action"));
        // busca por texto do item e da página
        let rel = items("relatório");
        assert!(rel.iter().any(|(k, _)| k == "issue") && !rel.iter().any(|(k, _)| k == "action"), "{rel:?}");
        assert!(items("zzzinexistente").is_empty());
        // não explode com caracteres especiais de busca
        let _ = items("\"'*(");
    }
}
