use chrono::Utc;
use rusqlite::{params, Connection, OptionalExtension, Result as SqlResult};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use uuid::Uuid;

/// Lê NEXO_<nome>, aceitando o antigo PLANE_<nome> de instalações anteriores ao rename.
pub fn env_var(name: &str) -> Option<String> {
    std::env::var(format!("NEXO_{name}"))
        .or_else(|_| std::env::var(format!("PLANE_{name}")))
        .ok()
}

pub fn default_data_dir() -> PathBuf {
    if let Some(custom) = env_var("DATA_DIR") {
        return PathBuf::from(custom);
    }
    if Path::new("portable.flag").exists() || Path::new("data").is_dir() {
        return PathBuf::from("data");
    }
    // (pasta nova, pasta do antigo "Nexo"): reaproveita a antiga se só ela existir
    #[cfg(target_os = "windows")]
    let dirs = std::env::var("LOCALAPPDATA")
        .ok()
        .map(|b| (PathBuf::from(&b).join("Nexo"), PathBuf::from(&b).join("Nexo")));
    #[cfg(not(target_os = "windows"))]
    let dirs = std::env::var("HOME").ok().map(|h| {
        let base = PathBuf::from(h).join(".local/share");
        (base.join("nexo"), base.join("nexo"))
    });
    match dirs {
        Some((new, old)) if !new.exists() && old.exists() => old,
        Some((new, _)) => new,
        None => PathBuf::from("data"),
    }
}

pub fn default_db_path() -> PathBuf {
    if let Some(p) = env_var("DB_PATH") {
        return PathBuf::from(p);
    }
    let dir = default_data_dir();
    let (new, old) = (dir.join("nexo.db"), dir.join("plane.db"));
    if !new.exists() && old.exists() { old } else { new }
}

fn now_iso() -> String {
    Utc::now().format("%Y-%m-%dT%H:%M:%S%.3fZ").to_string()
}

pub fn strip_html(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut in_tag = false;
    for c in s.chars() {
        match c {
            '<' => in_tag = true,
            '>' => {
                in_tag = false;
                out.push(' ');
            }
            _ if !in_tag => out.push(c),
            _ => {}
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UserInfo {
    pub id: String,
    pub username: String,
    pub email: String,
    pub display_name: String,
    pub first_name: String,
    pub last_name: String,
    pub user_timezone: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkspaceInfo {
    pub id: String,
    pub name: String,
    pub slug: String,
    pub timezone: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppSettings {
    pub theme: String,
    pub api_key: String,
    pub http_port: u16,
    pub workspace_slug: String,
    pub db_path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Project {
    pub id: String,
    pub workspace: String,
    pub name: String,
    pub identifier: String,
    pub description: String,
    pub emoji: String,
    pub default_state: Option<String>,
    pub estimate_system: String,
    pub total_issues: i64,
    pub open_issues: i64,
    pub archived_at: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct State {
    pub id: String,
    pub project_id: String,
    pub name: String,
    pub color: String,
    pub group: String,
    pub sequence: f64,
    pub default: bool,
    pub description: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Label {
    pub id: String,
    pub project_id: String,
    pub name: String,
    pub color: String,
    pub description: String,
    pub parent: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Issue {
    pub id: String,
    pub project_id: String,
    pub project_identifier: String,
    pub sequence_id: i64,
    pub key: String,
    pub parent: Option<String>,
    pub state: String,
    pub state_name: String,
    pub state_color: String,
    pub state_group: String,
    pub name: String,
    pub description_html: String,
    pub description_stripped: String,
    pub priority: String,
    pub start_date: Option<String>,
    pub target_date: Option<String>,
    pub sort_order: f64,
    pub labels: Vec<String>,
    pub label_names: Vec<String>,
    pub label_colors: Vec<String>,
    pub sub_issues_count: i64,
    pub estimate_point: Option<String>,
    pub cycle_id: Option<String>,
    pub cycle_name: Option<String>,
    pub module_ids: Vec<String>,
    pub module_names: Vec<String>,
    /// Tem relação `blocked_by` com item ainda aberto (ícone de alerta no card).
    pub is_blocked: bool,
    pub completed_at: Option<String>,
    pub archived_at: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct IssueFilter {
    pub project_id: Option<String>,
    pub state_id: Option<String>,
    pub state_group: Option<String>,
    pub priority: Option<String>,
    pub label_id: Option<String>,
    pub parent_id: Option<String>,
    pub cycle_id: Option<String>,
    pub module_id: Option<String>,
    pub search: Option<String>,
    pub pql: Option<String>,
    pub include_archived: bool,
    pub only_archived: bool,
    pub order_by: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct CreateIssueInput {
    pub project_id: String,
    pub name: String,
    pub description_html: Option<String>,
    pub state: Option<String>,
    pub priority: Option<String>,
    pub start_date: Option<String>,
    pub target_date: Option<String>,
    pub parent: Option<String>,
    pub labels: Option<Vec<String>>,
    pub estimate_point: Option<String>,
    pub cycle: Option<String>,
    pub modules: Option<Vec<String>>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct UpdateIssueInput {
    pub name: Option<String>,
    pub description_html: Option<String>,
    pub state: Option<String>,
    pub priority: Option<String>,
    pub start_date: Option<Option<String>>,
    pub target_date: Option<Option<String>>,
    pub parent: Option<Option<String>>,
    pub sort_order: Option<f64>,
    pub labels: Option<Vec<String>>,
    pub archived: Option<bool>,
    pub estimate_point: Option<Option<String>>,
    pub cycle: Option<Option<String>>,
    pub modules: Option<Vec<String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Cycle {
    pub id: String,
    pub project_id: String,
    pub name: String,
    pub description: String,
    pub start_date: Option<String>,
    pub end_date: Option<String>,
    /// draft (sem datas) | upcoming | current | completed
    pub status: String,
    pub archived_at: Option<String>,
    pub total_issues: i64,
    pub completed_issues: i64,
    pub started_issues: i64,
    pub pending_issues: i64,
    pub cancelled_issues: i64,
    pub total_points: f64,
    pub completed_points: f64,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Module {
    pub id: String,
    pub project_id: String,
    pub name: String,
    pub description: String,
    /// backlog | planned | in-progress | paused | completed | cancelled
    pub status: String,
    pub start_date: Option<String>,
    pub target_date: Option<String>,
    pub archived_at: Option<String>,
    pub total_issues: i64,
    pub completed_issues: i64,
    pub started_issues: i64,
    pub pending_issues: i64,
    pub cancelled_issues: i64,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BurndownPoint {
    pub date: String,
    pub ideal: f64,
    /// None para dias futuros.
    pub remaining: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Relation {
    pub id: String,
    pub issue_id: String,
    pub related_issue_id: String,
    pub related_key: String,
    pub related_name: String,
    pub related_state_group: String,
    pub related_state_color: String,
    /// Tipo visto a partir de `issue_id` (ex.: blocking, blocked_by).
    pub relation_type: String,
    pub created_at: String,
}

pub const CYCLE_STATUSES: [&str; 4] = ["current", "upcoming", "draft", "completed"];
pub const MODULE_STATUSES: [&str; 6] = ["backlog", "planned", "in-progress", "paused", "completed", "cancelled"];
pub const ESTIMATE_SYSTEMS: [&str; 5] = ["none", "fibonacci", "linear", "squares", "tshirt"];
/// Tipos gravados (lado canônico) e seus inversos, como no Plane.
const RELATION_PAIRS: [(&str, &str); 6] = [
    ("blocked_by", "blocking"),
    ("relates_to", "relates_to"),
    ("duplicate", "duplicate"),
    ("start_before", "start_after"),
    ("finish_before", "finish_after"),
    ("implemented_by", "implements"),
];

pub fn estimate_values(system: &str) -> &'static [&'static str] {
    match system {
        "fibonacci" => &["0", "1", "2", "3", "5", "8", "13"],
        "linear" => &["1", "2", "3", "4", "5", "6"],
        "squares" => &["1", "4", "9", "16", "25", "36"],
        "tshirt" => &["XS", "S", "M", "L", "XL", "XXL"],
        _ => &[],
    }
}

pub fn estimate_system_label_pt(system: &str) -> &'static str {
    match system {
        "fibonacci" => "Fibonacci (0, 1, 2, 3, 5, 8, 13)",
        "linear" => "Linear (1 a 6)",
        "squares" => "Quadrados (1, 4, 9 … 36)",
        "tshirt" => "Camiseta (XS a XXL)",
        _ => "Sem estimativa",
    }
}

pub fn relation_inverse(t: &str) -> Option<&'static str> {
    RELATION_PAIRS.iter().find_map(|(a, b)| {
        if *a == t {
            Some(*b)
        } else if *b == t {
            Some(*a)
        } else {
            None
        }
    })
}

pub fn relation_label_pt(t: &str) -> &'static str {
    match t {
        "blocked_by" => "Bloqueado por",
        "blocking" => "Bloqueando",
        "relates_to" => "Relacionado a",
        "duplicate" => "Duplicado de",
        "start_before" => "Começa antes de",
        "start_after" => "Começa depois de",
        "finish_before" => "Termina antes de",
        "finish_after" => "Termina depois de",
        "implemented_by" => "Implementado por",
        "implements" => "Implementa",
        _ => "Relação",
    }
}

pub fn module_status_label_pt(s: &str) -> &'static str {
    match s {
        "backlog" => "Backlog",
        "planned" => "Planejado",
        "in-progress" => "Em andamento",
        "paused" => "Pausado",
        "completed" => "Concluído",
        "cancelled" => "Cancelado",
        _ => "—",
    }
}

/// Data do CSV: vazia = sem data; aceita AAAA-MM-DD e DD/MM/AAAA (Excel pt-BR); devolve sempre ISO.
fn csv_date(v: &str) -> Result<Option<String>, String> {
    if v.is_empty() {
        return Ok(None);
    }
    ["%Y-%m-%d", "%d/%m/%Y"]
        .iter()
        .find_map(|f| chrono::NaiveDate::parse_from_str(v, f).ok())
        .map(|d| Some(d.format("%Y-%m-%d").to_string()))
        .ok_or_else(|| format!("data inválida '{v}' (use AAAA-MM-DD ou DD/MM/AAAA)"))
}

/// Parser CSV RFC 4180 (aspas, separadores e quebras de linha dentro de campos). Separador: vírgula ou ponto e vírgula.
fn parse_csv(src: &str) -> Vec<Vec<String>> {
    // O Excel em pt-BR exporta com ';': decide pelo cabeçalho (primeira linha).
    let first = src.lines().next().unwrap_or("");
    let delim = if first.matches(';').count() > first.matches(',').count() { ';' } else { ',' };
    let (mut rows, mut row, mut f, mut q) = (Vec::new(), Vec::new(), String::new(), false);
    let mut it = src.trim_start_matches('\u{feff}').chars().peekable();
    while let Some(c) = it.next() {
        match (c, q) {
            ('"', true) if it.peek() == Some(&'"') => { f.push('"'); it.next(); }
            ('"', _) => q = !q,
            (d, false) if d == delim => row.push(std::mem::take(&mut f)),
            ('\r', false) => {}
            ('\n', false) => { row.push(std::mem::take(&mut f)); rows.push(std::mem::take(&mut row)); }
            _ => f.push(c),
        }
    }
    if !f.is_empty() || !row.is_empty() { row.push(f); rows.push(row); }
    rows
}

fn today_local() -> String {
    chrono::Local::now().format("%Y-%m-%d").to_string()
}

fn cycle_status(start: Option<&str>, end: Option<&str>, today: &str) -> &'static str {
    match (start, end) {
        (Some(s), Some(_)) if today < s => "upcoming",
        (Some(_), Some(e)) if today > e => "completed",
        (Some(_), Some(_)) => "current",
        _ => "draft",
    }
}

fn clean_date(v: Option<String>) -> Option<String> {
    v.map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Comment {
    pub id: String,
    pub issue_id: String,
    pub project_id: String,
    pub actor_name: String,
    pub comment_html: String,
    pub comment_stripped: String,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Activity {
    pub id: String,
    pub issue_id: String,
    pub verb: String,
    pub field: Option<String>,
    pub old_value: Option<String>,
    pub new_value: Option<String>,
    pub comment: String,
    pub actor_name: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IssueLink {
    pub id: String,
    pub issue_id: String,
    pub title: String,
    pub url: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Page {
    pub id: String,
    pub workspace_id: String,
    pub project_id: Option<String>,
    pub parent_id: Option<String>,
    pub name: String,
    pub description_html: String,
    pub description_stripped: String,
    pub is_locked: bool,
    pub archived_at: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DashboardStats {
    pub total_projects: i64,
    pub total_issues: i64,
    pub open_issues: i64,
    pub started_issues: i64,
    pub completed_issues: i64,
    pub overdue_issues: i64,
    pub total_pages: i64,
}

pub struct Db {
    pub conn: Connection,
    pub path: PathBuf,
}

impl Db {
    pub fn open_default() -> Result<Self, String> {
        Self::open(&default_db_path())
    }

    pub fn open(path: &Path) -> Result<Self, String> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)
                    .map_err(|e| format!("Erro ao criar diretório de dados {:?}: {e}", parent))?;
            }
        }
        let conn = Connection::open(path)
            .map_err(|e| format!("Erro ao abrir banco SQLite {:?}: {e}", path))?;
        Self::configure_and_migrate(&conn)?;
        let db = Self {
            conn,
            path: path.to_path_buf(),
        };
        db.seed_if_empty().map_err(|e| format!("Erro no seed inicial: {e}"))?;
        db.rebuild_search_if_empty();
        Ok(db)
    }

    /// Banco com itens/páginas mas sem índice de busca (índice apagado, banco montado por script): reconstrói.
    /// shortcut: só reage a índice VAZIO; linhas soltas de um índice parcial não são detectadas (precisaria comparar por id).
    fn rebuild_search_if_empty(&self) {
        let n = |sql: &str| self.conn.query_row(sql, [], |r| r.get::<_, i64>(0)).unwrap_or(0);
        if n("SELECT COUNT(*) FROM issues_fts") == 0 && n("SELECT COUNT(*) FROM issues WHERE deleted_at IS NULL") > 0 {
            let _ = self.conn.execute(
                "INSERT INTO issues_fts (issue_id, project_id, issue_key, name, description_stripped)
                 SELECT i.id, i.project_id, p.identifier || '-' || i.sequence_id, i.name, i.description_stripped
                 FROM issues i JOIN projects p ON p.id = i.project_id WHERE i.deleted_at IS NULL",
                [],
            );
        }
        if n("SELECT COUNT(*) FROM pages_fts") == 0 && n("SELECT COUNT(*) FROM pages WHERE deleted_at IS NULL") > 0 {
            let _ = self.conn.execute(
                "INSERT INTO pages_fts (page_id, name, description_stripped) SELECT id, name, description_stripped FROM pages WHERE deleted_at IS NULL",
                [],
            );
        }
    }

    pub fn open_in_memory() -> Result<Self, String> {
        let conn = Connection::open_in_memory().map_err(|e| e.to_string())?;
        Self::configure_and_migrate(&conn)?;
        let db = Self {
            conn,
            path: PathBuf::from(":memory:"),
        };
        db.seed_if_empty().map_err(|e| e.to_string())?;
        Ok(db)
    }

    fn configure_and_migrate(conn: &Connection) -> Result<(), String> {
        conn.execute_batch(
            "
            PRAGMA journal_mode = WAL;
            PRAGMA synchronous = NORMAL;
            PRAGMA foreign_keys = ON;
            PRAGMA busy_timeout = 5000;
            PRAGMA temp_store = MEMORY;

            CREATE TABLE IF NOT EXISTS app_kv (
                key TEXT PRIMARY KEY,
                val TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS users (
                id TEXT PRIMARY KEY,
                username TEXT NOT NULL UNIQUE,
                email TEXT NOT NULL,
                display_name TEXT NOT NULL,
                first_name TEXT NOT NULL DEFAULT 'Usuário',
                last_name TEXT NOT NULL DEFAULT 'Local',
                user_timezone TEXT NOT NULL DEFAULT 'America/Sao_Paulo'
            );

            CREATE TABLE IF NOT EXISTS workspaces (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                slug TEXT NOT NULL UNIQUE,
                timezone TEXT NOT NULL DEFAULT 'America/Sao_Paulo',
                created_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS projects (
                id TEXT PRIMARY KEY,
                workspace_id TEXT NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
                name TEXT NOT NULL,
                identifier TEXT NOT NULL,
                description TEXT NOT NULL DEFAULT '',
                emoji TEXT NOT NULL DEFAULT 'APP',
                default_state_id TEXT,
                archived_at TEXT,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL,
                deleted_at TEXT
            );
            CREATE UNIQUE INDEX IF NOT EXISTS idx_projects_ident
                ON projects(workspace_id, identifier) WHERE deleted_at IS NULL;

            CREATE TABLE IF NOT EXISTS project_sequences (
                project_id TEXT PRIMARY KEY REFERENCES projects(id) ON DELETE CASCADE,
                last_sequence INTEGER NOT NULL DEFAULT 0
            );

            CREATE TABLE IF NOT EXISTS states (
                id TEXT PRIMARY KEY,
                project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
                name TEXT NOT NULL,
                color TEXT NOT NULL DEFAULT '#848890',
                state_group TEXT NOT NULL DEFAULT 'backlog'
                    CHECK (state_group IN ('backlog', 'unstarted', 'started', 'completed', 'cancelled', 'triage')),
                sequence REAL NOT NULL DEFAULT 15000.0,
                is_default INTEGER NOT NULL DEFAULT 0,
                description TEXT NOT NULL DEFAULT '',
                deleted_at TEXT
            );

            CREATE TABLE IF NOT EXISTS labels (
                id TEXT PRIMARY KEY,
                project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
                parent_id TEXT REFERENCES labels(id) ON DELETE SET NULL,
                name TEXT NOT NULL,
                color TEXT NOT NULL DEFAULT '#009FF5',
                description TEXT NOT NULL DEFAULT '',
                deleted_at TEXT
            );

            CREATE TABLE IF NOT EXISTS issues (
                id TEXT PRIMARY KEY,
                project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
                sequence_id INTEGER NOT NULL,
                parent_id TEXT REFERENCES issues(id) ON DELETE SET NULL,
                state_id TEXT NOT NULL REFERENCES states(id),
                name TEXT NOT NULL,
                description_html TEXT NOT NULL DEFAULT '',
                description_stripped TEXT NOT NULL DEFAULT '',
                priority TEXT NOT NULL DEFAULT 'none'
                    CHECK (priority IN ('urgent', 'high', 'medium', 'low', 'none')),
                start_date TEXT,
                target_date TEXT,
                sort_order REAL NOT NULL DEFAULT 65535.0,
                completed_at TEXT,
                archived_at TEXT,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL,
                deleted_at TEXT,
                UNIQUE(project_id, sequence_id)
            );
            CREATE INDEX IF NOT EXISTS idx_issues_proj_state ON issues(project_id, state_id, sort_order) WHERE deleted_at IS NULL;

            CREATE VIRTUAL TABLE IF NOT EXISTS issues_fts USING fts5(
                issue_id UNINDEXED,
                project_id UNINDEXED,
                issue_key,
                name,
                description_stripped,
                tokenize = 'unicode61 remove_diacritics 2'
            );

            CREATE TABLE IF NOT EXISTS issue_labels (
                issue_id TEXT NOT NULL REFERENCES issues(id) ON DELETE CASCADE,
                label_id TEXT NOT NULL REFERENCES labels(id) ON DELETE CASCADE,
                PRIMARY KEY (issue_id, label_id)
            );

            CREATE TABLE IF NOT EXISTS issue_comments (
                id TEXT PRIMARY KEY,
                project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
                issue_id TEXT NOT NULL REFERENCES issues(id) ON DELETE CASCADE,
                actor_name TEXT NOT NULL DEFAULT 'Você',
                comment_html TEXT NOT NULL,
                comment_stripped TEXT NOT NULL,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL,
                deleted_at TEXT
            );

            CREATE TABLE IF NOT EXISTS issue_activities (
                id TEXT PRIMARY KEY,
                project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
                issue_id TEXT NOT NULL REFERENCES issues(id) ON DELETE CASCADE,
                verb TEXT NOT NULL,
                field TEXT,
                old_value TEXT,
                new_value TEXT,
                comment TEXT NOT NULL,
                actor_name TEXT NOT NULL DEFAULT 'Você',
                created_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS issue_links (
                id TEXT PRIMARY KEY,
                project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
                issue_id TEXT NOT NULL REFERENCES issues(id) ON DELETE CASCADE,
                title TEXT NOT NULL DEFAULT '',
                url TEXT NOT NULL,
                created_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS pages (
                id TEXT PRIMARY KEY,
                workspace_id TEXT NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
                project_id TEXT REFERENCES projects(id) ON DELETE CASCADE,
                parent_id TEXT REFERENCES pages(id) ON DELETE SET NULL,
                name TEXT NOT NULL,
                description_html TEXT NOT NULL DEFAULT '',
                description_stripped TEXT NOT NULL DEFAULT '',
                is_locked INTEGER NOT NULL DEFAULT 0,
                archived_at TEXT,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL,
                deleted_at TEXT
            );

            CREATE VIRTUAL TABLE IF NOT EXISTS pages_fts USING fts5(
                page_id UNINDEXED,
                name,
                description_stripped,
                tokenize = 'unicode61 remove_diacritics 2'
            );

            CREATE TABLE IF NOT EXISTS cycles (
                id TEXT PRIMARY KEY,
                project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
                name TEXT NOT NULL,
                description TEXT NOT NULL DEFAULT '',
                start_date TEXT,
                end_date TEXT,
                archived_at TEXT,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL,
                deleted_at TEXT
            );

            -- No Plane um item pertence a no máximo um ciclo
            CREATE TABLE IF NOT EXISTS cycle_issues (
                issue_id TEXT PRIMARY KEY REFERENCES issues(id) ON DELETE CASCADE,
                cycle_id TEXT NOT NULL REFERENCES cycles(id) ON DELETE CASCADE
            );

            CREATE TABLE IF NOT EXISTS modules (
                id TEXT PRIMARY KEY,
                project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
                name TEXT NOT NULL,
                description TEXT NOT NULL DEFAULT '',
                status TEXT NOT NULL DEFAULT 'planned'
                    CHECK (status IN ('backlog', 'planned', 'in-progress', 'paused', 'completed', 'cancelled')),
                start_date TEXT,
                target_date TEXT,
                archived_at TEXT,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL,
                deleted_at TEXT
            );

            CREATE TABLE IF NOT EXISTS module_issues (
                module_id TEXT NOT NULL REFERENCES modules(id) ON DELETE CASCADE,
                issue_id TEXT NOT NULL REFERENCES issues(id) ON DELETE CASCADE,
                PRIMARY KEY (module_id, issue_id)
            );

            CREATE TABLE IF NOT EXISTS issue_relations (
                id TEXT PRIMARY KEY,
                project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
                issue_id TEXT NOT NULL REFERENCES issues(id) ON DELETE CASCADE,
                related_issue_id TEXT NOT NULL REFERENCES issues(id) ON DELETE CASCADE,
                relation_type TEXT NOT NULL
                    CHECK (relation_type IN ('blocked_by', 'relates_to', 'duplicate', 'start_before', 'finish_before', 'implemented_by')),
                created_at TEXT NOT NULL,
                UNIQUE (issue_id, related_issue_id)
            );
            CREATE INDEX IF NOT EXISTS idx_issue_relations_related ON issue_relations(related_issue_id);
            ",
        )
        .map_err(|e| format!("Falha na migração SQLite: {e}"))?;

        // Colunas novas em bancos já existentes (CREATE TABLE IF NOT EXISTS não as acrescenta)
        for (table, col, ddl) in [
            ("projects", "estimate_system", "ALTER TABLE projects ADD COLUMN estimate_system TEXT NOT NULL DEFAULT 'none'"),
            ("issues", "estimate_point", "ALTER TABLE issues ADD COLUMN estimate_point TEXT"),
        ] {
            let exists: bool = conn
                .query_row(
                    &format!("SELECT COUNT(*) FROM pragma_table_info('{table}') WHERE name = ?1"),
                    params![col],
                    |r| r.get::<_, i64>(0),
                )
                .map(|n| n > 0)
                .unwrap_or(false);
            if !exists {
                conn.execute_batch(ddl).map_err(|e| format!("Falha na migração SQLite: {e}"))?;
            }
        }
        Ok(())
    }

    pub fn data_version(&self) -> i64 {
        self.conn
            .query_row("PRAGMA data_version", [], |r| r.get(0))
            .unwrap_or(0)
    }

    fn seed_if_empty(&self) -> SqlResult<()> {
        let count: i64 = self.conn.query_row("SELECT COUNT(*) FROM workspaces", [], |r| r.get(0))?;
        if count > 0 {
            return Ok(());
        }
        let now = now_iso();
        let user_id = Uuid::new_v4().to_string();
        let ws_id = Uuid::new_v4().to_string();
        let api_key = format!("nexo_{}", &Uuid::new_v4().simple().to_string()[..16]);

        self.conn.execute(
            "INSERT INTO users (id, username, email, display_name, first_name, last_name) VALUES (?1, 'local', 'voce@nexo.local', 'Você', 'Usuário', 'Local')",
            params![user_id],
        )?;
        self.conn.execute(
            "INSERT INTO workspaces (id, name, slug, created_at) VALUES (?1, 'Meu Workspace', 'local', ?2)",
            params![ws_id, now],
        )?;
        self.conn.execute("INSERT INTO app_kv (key, val) VALUES ('theme', 'dark')", [])?;
        self.conn.execute("INSERT INTO app_kv (key, val) VALUES ('api_key', ?1)", params![api_key])?;
        self.conn.execute("INSERT INTO app_kv (key, val) VALUES ('http_port', '43110')", [])?;

        // Provisiona um projeto inicial pronto para uso
        let proj = self
            .create_project("Produto Principal", "APP", "Projeto inicial do Nexo", "APP")
            .expect("seed project");
        let states = self.list_states(&proj.id)?;
        let st_todo = states.iter().find(|s| s.group == "unstarted").map(|s| s.id.clone());
        let st_prog = states.iter().find(|s| s.group == "started").map(|s| s.id.clone());
        let st_done = states.iter().find(|s| s.group == "completed").map(|s| s.id.clone());

        let lbl_feat = self.create_label(&proj.id, "Funcionalidade", "#009FF5", "", None).expect("lbl");
        let lbl_bug = self.create_label(&proj.id, "Correção", "#E7413C", "", None).expect("lbl");
        let lbl_ui = self.create_label(&proj.id, "Interface", "#9900EF", "", None).expect("lbl");
        let _ = self.create_label(&proj.id, "Performance", "#00D084", "", None);

        let _ = self.create_issue(CreateIssueInput {
            project_id: proj.id.clone(),
            name: "Configurar fluxo de trabalho e estados do projeto".into(),
            description_html: Some("Personalize colunas do Kanban, etiquetas e atalhos rápidos (Ctrl+K).".into()),
            state: st_done,
            priority: Some("medium".into()),
            labels: Some(vec![lbl_ui.id.clone()]),
            ..Default::default()
        });
        let parent = self
            .create_issue(CreateIssueInput {
                project_id: proj.id.clone(),
                name: "Integrar agentes de IA via servidor MCP nativo".into(),
                description_html: Some(
                    "Conecte Claude, Cursor, VS Code ou Antigravity ao binário `nexo-mcp` via stdio ou `http://127.0.0.1:43110/mcp`.".into(),
                ),
                state: st_prog,
                priority: Some("urgent".into()),
                target_date: Some(today_local()),
                labels: Some(vec![lbl_feat.id.clone()]),
                ..Default::default()
            })
            .expect("seed parent issue");
        let _ = self.create_issue(CreateIssueInput {
            project_id: proj.id.clone(),
            name: "Testar busca instantânea com Ctrl+K (FTS5)".into(),
            description_html: Some("Pressione Ctrl+K em qualquer tela para buscar itens, páginas ou trocar o tema.".into()),
            state: st_todo.clone(),
            priority: Some("high".into()),
            parent: Some(parent.id),
            labels: Some(vec![lbl_feat.id]),
            ..Default::default()
        });
        let _ = self.create_issue(CreateIssueInput {
            project_id: proj.id.clone(),
            name: "Revisar atalhos de teclado e modo escuro/claro".into(),
            description_html: Some("Paleta baseada nos tokens oficiais Propel do Plane com fontes Inter e IBM Plex Mono.".into()),
            state: st_todo,
            priority: Some("low".into()),
            labels: Some(vec![lbl_bug.id, lbl_ui.id]),
            ..Default::default()
        });

        let _ = self.create_page(
            Some(&proj.id),
            None,
            "Guia Rápido — Nexo",
            "# Bem-vindo ao Nexo\n\nEsta edição roda **100% nativa em Rust + Slint + SQLite (WAL + FTS5)**, sem navegador e com consumo mínimo de memória.\n\n## Recursos Principais\n- **Lista & Kanban** agrupados por estado com edição rápida no painel lateral (Peek)\n- **Command Palette (`Ctrl+K`)** com busca textual instantânea\n- **API REST v1** em `http://127.0.0.1:43110/api/v1/`\n- **Servidor MCP** embutido (`nexo-mcp` stdio + `http://127.0.0.1:43110/mcp`)",
        );
        Ok(())
    }

    /// Cópia consistente do banco em `<dados>/backups/nexo-AAAA-MM-DD.db`, no máx. uma por dia; mantém as 7 mais recentes.
    pub fn backup_daily(&self) -> Result<Option<PathBuf>, String> {
        if self.path.as_os_str() == ":memory:" {
            return Ok(None);
        }
        let dir = self.path.parent().unwrap_or(Path::new(".")).join("backups");
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let dest = dir.join(format!("nexo-{}.db", today_local()));
        if dest.exists() {
            return Ok(None);
        }
        self.conn
            .execute("VACUUM INTO ?1", params![dest.to_string_lossy()])
            .map_err(|e| e.to_string())?;
        let mut old: Vec<_> = std::fs::read_dir(&dir)
            .map_err(|e| e.to_string())?
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("nexo-") && n.ends_with(".db")))
            .collect();
        old.sort();
        let excess = old.len().saturating_sub(7);
        for p in old.into_iter().take(excess) {
            let _ = std::fs::remove_file(p);
        }
        Ok(Some(dest))
    }

    /// Despeja todas as tabelas reais (sem FTS/sqlite_*) como `{tabela: [linhas]}`.
    pub fn export_json(&self) -> Result<serde_json::Value, String> {
        use rusqlite::types::ValueRef;
        let mut st = self
            .conn
            .prepare("SELECT name FROM sqlite_master WHERE type='table' AND name NOT LIKE 'sqlite_%' AND name NOT LIKE '%\\_fts%' ESCAPE '\\' ORDER BY name")
            .map_err(|e| e.to_string())?;
        let names: Vec<String> = st.query_map([], |r| r.get(0)).map_err(|e| e.to_string())?.flatten().collect();
        let mut out = serde_json::Map::new();
        for t in names {
            let mut q = self.conn.prepare(&format!("SELECT * FROM \"{t}\"")).map_err(|e| e.to_string())?;
            let cols: Vec<String> = q.column_names().iter().map(|c| c.to_string()).collect();
            let rows = q
                .query_map([], |r| {
                    let mut o = serde_json::Map::new();
                    for (i, c) in cols.iter().enumerate() {
                        o.insert(c.clone(), match r.get_ref(i)? {
                            ValueRef::Null => serde_json::Value::Null,
                            ValueRef::Integer(n) => n.into(),
                            ValueRef::Real(f) => f.into(),
                            ValueRef::Text(b) => String::from_utf8_lossy(b).into_owned().into(),
                            ValueRef::Blob(_) => serde_json::Value::Null,
                        });
                    }
                    Ok(serde_json::Value::Object(o))
                })
                .map_err(|e| e.to_string())?
                .flatten()
                .collect();
            out.insert(t, serde_json::Value::Array(rows));
        }
        Ok(serde_json::Value::Object(out))
    }

    /// Itens de trabalho em CSV (RFC 4180), uma linha por item.
    pub fn export_issues_csv(&self) -> Result<String, String> {
        let esc = |v: &str| {
            // prefixo ' evita injeção de fórmula ao abrir no Excel
            let v = if v.starts_with(['=', '+', '-', '@']) { format!("'{v}") } else { v.to_string() };
            format!("\"{}\"", v.replace('"', "\"\""))
        };
        let mut out = String::from("chave,nome,estado,prioridade,etiquetas,estimativa,ciclo,inicio,vencimento,descricao\r\n");
        for i in self.list_issues(&IssueFilter::default())? {
            let row = [
                i.key, i.name, i.state_name, i.priority, i.label_names.join("; "),
                i.estimate_point.unwrap_or_default(), i.cycle_name.unwrap_or_default(),
                i.start_date.unwrap_or_default(), i.target_date.unwrap_or_default(), i.description_stripped,
            ];
            out.push_str(&row.iter().map(|c| esc(c)).collect::<Vec<_>>().join(","));
            out.push_str("\r\n");
        }
        Ok(out)
    }

    /// Importa itens de um CSV (cabeçalho obrigatório; só `nome` é obrigatório). Linhas inválidas são
    /// reportadas em `erros` sem abortar as demais. Estado: por nome (senão o padrão). Etiquetas: por nome, criadas se faltarem.
    pub fn import_issues_csv(&self, project_id: &str, csv: &str, skip_existing: bool) -> Result<(usize, Vec<String>), String> {
        let rows = parse_csv(csv);
        let head: Vec<String> = rows.first().ok_or("CSV vazio")?.iter().map(|h| h.trim().to_lowercase()).collect();
        let col = |names: &[&str]| head.iter().position(|h| names.contains(&h.as_str()));
        let (c_name, c_state, c_prio) = (col(&["nome", "name", "title", "titulo", "título"]), col(&["estado", "state"]), col(&["prioridade", "priority"]));
        let (c_labels, c_start, c_due, c_desc) = (
            col(&["etiquetas", "labels"]), col(&["inicio", "início", "start_date"]),
            col(&["vencimento", "target_date"]), col(&["descricao", "descrição", "description"]),
        );
        let c_name = c_name.ok_or("O CSV precisa de uma coluna 'nome'")?;
        self.get_project(project_id)?;
        let mut labels = self.list_labels(project_id).map_err(|e| e.to_string())?;
        let mut known: std::collections::HashSet<String> = if skip_existing {
            self.list_issues(&IssueFilter { project_id: Some(project_id.into()), ..Default::default() })?
                .into_iter().map(|i| i.name.trim().to_lowercase()).collect()
        } else {
            Default::default()
        };
        let (mut ok, mut erros) = (0, Vec::new());
        for (n, row) in rows.iter().enumerate().skip(1) {
            let cell = |c: Option<usize>| {
                let v = c.and_then(|i| row.get(i)).map(|v| v.trim()).unwrap_or("");
                // desfaz o prefixo anti-fórmula aplicado na exportação
                match v.strip_prefix('\'') { Some(r) if r.starts_with(['=', '+', '-', '@']) => r, _ => v }.to_string()
            };
            if row.iter().all(|c| c.trim().is_empty()) {
                continue;
            }
            if skip_existing && !known.insert(cell(Some(c_name)).to_lowercase()) {
                continue;
            }
            let mut label_ids = Vec::new();
            for name in cell(c_labels).split(';').map(str::trim).filter(|l| !l.is_empty()) {
                let id = match labels.iter().find(|l| l.name.eq_ignore_ascii_case(name)) {
                    Some(l) => l.id.clone(),
                    None => match self.create_label(project_id, name, "#6b7280", "", None) {
                        Ok(l) => { let id = l.id.clone(); labels.push(l); id }
                        Err(e) => { erros.push(format!("linha {}: etiqueta '{name}': {e}", n + 1)); continue; }
                    },
                };
                label_ids.push(id);
            }
            let prio = cell(c_prio).to_lowercase();
            let prio = match prio.as_str() {
                "urgente" => "urgent", "alta" => "high", "média" | "media" => "medium", "baixa" => "low", "nenhuma" => "none", p => p,
            }.to_string();
            let opt = |v: String| (!v.is_empty()).then_some(v);
            let (start, due) = match (csv_date(&cell(c_start)), csv_date(&cell(c_due))) {
                (Ok(s), Ok(d)) => (s, d),
                (Err(e), _) | (_, Err(e)) => { erros.push(format!("linha {}: {e}", n + 1)); continue; }
            };
            let r = self.create_issue(CreateIssueInput {
                project_id: project_id.into(),
                name: cell(Some(c_name)),
                description_html: opt(cell(c_desc)).map(|d| format!("<p>{}</p>", d.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;"))),
                state: opt(cell(c_state)),
                priority: opt(prio),
                start_date: start,
                target_date: due,
                labels: Some(label_ids),
                ..Default::default()
            });
            match r { Ok(_) => ok += 1, Err(e) => erros.push(format!("linha {}: {e}", n + 1)) }
        }
        Ok((ok, erros))
    }

    pub fn get_kv(&self, key: &str) -> Option<String> {
        self.conn
            .query_row("SELECT val FROM app_kv WHERE key = ?1", params![key], |r| r.get(0))
            .optional()
            .ok()
            .flatten()
    }

    pub fn set_kv(&self, key: &str, val: &str) -> Result<(), String> {
        self.conn
            .execute(
                "INSERT INTO app_kv (key, val) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET val = excluded.val",
                params![key, val],
            )
            .map(|_| ())
            .map_err(|e| e.to_string())
    }

    pub fn get_settings(&self) -> AppSettings {
        let ws = self.get_workspace();
        AppSettings {
            theme: self.get_kv("theme").unwrap_or_else(|| "dark".into()),
            api_key: self.get_kv("api_key").unwrap_or_default(),
            http_port: self
                .get_kv("http_port")
                .and_then(|s| s.parse().ok())
                .unwrap_or(43110),
            workspace_slug: ws.slug,
            db_path: self.path.display().to_string(),
        }
    }

    pub fn regenerate_api_key(&self) -> Result<String, String> {
        let key = format!("nexo_{}", &Uuid::new_v4().simple().to_string()[..20]);
        self.set_kv("api_key", &key)?;
        Ok(key)
    }

    pub fn validate_api_key(&self, candidate: &str) -> bool {
        let expected = self.get_kv("api_key").unwrap_or_default();
        !expected.is_empty() && candidate.trim() == expected
    }

    pub fn get_me(&self) -> UserInfo {
        self.conn
            .query_row(
                "SELECT id, username, email, display_name, first_name, last_name, user_timezone FROM users LIMIT 1",
                [],
                |r| {
                    Ok(UserInfo {
                        id: r.get(0)?,
                        username: r.get(1)?,
                        email: r.get(2)?,
                        display_name: r.get(3)?,
                        first_name: r.get(4)?,
                        last_name: r.get(5)?,
                        user_timezone: r.get(6)?,
                    })
                },
            )
            .expect("local user exists")
    }

    pub fn get_workspace(&self) -> WorkspaceInfo {
        self.conn
            .query_row(
                "SELECT id, name, slug, timezone FROM workspaces ORDER BY created_at ASC LIMIT 1",
                [],
                |r| {
                    Ok(WorkspaceInfo {
                        id: r.get(0)?,
                        name: r.get(1)?,
                        slug: r.get(2)?,
                        timezone: r.get(3)?,
                    })
                },
            )
            .expect("default workspace exists")
    }

    pub fn dashboard_stats(&self) -> DashboardStats {
        let today = today_local();
        let total_projects = self
            .conn
            .query_row("SELECT COUNT(*) FROM projects WHERE deleted_at IS NULL AND archived_at IS NULL", [], |r| r.get(0))
            .unwrap_or(0);
        let total_issues = self
            .conn
            .query_row("SELECT COUNT(*) FROM issues WHERE deleted_at IS NULL AND archived_at IS NULL", [], |r| r.get(0))
            .unwrap_or(0);
        let open_issues = self
            .conn
            .query_row(
                "SELECT COUNT(*) FROM issues i JOIN states s ON s.id = i.state_id
                 WHERE i.deleted_at IS NULL AND i.archived_at IS NULL AND s.state_group IN ('backlog', 'unstarted', 'started')",
                [],
                |r| r.get(0),
            )
            .unwrap_or(0);
        let started_issues = self
            .conn
            .query_row(
                "SELECT COUNT(*) FROM issues i JOIN states s ON s.id = i.state_id
                 WHERE i.deleted_at IS NULL AND i.archived_at IS NULL AND s.state_group = 'started'",
                [],
                |r| r.get(0),
            )
            .unwrap_or(0);
        let completed_issues = self
            .conn
            .query_row(
                "SELECT COUNT(*) FROM issues i JOIN states s ON s.id = i.state_id
                 WHERE i.deleted_at IS NULL AND i.archived_at IS NULL AND s.state_group = 'completed'",
                [],
                |r| r.get(0),
            )
            .unwrap_or(0);
        let overdue_issues = self
            .conn
            .query_row(
                "SELECT COUNT(*) FROM issues i JOIN states s ON s.id = i.state_id
                 WHERE i.deleted_at IS NULL AND i.archived_at IS NULL
                   AND s.state_group IN ('backlog', 'unstarted', 'started')
                   AND i.target_date IS NOT NULL AND i.target_date != '' AND i.target_date < ?1",
                params![today],
                |r| r.get(0),
            )
            .unwrap_or(0);
        let total_pages = self
            .conn
            .query_row("SELECT COUNT(*) FROM pages WHERE deleted_at IS NULL AND archived_at IS NULL", [], |r| r.get(0))
            .unwrap_or(0);
        DashboardStats {
            total_projects,
            total_issues,
            open_issues,
            started_issues,
            completed_issues,
            overdue_issues,
            total_pages,
        }
    }

    // ---------------- PROJETOS ----------------

    pub fn list_projects(&self, include_archived: bool) -> SqlResult<Vec<Project>> {
        let mut stmt = self.conn.prepare(
            "SELECT p.id, p.workspace_id, p.name, p.identifier, p.description, p.emoji, p.default_state_id,
                    p.archived_at, p.created_at, p.updated_at, p.estimate_system,
                    (SELECT COUNT(*) FROM issues i WHERE i.project_id = p.id AND i.deleted_at IS NULL AND i.archived_at IS NULL),
                    (SELECT COUNT(*) FROM issues i JOIN states s ON s.id = i.state_id
                     WHERE i.project_id = p.id AND i.deleted_at IS NULL AND i.archived_at IS NULL
                       AND s.state_group IN ('backlog', 'unstarted', 'started'))
             FROM projects p
             WHERE p.deleted_at IS NULL AND (?1 = 1 OR p.archived_at IS NULL)
             ORDER BY p.created_at ASC",
        )?;
        let rows = stmt.query_map(params![i32::from(include_archived)], |r| {
            Ok(Project {
                id: r.get(0)?,
                workspace: r.get(1)?,
                name: r.get(2)?,
                identifier: r.get(3)?,
                description: r.get(4)?,
                emoji: r.get(5)?,
                default_state: r.get(6)?,
                archived_at: r.get(7)?,
                created_at: r.get(8)?,
                updated_at: r.get(9)?,
                estimate_system: r.get(10)?,
                total_issues: r.get(11)?,
                open_issues: r.get(12)?,
            })
        })?;
        rows.collect()
    }

    pub fn get_project(&self, project_id: &str) -> Result<Project, String> {
        self.list_projects(true)
            .map_err(|e| e.to_string())?
            .into_iter()
            .find(|p| p.id == project_id || p.identifier.eq_ignore_ascii_case(project_id))
            .ok_or_else(|| "Projeto não encontrado".into())
    }

    pub fn create_project(&self, name: &str, identifier: &str, description: &str, emoji: &str) -> Result<Project, String> {
        let name = name.trim();
        if name.is_empty() {
            return Err("O nome do projeto é obrigatório.".into());
        }
        let ident: String = identifier
            .trim()
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '_')
            .collect::<String>()
            .to_uppercase();
        if ident.len() < 2 || ident.len() > 10 {
            return Err("A sigla do projeto deve ter entre 2 e 10 letras ou números (ex.: WEB).".into());
        }
        let ws = self.get_workspace();
        let id = Uuid::new_v4().to_string();
        let now = now_iso();
        let emoji = if emoji.trim().is_empty() { ident.as_str() } else { emoji.trim() };

        self.conn
            .execute(
                "INSERT INTO projects (id, workspace_id, name, identifier, description, emoji, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7)",
                params![id, ws.id, name, ident, description.trim(), emoji, now],
            )
            .map_err(|e| {
                if e.to_string().contains("UNIQUE") {
                    format!("Já existe um projeto com a sigla '{ident}'. Escolha outra sigla.")
                } else {
                    format!("Não foi possível criar o projeto: {e}")
                }
            })?;
        self.conn
            .execute("INSERT INTO project_sequences (project_id, last_sequence) VALUES (?1, 0)", params![id])
            .map_err(|e| e.to_string())?;

        // 5 estados padrão idênticos à estrutura do Plane (em pt-BR)
        let default_states = [
            ("Backlog", "#848890", "backlog", 15000.0, false),
            ("A Fazer", "#3F76FF", "unstarted", 25000.0, true),
            ("Em Andamento", "#CE8509", "started", 35000.0, false),
            ("Concluído", "#3B9C4D", "completed", 45000.0, false),
            ("Cancelado", "#76829D", "cancelled", 55000.0, false),
        ];
        let mut default_state_id = None;
        for (sname, scolor, sgroup, seq, is_def) in default_states {
            let sid = Uuid::new_v4().to_string();
            if is_def {
                default_state_id = Some(sid.clone());
            }
            self.conn
                .execute(
                    "INSERT INTO states (id, project_id, name, color, state_group, sequence, is_default)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                    params![sid, id, sname, scolor, sgroup, seq, i32::from(is_def)],
                )
                .map_err(|e| e.to_string())?;
        }
        if let Some(ref ds) = default_state_id {
            let _ = self.conn.execute(
                "UPDATE projects SET default_state_id = ?1 WHERE id = ?2",
                params![ds, id],
            );
        }
        self.get_project(&id)
    }

    pub fn update_project(
        &self,
        project_id: &str,
        name: Option<&str>,
        description: Option<&str>,
        emoji: Option<&str>,
        archived: Option<bool>,
    ) -> Result<Project, String> {
        let cur = self.get_project(project_id)?;
        let new_name = name.map(str::trim).filter(|s| !s.is_empty()).unwrap_or(&cur.name);
        let new_desc = description.unwrap_or(&cur.description);
        let new_emoji = emoji.map(str::trim).filter(|s| !s.is_empty()).unwrap_or(&cur.emoji);
        let now = now_iso();
        let new_arch = match archived {
            Some(true) => Some(now.clone()),
            Some(false) => None,
            None => cur.archived_at.clone(),
        };
        self.conn
            .execute(
                "UPDATE projects SET name = ?1, description = ?2, emoji = ?3, archived_at = ?4, updated_at = ?5 WHERE id = ?6",
                params![new_name, new_desc, new_emoji, new_arch, now, cur.id],
            )
            .map_err(|e| e.to_string())?;
        self.get_project(&cur.id)
    }

    pub fn delete_project(&self, project_id: &str) -> Result<(), String> {
        let now = now_iso();
        // itens e páginas saem junto: sem isso continuam em busca, painel e itens recentes
        for sql in [
            "UPDATE projects SET deleted_at = ?1 WHERE id = ?2",
            "UPDATE issues SET deleted_at = ?1 WHERE project_id = ?2 AND deleted_at IS NULL",
            "UPDATE pages SET deleted_at = ?1 WHERE project_id = ?2 AND deleted_at IS NULL",
        ] {
            self.conn.execute(sql, params![now, project_id]).map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    // ---------------- ESTADOS & LABELS ----------------

    pub fn list_states(&self, project_id: &str) -> SqlResult<Vec<State>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, project_id, name, color, state_group, sequence, is_default, description
             FROM states WHERE project_id = ?1 AND deleted_at IS NULL AND state_group != 'triage'
             ORDER BY sequence ASC, name ASC",
        )?;
        let rows = stmt.query_map(params![project_id], |r| {
            Ok(State {
                id: r.get(0)?,
                project_id: r.get(1)?,
                name: r.get(2)?,
                color: r.get(3)?,
                group: r.get(4)?,
                sequence: r.get(5)?,
                default: r.get::<_, i32>(6)? != 0,
                description: r.get(7)?,
            })
        })?;
        rows.collect()
    }

    pub fn create_state(
        &self,
        project_id: &str,
        name: &str,
        color: &str,
        group: &str,
        is_default: bool,
    ) -> Result<State, String> {
        let name = name.trim();
        if name.is_empty() {
            return Err("Nome do estado é obrigatório.".into());
        }
        let valid_groups = ["backlog", "unstarted", "started", "completed", "cancelled"];
        let group = if valid_groups.contains(&group) { group } else { "unstarted" };
        let color = if color.trim().is_empty() { "#3F76FF" } else { color.trim() };
        let max_seq: f64 = self
            .conn
            .query_row(
                "SELECT COALESCE(MAX(sequence), 0) FROM states WHERE project_id = ?1 AND deleted_at IS NULL",
                params![project_id],
                |r| r.get(0),
            )
            .unwrap_or(55000.0);
        if is_default {
            let _ = self.conn.execute(
                "UPDATE states SET is_default = 0 WHERE project_id = ?1",
                params![project_id],
            );
        }
        let id = Uuid::new_v4().to_string();
        self.conn
            .execute(
                "INSERT INTO states (id, project_id, name, color, state_group, sequence, is_default)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![id, project_id, name, color, group, max_seq + 10000.0, i32::from(is_default)],
            )
            .map_err(|e| {
                if e.to_string().contains("UNIQUE") {
                    format!("Já existe um estado chamado '{name}' neste projeto.")
                } else {
                    format!("Erro ao criar estado: {e}")
                }
            })?;
        self.list_states(project_id)
            .map_err(|e| e.to_string())?
            .into_iter()
            .find(|s| s.id == id)
            .ok_or_else(|| "Erro ao ler estado criado".into())
    }

    pub fn update_state(
        &self,
        state_id: &str,
        name: Option<&str>,
        color: Option<&str>,
        group: Option<&str>,
        is_default: Option<bool>,
    ) -> Result<State, String> {
        let cur: State = self
            .conn
            .query_row(
                "SELECT id, project_id, name, color, state_group, sequence, is_default, description FROM states WHERE id = ?1 AND deleted_at IS NULL",
                params![state_id],
                |r| {
                    Ok(State {
                        id: r.get(0)?,
                        project_id: r.get(1)?,
                        name: r.get(2)?,
                        color: r.get(3)?,
                        group: r.get(4)?,
                        sequence: r.get(5)?,
                        default: r.get::<_, i32>(6)? != 0,
                        description: r.get(7)?,
                    })
                },
            )
            .map_err(|_| "Estado não encontrado".to_string())?;
        if is_default == Some(true) {
            let _ = self.conn.execute(
                "UPDATE states SET is_default = 0 WHERE project_id = ?1",
                params![cur.project_id],
            );
        }
        let n = name.map(str::trim).filter(|s| !s.is_empty()).unwrap_or(&cur.name);
        let c = color.map(str::trim).filter(|s| !s.is_empty()).unwrap_or(&cur.color);
        let g = group.unwrap_or(&cur.group);
        let d = is_default.unwrap_or(cur.default);
        self.conn
            .execute(
                "UPDATE states SET name = ?1, color = ?2, state_group = ?3, is_default = ?4 WHERE id = ?5",
                params![n, c, g, i32::from(d), state_id],
            )
            .map_err(|e| e.to_string())?;
        self.list_states(&cur.project_id)
            .map_err(|e| e.to_string())?
            .into_iter()
            .find(|s| s.id == state_id)
            .ok_or_else(|| "Estado não encontrado".into())
    }

    pub fn delete_state(&self, state_id: &str) -> Result<(), String> {
        let in_use: i64 = self
            .conn
            .query_row(
                "SELECT COUNT(*) FROM issues WHERE state_id = ?1 AND deleted_at IS NULL",
                params![state_id],
                |r| r.get(0),
            )
            .unwrap_or(0);
        if in_use > 0 {
            return Err("Não é possível excluir um estado que possui itens vinculados.".into());
        }
        self.conn
            .execute("UPDATE states SET deleted_at = ?1 WHERE id = ?2", params![now_iso(), state_id])
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn list_labels(&self, project_id: &str) -> SqlResult<Vec<Label>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, project_id, name, color, description, parent_id
             FROM labels WHERE project_id = ?1 AND deleted_at IS NULL ORDER BY name ASC",
        )?;
        let rows = stmt.query_map(params![project_id], |r| {
            Ok(Label {
                id: r.get(0)?,
                project_id: r.get(1)?,
                name: r.get(2)?,
                color: r.get(3)?,
                description: r.get(4)?,
                parent: r.get(5)?,
            })
        })?;
        rows.collect()
    }

    /// Nome de etiqueta já usado no projeto (sem diferenciar maiúsculas), ignorando `except_id`.
    fn label_name_taken(&self, project_id: &str, name: &str, except_id: &str) -> bool {
        self.conn
            .query_row(
                "SELECT 1 FROM labels WHERE project_id = ?1 AND deleted_at IS NULL AND id != ?3 AND lower(name) = lower(?2)",
                params![project_id, name, except_id],
                |_| Ok(()),
            )
            .is_ok()
    }

    pub fn create_label(
        &self,
        project_id: &str,
        name: &str,
        color: &str,
        description: &str,
        parent: Option<&str>,
    ) -> Result<Label, String> {
        let name = name.trim();
        if name.is_empty() {
            return Err("Nome da etiqueta é obrigatório.".into());
        }
        if self.label_name_taken(project_id, name, "") {
            return Err(format!("Já existe uma etiqueta chamada '{name}' neste projeto."));
        }
        let color = if color.trim().is_empty() { "#009FF5" } else { color.trim() };
        let id = Uuid::new_v4().to_string();
        self.conn
            .execute(
                "INSERT INTO labels (id, project_id, name, color, description, parent_id) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![id, project_id, name, color, description, parent],
            )
            .map_err(|e| {
                if e.to_string().contains("UNIQUE") {
                    format!("Já existe uma etiqueta chamada '{name}' neste projeto.")
                } else {
                    format!("Erro ao criar etiqueta: {e}")
                }
            })?;
        Ok(Label {
            id,
            project_id: project_id.into(),
            name: name.into(),
            color: color.into(),
            description: description.into(),
            parent: parent.map(Into::into),
        })
    }

    pub fn update_label(
        &self,
        label_id: &str,
        name: Option<&str>,
        color: Option<&str>,
        description: Option<&str>,
    ) -> Result<Label, String> {
        let cur: Label = self
            .conn
            .query_row(
                "SELECT id, project_id, name, color, description, parent_id FROM labels WHERE id = ?1 AND deleted_at IS NULL",
                params![label_id],
                |r| {
                    Ok(Label {
                        id: r.get(0)?,
                        project_id: r.get(1)?,
                        name: r.get(2)?,
                        color: r.get(3)?,
                        description: r.get(4)?,
                        parent: r.get(5)?,
                    })
                },
            )
            .map_err(|_| "Etiqueta não encontrada".to_string())?;
        let n = name.map(str::trim).filter(|s| !s.is_empty()).unwrap_or(&cur.name);
        let c = color.map(str::trim).filter(|s| !s.is_empty()).unwrap_or(&cur.color);
        let d = description.unwrap_or(&cur.description);
        if self.label_name_taken(&cur.project_id, n, &cur.id) {
            return Err(format!("Já existe uma etiqueta chamada '{n}' neste projeto."));
        }
        self.conn
            .execute(
                "UPDATE labels SET name = ?1, color = ?2, description = ?3 WHERE id = ?4",
                params![n, c, d, label_id],
            )
            .map_err(|e| e.to_string())?;
        Ok(Label {
            name: n.into(),
            color: c.into(),
            description: d.into(),
            ..cur
        })
    }

    pub fn delete_label(&self, label_id: &str) -> Result<(), String> {
        let _ = self.conn.execute("DELETE FROM issue_labels WHERE label_id = ?1", params![label_id]);
        self.conn
            .execute("UPDATE labels SET deleted_at = ?1 WHERE id = ?2", params![now_iso(), label_id])
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    // ---------------- WORK ITEMS (ISSUES) ----------------

    fn hydrate_issue_labels(&self, issue_id: &str) -> (Vec<String>, Vec<String>, Vec<String>) {
        let mut ids = Vec::new();
        let mut names = Vec::new();
        let mut colors = Vec::new();
        if let Ok(mut stmt) = self.conn.prepare(
            "SELECT l.id, l.name, l.color FROM issue_labels il
             JOIN labels l ON l.id = il.label_id
             WHERE il.issue_id = ?1 AND l.deleted_at IS NULL ORDER BY l.name ASC",
        ) {
            if let Ok(rows) = stmt.query_map(params![issue_id], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?))
            }) {
                for (i, n, c) in rows.flatten() {
                    ids.push(i);
                    names.push(n);
                    colors.push(c);
                }
            }
        }
        (ids, names, colors)
    }

    fn hydrate_issue_modules(&self, issue_id: &str) -> (Vec<String>, Vec<String>) {
        let mut ids = Vec::new();
        let mut names = Vec::new();
        if let Ok(mut stmt) = self.conn.prepare(
            "SELECT m.id, m.name FROM module_issues mi JOIN modules m ON m.id = mi.module_id
             WHERE mi.issue_id = ?1 AND m.deleted_at IS NULL ORDER BY m.name ASC",
        ) {
            if let Ok(rows) = stmt.query_map(params![issue_id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))) {
                for (i, n) in rows.flatten() {
                    ids.push(i);
                    names.push(n);
                }
            }
        }
        (ids, names)
    }

    pub fn list_issues(&self, filter: &IssueFilter) -> Result<Vec<Issue>, String> {
        let mut sql = String::from(
            "SELECT i.id, i.project_id, p.identifier, i.sequence_id, i.parent_id,
                    i.state_id, s.name, s.color, s.state_group,
                    i.name, i.description_html, i.description_stripped, i.priority,
                    i.start_date, i.target_date, i.sort_order, i.completed_at, i.archived_at,
                    i.created_at, i.updated_at,
                    (SELECT COUNT(*) FROM issues sub WHERE sub.parent_id = i.id AND sub.deleted_at IS NULL),
                    i.estimate_point,
                    (SELECT c.id FROM cycle_issues ci JOIN cycles c ON c.id = ci.cycle_id
                      WHERE ci.issue_id = i.id AND c.deleted_at IS NULL),
                    (SELECT c.name FROM cycle_issues ci JOIN cycles c ON c.id = ci.cycle_id
                      WHERE ci.issue_id = i.id AND c.deleted_at IS NULL),
                    EXISTS (SELECT 1 FROM issue_relations r
                             JOIN issues b ON b.id = r.related_issue_id AND b.deleted_at IS NULL
                             JOIN states bs ON bs.id = b.state_id
                            WHERE r.issue_id = i.id AND r.relation_type = 'blocked_by'
                              AND bs.state_group NOT IN ('completed', 'cancelled'))
             FROM issues i
             JOIN projects p ON p.id = i.project_id
             JOIN states s ON s.id = i.state_id
             WHERE i.deleted_at IS NULL AND p.deleted_at IS NULL",
        );
        let mut bind_vals: Vec<String> = Vec::new();

        if filter.only_archived {
            sql.push_str(" AND i.archived_at IS NOT NULL");
        } else if !filter.include_archived {
            sql.push_str(" AND i.archived_at IS NULL");
        }
        if let Some(ref pid) = filter.project_id {
            if !pid.is_empty() {
                bind_vals.push(pid.clone());
                sql.push_str(&format!(" AND i.project_id = ?{}", bind_vals.len()));
            }
        }
        if let Some(ref sid) = filter.state_id {
            if !sid.is_empty() {
                bind_vals.push(sid.clone());
                sql.push_str(&format!(" AND i.state_id = ?{}", bind_vals.len()));
            }
        }
        if let Some(ref sg) = filter.state_group {
            if !sg.is_empty() {
                bind_vals.push(sg.clone());
                sql.push_str(&format!(" AND s.state_group = ?{}", bind_vals.len()));
            }
        }
        if let Some(ref prio) = filter.priority {
            if !prio.is_empty() {
                bind_vals.push(prio.clone());
                sql.push_str(&format!(" AND i.priority = ?{}", bind_vals.len()));
            }
        }
        if let Some(ref lid) = filter.label_id {
            if !lid.is_empty() {
                bind_vals.push(lid.clone());
                sql.push_str(&format!(
                    " AND EXISTS (SELECT 1 FROM issue_labels il WHERE il.issue_id = i.id AND il.label_id = ?{})",
                    bind_vals.len()
                ));
            }
        }
        if let Some(ref par) = filter.parent_id {
            if !par.is_empty() {
                bind_vals.push(par.clone());
                sql.push_str(&format!(" AND i.parent_id = ?{}", bind_vals.len()));
            }
        }
        if let Some(ref cid) = filter.cycle_id {
            if !cid.is_empty() {
                bind_vals.push(cid.clone());
                sql.push_str(&format!(
                    " AND EXISTS (SELECT 1 FROM cycle_issues ci WHERE ci.issue_id = i.id AND ci.cycle_id = ?{})",
                    bind_vals.len()
                ));
            }
        }
        if let Some(ref mid) = filter.module_id {
            if !mid.is_empty() {
                bind_vals.push(mid.clone());
                sql.push_str(&format!(
                    " AND EXISTS (SELECT 1 FROM module_issues mi WHERE mi.issue_id = i.id AND mi.module_id = ?{})",
                    bind_vals.len()
                ));
            }
        }
        if let Some(ref q) = filter.search {
            let trimmed = q.trim();
            if !trimmed.is_empty() {
                let fts_query = build_fts_prefix_query(trimmed);
                if !fts_query.is_empty() {
                    bind_vals.push(fts_query);
                    sql.push_str(&format!(
                        " AND i.id IN (SELECT issue_id FROM issues_fts WHERE issues_fts MATCH ?{})",
                        bind_vals.len()
                    ));
                }
            }
        }
        if let Some(ref pql) = filter.pql {
            append_pql_clauses(pql, &mut sql, &mut bind_vals)?;
        }

        let order = match filter.order_by.as_deref() {
            Some("-created_at") => "i.created_at DESC",
            Some("created_at") => "i.created_at ASC",
            Some("-updated_at") => "i.updated_at DESC",
            Some("target_date") => "COALESCE(i.target_date, '9999-99-99') ASC, i.sort_order ASC",
            Some("-priority") | Some("priority") => {
                "CASE i.priority WHEN 'urgent' THEN 1 WHEN 'high' THEN 2 WHEN 'medium' THEN 3 WHEN 'low' THEN 4 ELSE 5 END ASC, i.sort_order ASC"
            }
            _ => "s.sequence ASC, i.sort_order ASC, i.created_at DESC",
        };
        sql.push_str(" ORDER BY ");
        sql.push_str(order);

        let mut stmt = self.conn.prepare(&sql).map_err(|e| e.to_string())?;
        let params_refs: Vec<&dyn rusqlite::ToSql> = bind_vals.iter().map(|v| v as &dyn rusqlite::ToSql).collect();
        let raw_rows = stmt
            .query_map(params_refs.as_slice(), |r| {
                let pident: String = r.get(2)?;
                let seq: i64 = r.get(3)?;
                Ok(Issue {
                    id: r.get(0)?,
                    project_id: r.get(1)?,
                    key: format!("{pident}-{seq}"),
                    project_identifier: pident,
                    sequence_id: seq,
                    parent: r.get(4)?,
                    state: r.get(5)?,
                    state_name: r.get(6)?,
                    state_color: r.get(7)?,
                    state_group: r.get(8)?,
                    name: r.get(9)?,
                    description_html: r.get(10)?,
                    description_stripped: r.get(11)?,
                    priority: r.get(12)?,
                    start_date: r.get(13)?,
                    target_date: r.get(14)?,
                    sort_order: r.get(15)?,
                    completed_at: r.get(16)?,
                    archived_at: r.get(17)?,
                    created_at: r.get(18)?,
                    updated_at: r.get(19)?,
                    sub_issues_count: r.get(20)?,
                    estimate_point: r.get(21)?,
                    cycle_id: r.get(22)?,
                    cycle_name: r.get(23)?,
                    is_blocked: r.get(24)?,
                    module_ids: Vec::new(),
                    module_names: Vec::new(),
                    labels: Vec::new(),
                    label_names: Vec::new(),
                    label_colors: Vec::new(),
                })
            })
            .map_err(|e| e.to_string())?;

        let mut out = Vec::new();
        for r in raw_rows {
            let mut issue = r.map_err(|e| e.to_string())?;
            let (lids, lnames, lcolors) = self.hydrate_issue_labels(&issue.id);
            issue.labels = lids;
            issue.label_names = lnames;
            issue.label_colors = lcolors;
            let (mids, mnames) = self.hydrate_issue_modules(&issue.id);
            issue.module_ids = mids;
            issue.module_names = mnames;
            out.push(issue);
        }
        Ok(out)
    }

    pub fn get_issue(&self, issue_id: &str) -> Result<Issue, String> {
        let all = self.list_issues(&IssueFilter {
            include_archived: true,
            ..Default::default()
        })?;
        all.into_iter()
            .find(|i| i.id == issue_id)
            .ok_or_else(|| "Item de trabalho não encontrado.".into())
    }

    pub fn get_issue_by_identifier(&self, key: &str) -> Result<Issue, String> {
        let key_upper = key.trim().to_uppercase();
        let all = self.list_issues(&IssueFilter {
            include_archived: true,
            ..Default::default()
        })?;
        all.into_iter()
            .find(|i| i.key.to_uppercase() == key_upper)
            .ok_or_else(|| format!("Item '{key}' não encontrado."))
    }

    pub fn create_issue(&self, input: CreateIssueInput) -> Result<Issue, String> {
        let title = input.name.trim();
        if title.is_empty() {
            return Err("O título do item é obrigatório.".into());
        }
        let proj = self.get_project(&input.project_id)?;
        let states = self.list_states(&proj.id).map_err(|e| e.to_string())?;
        let chosen_state = input
            .state
            .as_deref()
            .and_then(|sid| states.iter().find(|s| s.id == sid || s.name.eq_ignore_ascii_case(sid)))
            .or_else(|| states.iter().find(|s| s.default))
            .or_else(|| states.first())
            .ok_or_else(|| "Projeto sem estados configurados.".to_string())?;

        let valid_prios = ["urgent", "high", "medium", "low", "none"];
        let prio = input
            .priority
            .as_deref()
            .map(str::trim)
            .filter(|p| valid_prios.contains(p))
            .unwrap_or("none");

        let desc_html = input.description_html.unwrap_or_default();
        let desc_stripped = strip_html(&desc_html);
        let now = now_iso();
        let completed_at = if chosen_state.group == "completed" {
            Some(now.clone())
        } else {
            None
        };

        // Reserva e lê o número na MESMA instrução: com UPDATE e SELECT separados, outra conexão (API/MCP/janela)
        // podia incrementar no meio e as duas ficavam com o mesmo número (UNIQUE constraint failed).
        let seq: i64 = self
            .conn
            .query_row(
                // INSERT..ON CONFLICT: projeto sem linha em project_sequences (banco montado por script) continua do maior número usado
                "INSERT INTO project_sequences (project_id, last_sequence)
                 VALUES (?1, COALESCE((SELECT MAX(sequence_id) FROM issues WHERE project_id = ?1), 0) + 1)
                 ON CONFLICT(project_id) DO UPDATE SET last_sequence = last_sequence + 1
                 RETURNING last_sequence",
                params![proj.id],
                |r| r.get(0),
            )
            .map_err(|e| e.to_string())?;

        let max_order: f64 = self
            .conn
            .query_row(
                "SELECT COALESCE(MAX(sort_order), 55535.0) FROM issues WHERE project_id = ?1 AND state_id = ?2 AND deleted_at IS NULL",
                params![proj.id, chosen_state.id],
                |r| r.get(0),
            )
            .unwrap_or(55535.0);

        let id = Uuid::new_v4().to_string();
        let start_date = input.start_date.filter(|s| !s.trim().is_empty());
        let target_date = input.target_date.filter(|s| !s.trim().is_empty());
        let parent = input.parent.filter(|s| !s.trim().is_empty());

        self.conn
            .execute(
                "INSERT INTO issues (
                    id, project_id, sequence_id, parent_id, state_id, name,
                    description_html, description_stripped, priority, start_date, target_date,
                    sort_order, completed_at, created_at, updated_at
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?14)",
                params![
                    id,
                    proj.id,
                    seq,
                    parent,
                    chosen_state.id,
                    title,
                    desc_html,
                    desc_stripped,
                    prio,
                    start_date,
                    target_date,
                    max_order + 10000.0,
                    completed_at,
                    now
                ],
            )
            .map_err(|e| e.to_string())?;

        let issue_key = format!("{}-{}", proj.identifier, seq);
        let _ = self.conn.execute(
            "INSERT INTO issues_fts (issue_id, project_id, issue_key, name, description_stripped) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![id, proj.id, issue_key, title, desc_stripped],
        );

        if let Some(labels) = input.labels {
            for lid in labels {
                let _ = self.conn.execute(
                    "INSERT OR IGNORE INTO issue_labels (issue_id, label_id) VALUES (?1, ?2)",
                    params![id, lid],
                );
            }
        }

        self.record_activity(&proj.id, &id, "created", None, None, None, "criou o item de trabalho");
        if let Some(pt) = input.estimate_point.filter(|p| !p.trim().is_empty()) {
            self.set_issue_estimate(&id, Some(&pt))?;
        }
        if let Some(cid) = input.cycle.filter(|c| !c.trim().is_empty()) {
            self.set_issue_cycle(&id, Some(&cid))?;
        }
        for mid in input.modules.unwrap_or_default() {
            self.set_issue_module(&id, &mid, true)?;
        }
        self.get_issue(&id)
    }

    pub fn update_issue(&self, issue_id: &str, input: UpdateIssueInput) -> Result<Issue, String> {
        let cur = self.get_issue(issue_id)?;
        let now = now_iso();

        let new_name = input
            .name
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(&cur.name)
            .to_string();

        let (new_desc_html, new_desc_stripped) = match input.description_html {
            Some(ref d) => (d.clone(), strip_html(d)),
            None => (cur.description_html.clone(), cur.description_stripped.clone()),
        };

        let states = self.list_states(&cur.project_id).map_err(|e| e.to_string())?;
        let new_state_obj = match input.state {
            Some(ref s) if !s.is_empty() => states
                .iter()
                .find(|st| st.id == *s || st.name.eq_ignore_ascii_case(s))
                .ok_or_else(|| "Estado inválido para este projeto.".to_string())?,
            _ => states
                .iter()
                .find(|st| st.id == cur.state)
                .ok_or_else(|| "Estado atual ausente.".to_string())?,
        };

        let valid_prios = ["urgent", "high", "medium", "low", "none"];
        let new_prio = input
            .priority
            .as_deref()
            .filter(|p| valid_prios.contains(p))
            .unwrap_or(&cur.priority)
            .to_string();

        let new_start = match input.start_date {
            Some(v) => v.filter(|s| !s.trim().is_empty()),
            None => cur.start_date.clone(),
        };
        let new_target = match input.target_date {
            Some(v) => v.filter(|s| !s.trim().is_empty()),
            None => cur.target_date.clone(),
        };
        let new_parent = match input.parent {
            Some(v) => v.filter(|s| !s.trim().is_empty() && s != issue_id),
            None => cur.parent.clone(),
        };
        // sobe pela cadeia de pais: se passar por este item, viraria um loop (limite evita laço em dados já ruins)
        let mut up = new_parent.clone();
        for _ in 0..1000 {
            let Some(pid) = up else { break };
            if pid == issue_id {
                return Err("Um item não pode ser sub-item de um dos seus próprios sub-itens.".into());
            }
            up = self.get_issue(&pid).ok().and_then(|i| i.parent);
        }
        let new_sort = input.sort_order.unwrap_or(cur.sort_order);

        let completed_at = if new_state_obj.id != cur.state {
            if new_state_obj.group == "completed" {
                Some(now.clone())
            } else {
                None
            }
        } else {
            cur.completed_at.clone()
        };

        let new_archived = match input.archived {
            Some(true) => {
                if new_state_obj.group != "completed" && new_state_obj.group != "cancelled" {
                    return Err("Apenas itens Concluídos ou Cancelados podem ser arquivados.".into());
                }
                Some(today_local())
            }
            Some(false) => None,
            None => cur.archived_at.clone(),
        };

        self.conn
            .execute(
                "UPDATE issues SET
                    name = ?1, description_html = ?2, description_stripped = ?3,
                    state_id = ?4, priority = ?5, start_date = ?6, target_date = ?7,
                    parent_id = ?8, sort_order = ?9, completed_at = ?10, archived_at = ?11,
                    updated_at = ?12
                 WHERE id = ?13",
                params![
                    new_name,
                    new_desc_html,
                    new_desc_stripped,
                    new_state_obj.id,
                    new_prio,
                    new_start,
                    new_target,
                    new_parent,
                    new_sort,
                    completed_at,
                    new_archived,
                    now,
                    issue_id
                ],
            )
            .map_err(|e| e.to_string())?;

        let _ = self.conn.execute("DELETE FROM issues_fts WHERE issue_id = ?1", params![issue_id]);
        let _ = self.conn.execute(
            "INSERT INTO issues_fts (issue_id, project_id, issue_key, name, description_stripped) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![issue_id, cur.project_id, cur.key, new_name, new_desc_stripped],
        );

        // Registro granular de atividades igual ao Plane
        if new_name != cur.name {
            self.record_activity(&cur.project_id, issue_id, "updated", Some("name"), Some(&cur.name), Some(&new_name), "alterou o título");
        }
        if new_state_obj.id != cur.state {
            self.record_activity(
                &cur.project_id,
                issue_id,
                "updated",
                Some("state"),
                Some(&cur.state_name),
                Some(&new_state_obj.name),
                &format!("moveu de '{}' para '{}'", cur.state_name, new_state_obj.name),
            );
        }
        if new_prio != cur.priority {
            self.record_activity(
                &cur.project_id,
                issue_id,
                "updated",
                Some("priority"),
                Some(&cur.priority),
                Some(&new_prio),
                &format!("alterou a prioridade para '{}'", priority_label_pt(&new_prio)),
            );
        }
        if new_target != cur.target_date {
            self.record_activity(
                &cur.project_id,
                issue_id,
                "updated",
                Some("target_date"),
                cur.target_date.as_deref(),
                new_target.as_deref(),
                "atualizou a data limite",
            );
        }
        if new_desc_stripped != cur.description_stripped {
            self.record_activity(&cur.project_id, issue_id, "updated", Some("description"), None, None, "atualizou a descrição");
        }
        if new_archived != cur.archived_at {
            let msg = if new_archived.is_some() { "arquivou o item" } else { "restaurou o item do arquivo" };
            self.record_activity(&cur.project_id, issue_id, "updated", Some("archived_at"), None, None, msg);
        }

        if let Some(labels) = input.labels {
            let _ = self.conn.execute("DELETE FROM issue_labels WHERE issue_id = ?1", params![issue_id]);
            for lid in labels {
                let _ = self.conn.execute(
                    "INSERT OR IGNORE INTO issue_labels (issue_id, label_id) VALUES (?1, ?2)",
                    params![issue_id, lid],
                );
            }
        }
        if let Some(pt) = input.estimate_point {
            self.set_issue_estimate(issue_id, pt.as_deref())?;
        }
        if let Some(cid) = input.cycle {
            self.set_issue_cycle(issue_id, cid.as_deref())?;
        }
        if let Some(mods) = input.modules {
            for m in cur.module_ids.iter().filter(|m| !mods.contains(m)) {
                self.set_issue_module(issue_id, m, false)?;
            }
            for m in mods.iter().filter(|m| !cur.module_ids.contains(m)) {
                self.set_issue_module(issue_id, m, true)?;
            }
        }
        self.get_issue(issue_id)
    }

    pub fn toggle_issue_label(&self, issue_id: &str, label_id: &str) -> Result<Issue, String> {
        let cur = self.get_issue(issue_id)?;
        if cur.labels.iter().any(|l| l == label_id) {
            let _ = self.conn.execute(
                "DELETE FROM issue_labels WHERE issue_id = ?1 AND label_id = ?2",
                params![issue_id, label_id],
            );
            self.record_activity(&cur.project_id, issue_id, "updated", Some("labels"), None, None, "removeu uma etiqueta");
        } else {
            let _ = self.conn.execute(
                "INSERT OR IGNORE INTO issue_labels (issue_id, label_id) VALUES (?1, ?2)",
                params![issue_id, label_id],
            );
            self.record_activity(&cur.project_id, issue_id, "updated", Some("labels"), None, None, "adicionou uma etiqueta");
        }
        self.get_issue(issue_id)
    }

    pub fn delete_issue(&self, issue_id: &str) -> Result<(), String> {
        let _ = self.conn.execute("DELETE FROM issues_fts WHERE issue_id = ?1", params![issue_id]);
        self.conn
            .execute("UPDATE issues SET deleted_at = ?1 WHERE id = ?2", params![now_iso(), issue_id])
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    // ---------------- COMENTÁRIOS, ATIVIDADES & LINKS ----------------

    fn record_activity(
        &self,
        project_id: &str,
        issue_id: &str,
        verb: &str,
        field: Option<&str>,
        old_val: Option<&str>,
        new_val: Option<&str>,
        comment: &str,
    ) {
        let _ = self.conn.execute(
            "INSERT INTO issue_activities (id, project_id, issue_id, verb, field, old_value, new_value, comment, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![Uuid::new_v4().to_string(), project_id, issue_id, verb, field, old_val, new_val, comment, now_iso()],
        );
        self.emit_webhook(
            "issue",
            verb,
            serde_json::json!({ "project_id": project_id, "issue_id": issue_id, "field": field, "old_value": old_val, "new_value": new_val, "comment": comment }),
        );
    }

    /// Enfileira o evento para os webhooks cadastrados (no-op se não houver nenhum).
    fn emit_webhook(&self, event: &str, action: &str, data: serde_json::Value) {
        if let Some(hooks) = self.get_kv("webhooks").and_then(|s| serde_json::from_str(&s).ok()) {
            crate::webhook::dispatch(&hooks, event, action, data);
        }
    }

    pub fn list_activities(&self, issue_id: &str) -> SqlResult<Vec<Activity>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, issue_id, verb, field, old_value, new_value, comment, actor_name, created_at
             FROM issue_activities WHERE issue_id = ?1 ORDER BY created_at DESC",
        )?;
        let rows = stmt.query_map(params![issue_id], |r| {
            Ok(Activity {
                id: r.get(0)?,
                issue_id: r.get(1)?,
                verb: r.get(2)?,
                field: r.get(3)?,
                old_value: r.get(4)?,
                new_value: r.get(5)?,
                comment: r.get(6)?,
                actor_name: r.get(7)?,
                created_at: r.get(8)?,
            })
        })?;
        rows.collect()
    }

    pub fn list_comments(&self, issue_id: &str) -> SqlResult<Vec<Comment>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, issue_id, project_id, actor_name, comment_html, comment_stripped, created_at, updated_at
             FROM issue_comments WHERE issue_id = ?1 AND deleted_at IS NULL ORDER BY created_at ASC",
        )?;
        let rows = stmt.query_map(params![issue_id], |r| {
            Ok(Comment {
                id: r.get(0)?,
                issue_id: r.get(1)?,
                project_id: r.get(2)?,
                actor_name: r.get(3)?,
                comment_html: r.get(4)?,
                comment_stripped: r.get(5)?,
                created_at: r.get(6)?,
                updated_at: r.get(7)?,
            })
        })?;
        rows.collect()
    }

    pub fn create_comment(&self, issue_id: &str, text: &str) -> Result<Comment, String> {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return Err("Comentário vazio.".into());
        }
        let issue = self.get_issue(issue_id)?;
        let id = Uuid::new_v4().to_string();
        let now = now_iso();
        let stripped = strip_html(trimmed);
        self.conn
            .execute(
                "INSERT INTO issue_comments (id, project_id, issue_id, comment_html, comment_stripped, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6)",
                params![id, issue.project_id, issue_id, trimmed, stripped, now],
            )
            .map_err(|e| e.to_string())?;
        self.record_activity(&issue.project_id, issue_id, "created", Some("comment"), None, Some(&stripped), "adicionou um comentário");
        Ok(Comment {
            id,
            issue_id: issue_id.into(),
            project_id: issue.project_id,
            actor_name: "Você".into(),
            comment_html: trimmed.into(),
            comment_stripped: stripped,
            created_at: now.clone(),
            updated_at: now,
        })
    }

    pub fn update_comment(&self, comment_id: &str, text: &str) -> Result<Comment, String> {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return Err("Comentário vazio.".into());
        }
        let now = now_iso();
        let stripped = strip_html(trimmed);
        self.conn
            .execute(
                "UPDATE issue_comments SET comment_html = ?1, comment_stripped = ?2, updated_at = ?3 WHERE id = ?4 AND deleted_at IS NULL",
                params![trimmed, stripped, now, comment_id],
            )
            .map_err(|e| e.to_string())?;
        self.conn
            .query_row(
                "SELECT id, issue_id, project_id, actor_name, comment_html, comment_stripped, created_at, updated_at
                 FROM issue_comments WHERE id = ?1",
                params![comment_id],
                |r| {
                    Ok(Comment {
                        id: r.get(0)?,
                        issue_id: r.get(1)?,
                        project_id: r.get(2)?,
                        actor_name: r.get(3)?,
                        comment_html: r.get(4)?,
                        comment_stripped: r.get(5)?,
                        created_at: r.get(6)?,
                        updated_at: r.get(7)?,
                    })
                },
            )
            .map_err(|e| e.to_string())
    }

    pub fn delete_comment(&self, comment_id: &str) -> Result<(), String> {
        self.conn
            .execute("UPDATE issue_comments SET deleted_at = ?1 WHERE id = ?2", params![now_iso(), comment_id])
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn list_links(&self, issue_id: &str) -> SqlResult<Vec<IssueLink>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, issue_id, title, url, created_at FROM issue_links WHERE issue_id = ?1 ORDER BY created_at DESC",
        )?;
        let rows = stmt.query_map(params![issue_id], |r| {
            Ok(IssueLink {
                id: r.get(0)?,
                issue_id: r.get(1)?,
                title: r.get(2)?,
                url: r.get(3)?,
                created_at: r.get(4)?,
            })
        })?;
        rows.collect()
    }

    pub fn create_link(&self, issue_id: &str, title: &str, url: &str) -> Result<IssueLink, String> {
        let url = url.trim();
        if url.is_empty() {
            return Err("A URL do link é obrigatória.".into());
        }
        let issue = self.get_issue(issue_id)?;
        let id = Uuid::new_v4().to_string();
        let now = now_iso();
        let title = if title.trim().is_empty() { url } else { title.trim() };
        self.conn
            .execute(
                "INSERT INTO issue_links (id, project_id, issue_id, title, url, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![id, issue.project_id, issue_id, title, url, now],
            )
            .map_err(|e| e.to_string())?;
        self.record_activity(&issue.project_id, issue_id, "created", Some("link"), None, Some(url), "anexou um link externo");
        Ok(IssueLink {
            id,
            issue_id: issue_id.into(),
            title: title.into(),
            url: url.into(),
            created_at: now,
        })
    }

    pub fn delete_link(&self, link_id: &str) -> Result<(), String> {
        self.conn
            .execute("DELETE FROM issue_links WHERE id = ?1", params![link_id])
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    // ---------------- PÁGINAS (WIKI) ----------------

    pub fn list_pages(&self, project_id: Option<&str>, include_archived: bool) -> SqlResult<Vec<Page>> {
        if let Some(pid) = project_id {
            let mut stmt = self.conn.prepare(
                "SELECT id, workspace_id, project_id, parent_id, name, description_html, description_stripped, is_locked, archived_at, created_at, updated_at
                 FROM pages WHERE deleted_at IS NULL AND project_id = ?1 AND (?2 = 1 OR archived_at IS NULL)
                 ORDER BY updated_at DESC",
            )?;
            let out = stmt
                .query_map(params![pid, i32::from(include_archived)], map_page_row)?
                .collect::<SqlResult<Vec<_>>>()?;
            Ok(out)
        } else {
            let mut stmt = self.conn.prepare(
                "SELECT id, workspace_id, project_id, parent_id, name, description_html, description_stripped, is_locked, archived_at, created_at, updated_at
                 FROM pages WHERE deleted_at IS NULL AND (?1 = 1 OR archived_at IS NULL)
                 ORDER BY updated_at DESC",
            )?;
            let out = stmt
                .query_map(params![i32::from(include_archived)], map_page_row)?
                .collect::<SqlResult<Vec<_>>>()?;
            Ok(out)
        }
    }

    pub fn search_pages(&self, query: &str) -> SqlResult<Vec<Page>> {
        let fts = build_fts_prefix_query(query);
        if fts.is_empty() {
            return self.list_pages(None, false);
        }
        let mut stmt = self.conn.prepare(
            "SELECT id, workspace_id, project_id, parent_id, name, description_html, description_stripped, is_locked, archived_at, created_at, updated_at
             FROM pages WHERE deleted_at IS NULL AND archived_at IS NULL
               AND id IN (SELECT page_id FROM pages_fts WHERE pages_fts MATCH ?1)
             ORDER BY updated_at DESC",
        )?;
        let rows = stmt.query_map(params![fts], map_page_row)?;
        rows.collect()
    }

    pub fn get_page(&self, page_id: &str) -> Result<Page, String> {
        self.conn
            .query_row(
                "SELECT id, workspace_id, project_id, parent_id, name, description_html, description_stripped, is_locked, archived_at, created_at, updated_at
                 FROM pages WHERE id = ?1 AND deleted_at IS NULL",
                params![page_id],
                map_page_row,
            )
            .map_err(|_| "Página não encontrada.".to_string())
    }

    pub fn create_page(
        &self,
        project_id: Option<&str>,
        parent_id: Option<&str>,
        name: &str,
        body: &str,
    ) -> Result<Page, String> {
        let ws = self.get_workspace();
        let id = Uuid::new_v4().to_string();
        let now = now_iso();
        let title = if name.trim().is_empty() { "Página sem título" } else { name.trim() };
        let stripped = strip_html(body);
        let pid = project_id.filter(|s| !s.trim().is_empty());
        let par = parent_id.filter(|s| !s.trim().is_empty());
        self.conn
            .execute(
                "INSERT INTO pages (id, workspace_id, project_id, parent_id, name, description_html, description_stripped, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?8)",
                params![id, ws.id, pid, par, title, body, stripped, now],
            )
            .map_err(|e| e.to_string())?;
        let _ = self.conn.execute(
            "INSERT INTO pages_fts (page_id, name, description_stripped) VALUES (?1, ?2, ?3)",
            params![id, title, stripped],
        );
        self.get_page(&id)
    }

    pub fn update_page(&self, page_id: &str, name: Option<&str>, body: Option<&str>) -> Result<Page, String> {
        let cur = self.get_page(page_id)?;
        if cur.is_locked {
            return Err("A página está bloqueada para edição.".into());
        }
        if cur.archived_at.is_some() {
            return Err("A página está arquivada.".into());
        }
        let new_name = name
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(&cur.name)
            .to_string();
        let new_body = body.unwrap_or(&cur.description_html).to_string();
        let stripped = strip_html(&new_body);
        let now = now_iso();
        self.conn
            .execute(
                "UPDATE pages SET name = ?1, description_html = ?2, description_stripped = ?3, updated_at = ?4 WHERE id = ?5",
                params![new_name, new_body, stripped, now, page_id],
            )
            .map_err(|e| e.to_string())?;
        let _ = self.conn.execute("DELETE FROM pages_fts WHERE page_id = ?1", params![page_id]);
        let _ = self.conn.execute(
            "INSERT INTO pages_fts (page_id, name, description_stripped) VALUES (?1, ?2, ?3)",
            params![page_id, new_name, stripped],
        );
        self.get_page(page_id)
    }

    pub fn set_page_locked(&self, page_id: &str, locked: bool) -> Result<Page, String> {
        self.conn
            .execute(
                "UPDATE pages SET is_locked = ?1, updated_at = ?2 WHERE id = ?3",
                params![i32::from(locked), now_iso(), page_id],
            )
            .map_err(|e| e.to_string())?;
        self.get_page(page_id)
    }

    pub fn set_page_archived(&self, page_id: &str, archive: bool) -> Result<Page, String> {
        let arch = if archive { Some(now_iso()) } else { None };
        self.conn
            .execute(
                "UPDATE pages SET archived_at = ?1, updated_at = ?2 WHERE id = ?3",
                params![arch, now_iso(), page_id],
            )
            .map_err(|e| e.to_string())?;
        self.get_page(page_id)
    }

    pub fn delete_page(&self, page_id: &str) -> Result<(), String> {
        let _ = self.conn.execute("DELETE FROM pages_fts WHERE page_id = ?1", params![page_id]);
        self.conn
            .execute("UPDATE pages SET deleted_at = ?1 WHERE id = ?2", params![now_iso(), page_id])
            .map_err(|e| e.to_string())?;
        Ok(())
    }
}

impl Db {
    // ---------------- ESTIMATIVAS ----------------

    /// Troca o sistema de estimativa do projeto. Pontos que não existem no novo sistema são limpos.
    pub fn set_project_estimate_system(&self, project_id: &str, system: &str) -> Result<Project, String> {
        if !ESTIMATE_SYSTEMS.contains(&system) {
            return Err(format!("Sistema de estimativa inválido: '{system}'. Use: {}", ESTIMATE_SYSTEMS.join(", ")));
        }
        let proj = self.get_project(project_id)?;
        self.conn
            .execute(
                "UPDATE projects SET estimate_system = ?1, updated_at = ?2 WHERE id = ?3",
                params![system, now_iso(), proj.id],
            )
            .map_err(|e| e.to_string())?;
        let allowed = estimate_values(system);
        let mut stmt = self
            .conn
            .prepare("SELECT id, estimate_point FROM issues WHERE project_id = ?1 AND estimate_point IS NOT NULL")
            .map_err(|e| e.to_string())?;
        let stale: Vec<String> = stmt
            .query_map(params![proj.id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
            .map_err(|e| e.to_string())?
            .flatten()
            .filter(|(_, pt)| !allowed.contains(&pt.as_str()))
            .map(|(id, _)| id)
            .collect();
        for id in stale {
            let _ = self.conn.execute("UPDATE issues SET estimate_point = NULL WHERE id = ?1", params![id]);
        }
        self.get_project(&proj.id)
    }

    pub fn set_issue_estimate(&self, issue_id: &str, point: Option<&str>) -> Result<(), String> {
        let cur = self.get_issue(issue_id)?;
        let point = point.map(str::trim).filter(|p| !p.is_empty());
        if let Some(pt) = point {
            let proj = self.get_project(&cur.project_id)?;
            let allowed = estimate_values(&proj.estimate_system);
            if allowed.is_empty() {
                return Err("Ative um sistema de estimativa nas configurações do projeto antes de estimar.".into());
            }
            if !allowed.contains(&pt) {
                return Err(format!("Estimativa '{pt}' inválida. Valores aceitos: {}", allowed.join(", ")));
            }
        }
        if point == cur.estimate_point.as_deref() {
            return Ok(());
        }
        self.conn
            .execute(
                "UPDATE issues SET estimate_point = ?1, updated_at = ?2 WHERE id = ?3",
                params![point, now_iso(), issue_id],
            )
            .map_err(|e| e.to_string())?;
        let msg = match point {
            Some(p) => format!("alterou a estimativa para '{p}'"),
            None => "removeu a estimativa".into(),
        };
        self.record_activity(&cur.project_id, issue_id, "updated", Some("estimate"), cur.estimate_point.as_deref(), point, &msg);
        Ok(())
    }

    // ---------------- CICLOS ----------------

    pub fn list_cycles(&self, project_id: &str, include_archived: bool) -> Result<Vec<Cycle>, String> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT c.id, c.project_id, c.name, c.description, c.start_date, c.end_date, c.archived_at,
                        c.created_at, c.updated_at,
                        COUNT(i.id),
                        COALESCE(SUM(s.state_group = 'completed'), 0),
                        COALESCE(SUM(s.state_group = 'started'), 0),
                        COALESCE(SUM(s.state_group IN ('backlog', 'unstarted')), 0),
                        COALESCE(SUM(s.state_group = 'cancelled'), 0),
                        COALESCE(SUM(CAST(i.estimate_point AS REAL)), 0),
                        COALESCE(SUM(CASE WHEN s.state_group = 'completed' THEN CAST(i.estimate_point AS REAL) END), 0)
                 FROM cycles c
                 LEFT JOIN cycle_issues ci ON ci.cycle_id = c.id
                 LEFT JOIN issues i ON i.id = ci.issue_id AND i.deleted_at IS NULL AND i.archived_at IS NULL
                 LEFT JOIN states s ON s.id = i.state_id
                 WHERE c.project_id = ?1 AND c.deleted_at IS NULL AND (?2 = 1 OR c.archived_at IS NULL)
                 GROUP BY c.id",
            )
            .map_err(|e| e.to_string())?;
        let today = today_local();
        let mut out: Vec<Cycle> = stmt
            .query_map(params![project_id, i32::from(include_archived)], |r| {
                let start: Option<String> = r.get(4)?;
                let end: Option<String> = r.get(5)?;
                Ok(Cycle {
                    id: r.get(0)?,
                    project_id: r.get(1)?,
                    name: r.get(2)?,
                    description: r.get(3)?,
                    status: cycle_status(start.as_deref(), end.as_deref(), &today).into(),
                    start_date: start,
                    end_date: end,
                    archived_at: r.get(6)?,
                    created_at: r.get(7)?,
                    updated_at: r.get(8)?,
                    total_issues: r.get(9)?,
                    completed_issues: r.get(10)?,
                    started_issues: r.get(11)?,
                    pending_issues: r.get(12)?,
                    cancelled_issues: r.get(13)?,
                    total_points: r.get(14)?,
                    completed_points: r.get(15)?,
                })
            })
            .map_err(|e| e.to_string())?
            .collect::<SqlResult<_>>()
            .map_err(|e| e.to_string())?;
        // Ordem do Plane: ativo, próximos, rascunhos, encerrados (mais recente primeiro)
        out.sort_by(|a, b| {
            let rank = |c: &Cycle| CYCLE_STATUSES.iter().position(|s| *s == c.status).unwrap_or(9);
            rank(a).cmp(&rank(b)).then_with(|| {
                if a.status == "completed" {
                    b.end_date.cmp(&a.end_date)
                } else {
                    a.start_date.cmp(&b.start_date)
                }
            })
        });
        Ok(out)
    }

    pub fn get_cycle(&self, cycle_id: &str) -> Result<Cycle, String> {
        let pid: String = self
            .conn
            .query_row(
                "SELECT project_id FROM cycles WHERE id = ?1 AND deleted_at IS NULL",
                params![cycle_id],
                |r| r.get(0),
            )
            .map_err(|_| "Ciclo não encontrado.".to_string())?;
        self.list_cycles(&pid, true)?
            .into_iter()
            .find(|c| c.id == cycle_id)
            .ok_or_else(|| "Ciclo não encontrado.".into())
    }

    /// Datas: as duas ou nenhuma (rascunho); início <= fim; sem sobrepor outro ciclo do projeto.
    fn validate_cycle_dates(
        &self,
        project_id: &str,
        self_id: Option<&str>,
        start: Option<&str>,
        end: Option<&str>,
    ) -> Result<(), String> {
        let (s, e) = match (start, end) {
            (None, None) => return Ok(()),
            (Some(s), Some(e)) => (s, e),
            _ => return Err("Informe as duas datas do ciclo (início e fim) ou nenhuma, para um rascunho.".into()),
        };
        if s > e {
            return Err("A data de início do ciclo deve ser anterior ou igual à data de fim.".into());
        }
        let clash: Option<String> = self
            .conn
            .query_row(
                "SELECT name FROM cycles
                 WHERE project_id = ?1 AND deleted_at IS NULL AND archived_at IS NULL
                   AND id != ?2 AND start_date IS NOT NULL AND end_date IS NOT NULL
                   AND NOT (end_date < ?3 OR start_date > ?4)
                 LIMIT 1",
                params![project_id, self_id.unwrap_or(""), s, e],
                |r| r.get(0),
            )
            .optional()
            .map_err(|e| e.to_string())?;
        match clash {
            Some(name) => Err(format!("As datas se sobrepõem ao ciclo '{name}'. Ciclos do mesmo projeto não podem se sobrepor.")),
            None => Ok(()),
        }
    }

    pub fn create_cycle(
        &self,
        project_id: &str,
        name: &str,
        description: &str,
        start_date: Option<String>,
        end_date: Option<String>,
    ) -> Result<Cycle, String> {
        let name = name.trim();
        if name.is_empty() {
            return Err("O nome do ciclo é obrigatório.".into());
        }
        let proj = self.get_project(project_id)?;
        let (start, end) = (clean_date(start_date), clean_date(end_date));
        self.validate_cycle_dates(&proj.id, None, start.as_deref(), end.as_deref())?;
        let id = Uuid::new_v4().to_string();
        let now = now_iso();
        self.conn
            .execute(
                "INSERT INTO cycles (id, project_id, name, description, start_date, end_date, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7)",
                params![id, proj.id, name, description.trim(), start, end, now],
            )
            .map_err(|e| e.to_string())?;
        self.emit_webhook("cycle", "created", serde_json::json!({ "id": id, "project_id": proj.id, "name": name }));
        self.get_cycle(&id)
    }

    pub fn update_cycle(
        &self,
        cycle_id: &str,
        name: Option<&str>,
        description: Option<&str>,
        start_date: Option<Option<String>>,
        end_date: Option<Option<String>>,
    ) -> Result<Cycle, String> {
        let cur = self.get_cycle(cycle_id)?;
        let new_name = name.map(str::trim).filter(|s| !s.is_empty()).unwrap_or(&cur.name).to_string();
        let new_desc = description.map(str::trim).unwrap_or(&cur.description).to_string();
        let start = match start_date {
            Some(v) => clean_date(v),
            None => cur.start_date.clone(),
        };
        let end = match end_date {
            Some(v) => clean_date(v),
            None => cur.end_date.clone(),
        };
        self.validate_cycle_dates(&cur.project_id, Some(cycle_id), start.as_deref(), end.as_deref())?;
        self.conn
            .execute(
                "UPDATE cycles SET name = ?1, description = ?2, start_date = ?3, end_date = ?4, updated_at = ?5 WHERE id = ?6",
                params![new_name, new_desc, start, end, now_iso(), cycle_id],
            )
            .map_err(|e| e.to_string())?;
        self.emit_webhook("cycle", "updated", serde_json::json!({ "id": cycle_id }));
        self.get_cycle(cycle_id)
    }

    pub fn delete_cycle(&self, cycle_id: &str) -> Result<(), String> {
        self.get_cycle(cycle_id)?;
        self.conn
            .execute("DELETE FROM cycle_issues WHERE cycle_id = ?1", params![cycle_id])
            .map_err(|e| e.to_string())?;
        self.conn
            .execute("UPDATE cycles SET deleted_at = ?1 WHERE id = ?2", params![now_iso(), cycle_id])
            .map_err(|e| e.to_string())?;
        self.emit_webhook("cycle", "deleted", serde_json::json!({ "id": cycle_id }));
        Ok(())
    }

    /// Só ciclos encerrados podem ser arquivados (regra do Plane).
    pub fn set_cycle_archived(&self, cycle_id: &str, archive: bool) -> Result<Cycle, String> {
        let cur = self.get_cycle(cycle_id)?;
        if archive && cur.status != "completed" {
            return Err("Apenas ciclos encerrados podem ser arquivados.".into());
        }
        let val = if archive { Some(now_iso()) } else { None };
        self.conn
            .execute("UPDATE cycles SET archived_at = ?1 WHERE id = ?2", params![val, cycle_id])
            .map_err(|e| e.to_string())?;
        self.get_cycle(cycle_id)
    }

    /// Coloca (ou tira, com `None`) o item de um ciclo. Um item fica em no máximo um ciclo.
    pub fn set_issue_cycle(&self, issue_id: &str, cycle_id: Option<&str>) -> Result<(), String> {
        let cur = self.get_issue(issue_id)?;
        let cycle_id = cycle_id.map(str::trim).filter(|c| !c.is_empty());
        if cycle_id == cur.cycle_id.as_deref() {
            return Ok(());
        }
        match cycle_id {
            Some(cid) => {
                let cyc = self.get_cycle(cid)?;
                if cyc.project_id != cur.project_id {
                    return Err("O ciclo pertence a outro projeto.".into());
                }
                if cyc.status == "completed" {
                    return Err(format!("O ciclo '{}' já foi encerrado; não recebe novos itens.", cyc.name));
                }
                self.conn
                    .execute(
                        "INSERT INTO cycle_issues (issue_id, cycle_id) VALUES (?1, ?2)
                         ON CONFLICT(issue_id) DO UPDATE SET cycle_id = excluded.cycle_id",
                        params![issue_id, cid],
                    )
                    .map_err(|e| e.to_string())?;
                self.record_activity(
                    &cur.project_id,
                    issue_id,
                    "updated",
                    Some("cycles"),
                    cur.cycle_name.as_deref(),
                    Some(&cyc.name),
                    &format!("adicionou ao ciclo '{}'", cyc.name),
                );
            }
            None => {
                self.conn
                    .execute("DELETE FROM cycle_issues WHERE issue_id = ?1", params![issue_id])
                    .map_err(|e| e.to_string())?;
                self.record_activity(
                    &cur.project_id,
                    issue_id,
                    "updated",
                    Some("cycles"),
                    cur.cycle_name.as_deref(),
                    None,
                    &format!("removeu do ciclo '{}'", cur.cycle_name.as_deref().unwrap_or("")),
                );
            }
        }
        Ok(())
    }

    /// Move os itens ainda abertos de um ciclo encerrado para outro ciclo. Devolve quantos foram movidos.
    pub fn transfer_cycle_issues(&self, from_cycle_id: &str, to_cycle_id: &str) -> Result<usize, String> {
        let from = self.get_cycle(from_cycle_id)?;
        let to = self.get_cycle(to_cycle_id)?;
        if from.id == to.id {
            return Err("Escolha um ciclo de destino diferente.".into());
        }
        if from.project_id != to.project_id {
            return Err("Os ciclos precisam ser do mesmo projeto.".into());
        }
        if from.status != "completed" {
            return Err("Só é possível transferir pendências depois que o ciclo termina.".into());
        }
        if to.status == "completed" {
            return Err(format!("O ciclo de destino '{}' já foi encerrado.", to.name));
        }
        let pending: Vec<String> = self
            .list_issues(&IssueFilter {
                cycle_id: Some(from.id.clone()),
                ..Default::default()
            })?
            .into_iter()
            .filter(|i| i.state_group != "completed" && i.state_group != "cancelled")
            .map(|i| i.id)
            .collect();
        for iid in &pending {
            self.set_issue_cycle(iid, Some(&to.id))?;
        }
        Ok(pending.len())
    }

    /// Burndown diário em número de itens: ideal linear vs. restantes (pelo `completed_at`).
    // shortcut: usa o escopo atual do ciclo para todos os dias (o Plane guarda o escopo diário); gravar snapshot diário se precisar de histórico exato.
    pub fn cycle_burndown(&self, cycle_id: &str) -> Result<Vec<BurndownPoint>, String> {
        let cyc = self.get_cycle(cycle_id)?;
        let (Some(s), Some(e)) = (cyc.start_date.as_deref(), cyc.end_date.as_deref()) else {
            return Ok(Vec::new());
        };
        let parse = |d: &str| chrono::NaiveDate::parse_from_str(d, "%Y-%m-%d").map_err(|e| e.to_string());
        let (start, end) = (parse(s)?, parse(e)?);
        let today = parse(&today_local())?;
        let issues = self.list_issues(&IssueFilter {
            cycle_id: Some(cyc.id.clone()),
            ..Default::default()
        })?;
        let total = issues.iter().filter(|i| i.state_group != "cancelled").count() as f64;
        let done_dates: Vec<String> = issues
            .iter()
            .filter(|i| i.state_group == "completed")
            .filter_map(|i| i.completed_at.as_deref().map(local_day))
            .collect();
        let days = (end - start).num_days().max(0);
        let mut out = Vec::new();
        for n in 0..=days {
            let day = start + chrono::Duration::days(n);
            let key = day.format("%Y-%m-%d").to_string();
            let ideal = if days == 0 { 0.0 } else { total * (1.0 - n as f64 / days as f64) };
            let remaining = (day <= today).then(|| total - done_dates.iter().filter(|d| d.as_str() <= key.as_str()).count() as f64);
            out.push(BurndownPoint { date: key, ideal, remaining });
        }
        Ok(out)
    }

    // ---------------- MÓDULOS ----------------

    pub fn list_modules(&self, project_id: &str, include_archived: bool) -> Result<Vec<Module>, String> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT m.id, m.project_id, m.name, m.description, m.status, m.start_date, m.target_date,
                        m.archived_at, m.created_at, m.updated_at,
                        COUNT(i.id),
                        COALESCE(SUM(s.state_group = 'completed'), 0),
                        COALESCE(SUM(s.state_group = 'started'), 0),
                        COALESCE(SUM(s.state_group IN ('backlog', 'unstarted')), 0),
                        COALESCE(SUM(s.state_group = 'cancelled'), 0)
                 FROM modules m
                 LEFT JOIN module_issues mi ON mi.module_id = m.id
                 LEFT JOIN issues i ON i.id = mi.issue_id AND i.deleted_at IS NULL AND i.archived_at IS NULL
                 LEFT JOIN states s ON s.id = i.state_id
                 WHERE m.project_id = ?1 AND m.deleted_at IS NULL AND (?2 = 1 OR m.archived_at IS NULL)
                 GROUP BY m.id
                 ORDER BY m.created_at ASC",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(params![project_id, i32::from(include_archived)], |r| {
                Ok(Module {
                    id: r.get(0)?,
                    project_id: r.get(1)?,
                    name: r.get(2)?,
                    description: r.get(3)?,
                    status: r.get(4)?,
                    start_date: r.get(5)?,
                    target_date: r.get(6)?,
                    archived_at: r.get(7)?,
                    created_at: r.get(8)?,
                    updated_at: r.get(9)?,
                    total_issues: r.get(10)?,
                    completed_issues: r.get(11)?,
                    started_issues: r.get(12)?,
                    pending_issues: r.get(13)?,
                    cancelled_issues: r.get(14)?,
                })
            })
            .map_err(|e| e.to_string())?;
        rows.collect::<SqlResult<_>>().map_err(|e| e.to_string())
    }

    pub fn get_module(&self, module_id: &str) -> Result<Module, String> {
        let pid: String = self
            .conn
            .query_row(
                "SELECT project_id FROM modules WHERE id = ?1 AND deleted_at IS NULL",
                params![module_id],
                |r| r.get(0),
            )
            .map_err(|_| "Módulo não encontrado.".to_string())?;
        self.list_modules(&pid, true)?
            .into_iter()
            .find(|m| m.id == module_id)
            .ok_or_else(|| "Módulo não encontrado.".into())
    }

    fn validate_module_fields(status: &str, start: Option<&str>, target: Option<&str>) -> Result<(), String> {
        if !MODULE_STATUSES.contains(&status) {
            return Err(format!("Status de módulo inválido: '{status}'. Use: {}", MODULE_STATUSES.join(", ")));
        }
        if let (Some(s), Some(t)) = (start, target) {
            if s > t {
                return Err("A data de início do módulo deve ser anterior ou igual à data alvo.".into());
            }
        }
        Ok(())
    }

    pub fn create_module(
        &self,
        project_id: &str,
        name: &str,
        description: &str,
        status: Option<&str>,
        start_date: Option<String>,
        target_date: Option<String>,
    ) -> Result<Module, String> {
        let name = name.trim();
        if name.is_empty() {
            return Err("O nome do módulo é obrigatório.".into());
        }
        let proj = self.get_project(project_id)?;
        let status = status.map(str::trim).filter(|s| !s.is_empty()).unwrap_or("planned");
        let (start, target) = (clean_date(start_date), clean_date(target_date));
        Self::validate_module_fields(status, start.as_deref(), target.as_deref())?;
        let id = Uuid::new_v4().to_string();
        let now = now_iso();
        self.conn
            .execute(
                "INSERT INTO modules (id, project_id, name, description, status, start_date, target_date, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?8)",
                params![id, proj.id, name, description.trim(), status, start, target, now],
            )
            .map_err(|e| e.to_string())?;
        self.emit_webhook("module", "created", serde_json::json!({ "id": id, "project_id": proj.id, "name": name }));
        self.get_module(&id)
    }

    pub fn update_module(
        &self,
        module_id: &str,
        name: Option<&str>,
        description: Option<&str>,
        status: Option<&str>,
        start_date: Option<Option<String>>,
        target_date: Option<Option<String>>,
    ) -> Result<Module, String> {
        let cur = self.get_module(module_id)?;
        let new_name = name.map(str::trim).filter(|s| !s.is_empty()).unwrap_or(&cur.name).to_string();
        let new_desc = description.map(str::trim).unwrap_or(&cur.description).to_string();
        let new_status = status.map(str::trim).filter(|s| !s.is_empty()).unwrap_or(&cur.status).to_string();
        let start = match start_date {
            Some(v) => clean_date(v),
            None => cur.start_date.clone(),
        };
        let target = match target_date {
            Some(v) => clean_date(v),
            None => cur.target_date.clone(),
        };
        Self::validate_module_fields(&new_status, start.as_deref(), target.as_deref())?;
        self.conn
            .execute(
                "UPDATE modules SET name = ?1, description = ?2, status = ?3, start_date = ?4, target_date = ?5, updated_at = ?6
                 WHERE id = ?7",
                params![new_name, new_desc, new_status, start, target, now_iso(), module_id],
            )
            .map_err(|e| e.to_string())?;
        self.emit_webhook("module", "updated", serde_json::json!({ "id": module_id }));
        self.get_module(module_id)
    }

    pub fn delete_module(&self, module_id: &str) -> Result<(), String> {
        self.get_module(module_id)?;
        self.conn
            .execute("DELETE FROM module_issues WHERE module_id = ?1", params![module_id])
            .map_err(|e| e.to_string())?;
        self.conn
            .execute("UPDATE modules SET deleted_at = ?1 WHERE id = ?2", params![now_iso(), module_id])
            .map_err(|e| e.to_string())?;
        self.emit_webhook("module", "deleted", serde_json::json!({ "id": module_id }));
        Ok(())
    }

    pub fn set_module_archived(&self, module_id: &str, archive: bool) -> Result<Module, String> {
        let cur = self.get_module(module_id)?;
        if archive && cur.status != "completed" && cur.status != "cancelled" {
            return Err("Apenas módulos Concluídos ou Cancelados podem ser arquivados.".into());
        }
        let val = if archive { Some(now_iso()) } else { None };
        self.conn
            .execute("UPDATE modules SET archived_at = ?1 WHERE id = ?2", params![val, module_id])
            .map_err(|e| e.to_string())?;
        self.get_module(module_id)
    }

    /// Liga (`add = true`) ou desliga um item de um módulo (relação N:N).
    pub fn set_issue_module(&self, issue_id: &str, module_id: &str, add: bool) -> Result<(), String> {
        let cur = self.get_issue(issue_id)?;
        let module = self.get_module(module_id)?;
        if module.project_id != cur.project_id {
            return Err("O módulo pertence a outro projeto.".into());
        }
        let has = cur.module_ids.iter().any(|m| m == module_id);
        if has == add {
            return Ok(());
        }
        if add {
            self.conn
                .execute(
                    "INSERT OR IGNORE INTO module_issues (module_id, issue_id) VALUES (?1, ?2)",
                    params![module_id, issue_id],
                )
                .map_err(|e| e.to_string())?;
        } else {
            self.conn
                .execute(
                    "DELETE FROM module_issues WHERE module_id = ?1 AND issue_id = ?2",
                    params![module_id, issue_id],
                )
                .map_err(|e| e.to_string())?;
        }
        let msg = if add {
            format!("adicionou ao módulo '{}'", module.name)
        } else {
            format!("removeu do módulo '{}'", module.name)
        };
        self.record_activity(&cur.project_id, issue_id, "updated", Some("modules"), None, Some(&module.name), &msg);
        Ok(())
    }

    // ---------------- RELAÇÕES ----------------

    /// Relações do item, já com o tipo visto a partir dele (ex.: o outro lado de `blocked_by` vê `blocking`).
    pub fn list_relations(&self, issue_id: &str) -> Result<Vec<Relation>, String> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT r.id, r.issue_id, r.related_issue_id, r.relation_type, r.created_at,
                        o.id, p.identifier || '-' || o.sequence_id, o.name, s.state_group, s.color
                 FROM issue_relations r
                 JOIN issues o ON o.id = CASE WHEN r.issue_id = ?1 THEN r.related_issue_id ELSE r.issue_id END
                 JOIN projects p ON p.id = o.project_id
                 JOIN states s ON s.id = o.state_id
                 WHERE (r.issue_id = ?1 OR r.related_issue_id = ?1) AND o.deleted_at IS NULL
                 ORDER BY r.created_at ASC",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(params![issue_id], |r| {
                let src: String = r.get(1)?;
                let stored: String = r.get(3)?;
                let rtype = if src == issue_id {
                    stored
                } else {
                    relation_inverse(&stored).unwrap_or("relates_to").to_string()
                };
                Ok(Relation {
                    id: r.get(0)?,
                    issue_id: issue_id.to_string(),
                    relation_type: rtype,
                    created_at: r.get(4)?,
                    related_issue_id: r.get(5)?,
                    related_key: r.get(6)?,
                    related_name: r.get(7)?,
                    related_state_group: r.get(8)?,
                    related_state_color: r.get(9)?,
                })
            })
            .map_err(|e| e.to_string())?;
        rows.collect::<SqlResult<_>>().map_err(|e| e.to_string())
    }

    /// Cria a relação `issue_id --relation_type--> related_issue_id`. Aceita os dois lados
    /// (`blocking` vira `blocked_by` gravado no outro item). Atividade nos dois itens.
    pub fn create_relation(&self, issue_id: &str, related_issue_id: &str, relation_type: &str) -> Result<Relation, String> {
        let rtype = relation_type.trim();
        if relation_inverse(rtype).is_none() {
            let valid: Vec<&str> = RELATION_PAIRS.iter().flat_map(|(a, b)| [*a, *b]).collect();
            return Err(format!("Tipo de relação inválido: '{rtype}'. Use: {}", valid.join(", ")));
        }
        let a = self.get_issue(issue_id)?;
        let b = self.get_issue(related_issue_id)?;
        if a.id == b.id {
            return Err("Um item não pode se relacionar com ele mesmo.".into());
        }
        let exists: i64 = self
            .conn
            .query_row(
                "SELECT COUNT(*) FROM issue_relations
                 WHERE (issue_id = ?1 AND related_issue_id = ?2) OR (issue_id = ?2 AND related_issue_id = ?1)",
                params![a.id, b.id],
                |r| r.get(0),
            )
            .map_err(|e| e.to_string())?;
        if exists > 0 {
            return Err(format!("{} e {} já estão relacionados. Remova a relação atual para trocar o tipo.", a.key, b.key));
        }
        let canonical = RELATION_PAIRS.iter().any(|(c, _)| *c == rtype);
        let (src, dst, stored) = if canonical {
            (&a, &b, rtype)
        } else {
            (&b, &a, relation_inverse(rtype).unwrap_or(rtype))
        };
        let id = Uuid::new_v4().to_string();
        self.conn
            .execute(
                "INSERT INTO issue_relations (id, project_id, issue_id, related_issue_id, relation_type, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![id, src.project_id, src.id, dst.id, stored, now_iso()],
            )
            .map_err(|e| e.to_string())?;
        let inv = relation_inverse(rtype).unwrap_or(rtype);
        self.record_activity(&a.project_id, &a.id, "created", Some(rtype), None, Some(&b.key),
            &format!("marcou como '{}' {}", relation_label_pt(rtype).to_lowercase(), b.key));
        self.record_activity(&b.project_id, &b.id, "created", Some(inv), None, Some(&a.key),
            &format!("marcou como '{}' {}", relation_label_pt(inv).to_lowercase(), a.key));
        self.list_relations(&a.id)?
            .into_iter()
            .find(|r| r.id == id)
            .ok_or_else(|| "Relação criada, mas não encontrada.".into())
    }

    /// Remove a relação entre dois itens, qualquer que seja o lado em que foi gravada.
    pub fn delete_relation(&self, issue_id: &str, related_issue_id: &str) -> Result<(), String> {
        let rel = self
            .list_relations(issue_id)?
            .into_iter()
            .find(|r| r.related_issue_id == related_issue_id)
            .ok_or_else(|| "Relação não encontrada.".to_string())?;
        self.conn
            .execute("DELETE FROM issue_relations WHERE id = ?1", params![rel.id])
            .map_err(|e| e.to_string())?;
        let a = self.get_issue(issue_id)?;
        let b = self.get_issue(related_issue_id)?;
        let inv = relation_inverse(&rel.relation_type).unwrap_or("relates_to");
        self.record_activity(&a.project_id, &a.id, "deleted", Some(&rel.relation_type), Some(&b.key), None,
            &format!("removeu a relação com {}", b.key));
        self.record_activity(&b.project_id, &b.id, "deleted", Some(inv), Some(&a.key), None,
            &format!("removeu a relação com {}", a.key));
        Ok(())
    }
}

fn map_page_row(r: &rusqlite::Row<'_>) -> SqlResult<Page> {
    Ok(Page {
        id: r.get(0)?,
        workspace_id: r.get(1)?,
        project_id: r.get(2)?,
        parent_id: r.get(3)?,
        name: r.get(4)?,
        description_html: r.get(5)?,
        description_stripped: r.get(6)?,
        is_locked: r.get::<_, i32>(7)? != 0,
        archived_at: r.get(8)?,
        created_at: r.get(9)?,
        updated_at: r.get(10)?,
    })
}

pub fn priority_label_pt(p: &str) -> &'static str {
    match p {
        "urgent" => "Urgente",
        "high" => "Alta",
        "medium" => "Média",
        "low" => "Baixa",
        _ => "Nenhuma",
    }
}

/// `completed_at` é gravado em UTC; o burndown é por dia LOCAL. Sem converter, quem conclui um item à noite
/// (no Brasil, depois das 21h) o veria só no dia seguinte.
fn local_day(iso_utc: &str) -> String {
    chrono::DateTime::parse_from_rfc3339(iso_utc)
        .map(|d| d.with_timezone(&chrono::Local).format("%Y-%m-%d").to_string())
        .unwrap_or_else(|_| iso_utc.chars().take(10).collect())
}

fn build_fts_prefix_query(raw: &str) -> String {
    raw.split_whitespace()
        .map(|tok| {
            let clean: String = tok
                .chars()
                .filter(|c| c.is_alphanumeric() || *c == '-' || *c == '_')
                .collect();
            if clean.is_empty() {
                String::new()
            } else {
                format!("\"{clean}\"*")
            }
        })
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" AND ")
}

/// PQL: AND/OR (AND precede OR) e parênteses de agrupamento. Cada condição vira um pedaço de SQL com parâmetros.
fn append_pql_clauses(pql: &str, sql: &mut String, binds: &mut Vec<String>) -> Result<(), String> {
    let trimmed = pql.trim();
    if trimmed.is_empty() {
        return Ok(());
    }
    let today = today_local();
    let expr = pql_expr(trimmed, binds, &today, 0)?;
    sql.push_str(" AND ");
    sql.push_str(&expr);
    Ok(())
}

fn pql_expr(s: &str, binds: &mut Vec<String>, today: &str, depth: usize) -> Result<String, String> {
    if depth > 32 {
        return Err("Parênteses aninhados demais no PQL.".into());
    }
    let s = s.trim();
    for (kw, glue) in [("OR", " OR "), ("AND", " AND ")] {
        let parts = split_top(s, kw)?;
        if parts.len() > 1 {
            let mut out = Vec::with_capacity(parts.len());
            for part in parts {
                if part.trim().is_empty() {
                    return Err(format!("Expressão PQL incompleta ao redor de {kw}: '{s}'"));
                }
                out.push(pql_expr(&part, binds, today, depth + 1)?);
            }
            return Ok(format!("({})", out.join(glue)));
        }
    }
    if s.starts_with('(') && matching_paren(s, 0) == Some(s.len() - 1) {
        return pql_expr(&s[1..s.len() - 1], binds, today, depth + 1);
    }
    if s.is_empty() {
        return Err("Condição PQL vazia.".into());
    }
    pql_clause(s, binds, today)
}

/// Índice do `)` que fecha o `(` em `open`, ignorando aspas.
fn matching_paren(s: &str, open: usize) -> Option<usize> {
    let (mut depth, mut quote) = (0i32, None);
    for (i, c) in s.char_indices().skip_while(|(i, _)| *i < open) {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (Some(_), _) => {}
            (None, '"' | '\'') => quote = Some(c),
            (None, '(') => depth += 1,
            (None, ')') => {
                depth -= 1;
                if depth == 0 {
                    return Some(i);
                }
            }
            _ => {}
        }
    }
    None
}

/// Divide por `kw` (AND/OR, sem diferenciar maiúsculas) só fora de aspas e de parênteses.
fn split_top(s: &str, kw: &str) -> Result<Vec<String>, String> {
    let b = s.as_bytes();
    let (mut parts, mut start, mut depth, mut quote) = (Vec::new(), 0usize, 0i32, None::<u8>);
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        match quote {
            Some(q) => {
                if c == q {
                    quote = None;
                }
            }
            None => match c {
                b'"' | b'\'' => quote = Some(c),
                b'(' => depth += 1,
                b')' => {
                    depth -= 1;
                    if depth < 0 {
                        return Err("Parêntese ')' sem abertura no PQL.".into());
                    }
                }
                _ if depth == 0
                    && c.is_ascii_whitespace()
                    && s.get(i + 1..i + 1 + kw.len()).is_some_and(|w| w.eq_ignore_ascii_case(kw))
                    && b.get(i + 1 + kw.len()).map_or(true, |n| n.is_ascii_whitespace() || *n == b'(') =>
                {
                    parts.push(s[start..i].to_string());
                    start = i + 1 + kw.len();
                    i = start;
                    continue;
                }
                _ => {}
            },
        }
        i += 1;
    }
    if quote.is_some() {
        return Err("Aspas sem fechamento no PQL.".into());
    }
    if depth != 0 {
        return Err("Parêntese '(' sem fechamento no PQL.".into());
    }
    parts.push(s[start..].to_string());
    Ok(parts)
}

/// Uma condição simples (sem AND/OR) vira um pedaço de SQL.
fn pql_clause(clause: &str, binds: &mut Vec<String>, today: &str) -> Result<String, String> {
    let mut out = String::new();
    let sql = &mut out;
    if clause.eq_ignore_ascii_case("isOverdue()") {
        binds.push(today.to_string());
        sql.push_str(&format!(
            "s.state_group IN ('backlog','unstarted','started') AND i.target_date IS NOT NULL AND i.target_date < ?{}",
            binds.len()
        ));
    } else if clause.eq_ignore_ascii_case("hasNoLabel()") {
        sql.push_str("NOT EXISTS (SELECT 1 FROM issue_labels il WHERE il.issue_id = i.id)");
    } else if clause.eq_ignore_ascii_case("isTopLevel()") {
        sql.push_str("i.parent_id IS NULL");
    } else if clause.eq_ignore_ascii_case("isSubWorkItem()") {
        sql.push_str("i.parent_id IS NOT NULL");
    } else if clause.eq_ignore_ascii_case("stateGroup IN openStates()") {
        sql.push_str("s.state_group IN ('backlog','unstarted','started')");
    } else if clause.eq_ignore_ascii_case("stateGroup IN closedStates()") {
        sql.push_str("s.state_group IN ('completed','cancelled')");
    } else if clause.eq_ignore_ascii_case("stateGroup IN activeStates()") {
        sql.push_str("s.state_group IN ('unstarted','started')");
    } else if let Some((lhs, rhs)) = split_in_clause(clause) {
        let col = map_pql_col(lhs)?;
        let vals: Vec<String> = rhs
            .trim_start_matches('(')
            .trim_end_matches(')')
            .split(',')
            .map(|v| resolve_pql_val(v, today))
            .filter(|v| !v.is_empty())
            .collect();
        if vals.is_empty() {
            return Err(format!("Lista vazia em IN: '{clause}'"));
        }
        let mut placeholders = Vec::with_capacity(vals.len());
        for v in vals {
            binds.push(v);
            placeholders.push(format!("?{}", binds.len()));
        }
        sql.push_str(&format!("{col} IN ({})", placeholders.join(",")));
    } else if let Some((lhs, rhs)) = clause.split_once('~') {
        let field = lhs.trim();
        let val = unquote(rhs.trim());
        let like = format!("%{val}%");
        binds.push(like);
        match field {
            "title" => sql.push_str(&format!("i.name LIKE ?{}", binds.len())),
            "text" => sql.push_str(&format!(
                "(i.name LIKE ?{0} OR i.description_stripped LIKE ?{0})",
                binds.len()
            )),
            "id" => sql.push_str(&format!(
                "(p.identifier || '-' || CAST(i.sequence_id AS TEXT)) LIKE ?{}",
                binds.len()
            )),
            _ => return Err(format!("Campo PQL desconhecido para '~': {field}")),
        }
    } else if let Some((lhs, rhs)) = clause.split_once("!=") {
        let col = map_pql_col(lhs.trim())?;
        binds.push(resolve_pql_val(rhs.trim(), today));
        sql.push_str(&format!("{col} != ?{}", binds.len()));
    } else if let Some((lhs, rhs)) = clause.split_once(">=") {
        let col = map_pql_col(lhs.trim())?;
        binds.push(resolve_pql_val(rhs.trim(), today));
        sql.push_str(&format!("{col} >= ?{}", binds.len()));
    } else if let Some((lhs, rhs)) = clause.split_once("<=") {
        let col = map_pql_col(lhs.trim())?;
        binds.push(resolve_pql_val(rhs.trim(), today));
        sql.push_str(&format!("{col} <= ?{}", binds.len()));
    } else if let Some((lhs, rhs)) = clause.split_once('=') {
        let field = lhs.trim();
        let val = resolve_pql_val(rhs.trim(), today);
        if field == "label" {
            binds.push(val);
            sql.push_str(&format!(
                "EXISTS (SELECT 1 FROM issue_labels il WHERE il.issue_id = i.id AND il.label_id = ?{})",
                binds.len()
            ));
        } else {
            let col = map_pql_col(field)?;
            binds.push(val);
            sql.push_str(&format!("{col} = ?{}", binds.len()));
        }
    } else if let Some((lhs, rhs)) = clause.split_once('<') {
        let col = map_pql_col(lhs.trim())?;
        binds.push(resolve_pql_val(rhs.trim(), today));
        sql.push_str(&format!("{col} < ?{}", binds.len()));
    } else if let Some((lhs, rhs)) = clause.split_once('>') {
        let col = map_pql_col(lhs.trim())?;
        binds.push(resolve_pql_val(rhs.trim(), today));
        sql.push_str(&format!("{col} > ?{}", binds.len()));
    } else {
        return Err(format!("Expressão PQL inválida: '{clause}'. Chame get_pql_reference para sintaxe suportada."));
    }
    Ok(format!("({out})"))
}

fn split_in_clause(clause: &str) -> Option<(&str, &str)> {
    let upper = clause.to_ascii_uppercase();
    let pos = upper.find(" IN ")?;
    Some((clause[..pos].trim(), clause[pos + 4..].trim()))
}

fn map_pql_col(field: &str) -> Result<&'static str, String> {
    match field {
        "priority" => Ok("i.priority"),
        "stateGroup" => Ok("s.state_group"),
        "state" => Ok("i.state_id"),
        "project" => Ok("i.project_id"),
        "dueDate" => Ok("i.target_date"),
        "startDate" => Ok("i.start_date"),
        "createdAt" => Ok("i.created_at"),
        "updatedAt" => Ok("i.updated_at"),
        "id" => Ok("(p.identifier || '-' || CAST(i.sequence_id AS TEXT))"),
        other => Err(format!("Campo PQL não suportado: '{other}'")),
    }
}

fn unquote(s: &str) -> String {
    s.trim().trim_matches('"').trim_matches('\'').to_string()
}

fn resolve_pql_val(s: &str, today: &str) -> String {
    let u = unquote(s);
    if u.eq_ignore_ascii_case("today()") {
        today.to_string()
    } else {
        u
    }
}

// ---------------- MÁSCARAS E VALIDAÇÕES PT-BR ----------------

/// Máscara progressiva de data brasileira DD/MM/AAAA enquanto o usuário digita.
pub fn mask_date_br(raw: &str) -> String {
    let digits: Vec<char> = raw.chars().filter(|c| c.is_ascii_digit()).take(8).collect();
    match digits.len() {
        0..=2 => digits.into_iter().collect(),
        3..=4 => {
            let d: String = digits[0..2].iter().collect();
            let m: String = digits[2..].iter().collect();
            format!("{d}/{m}")
        }
        _ => {
            let d: String = digits[0..2].iter().collect();
            let m: String = digits[2..4].iter().collect();
            let y: String = digits[4..].iter().collect();
            format!("{d}/{m}/{y}")
        }
    }
}

/// Converte data ISO `AAAA-MM-DD` do banco para exibição `DD/MM/AAAA` em pt-BR.
pub fn iso_to_date_br(iso: &str) -> String {
    let s = iso.trim();
    if s.len() >= 10 {
        let core = &s[0..10];
        let parts: Vec<&str> = core.split('-').collect();
        if parts.len() == 3 && parts[0].len() == 4 && parts[1].len() == 2 && parts[2].len() == 2 {
            return format!("{}/{}/{}", parts[2], parts[1], parts[0]);
        }
    }
    s.to_string()
}

/// Valida uma data digitada em `DD/MM/AAAA` (ou `AAAA-MM-DD`) e retorna ISO `AAAA-MM-DD`.
pub fn parse_date_br_to_iso(input: &str) -> Result<Option<String>, String> {
    let s = input.trim();
    if s.is_empty() {
        return Ok(None);
    }
    if let Some((d_str, rest)) = s.split_once('/') {
        if let Some((m_str, y_str)) = rest.split_once('/') {
            if d_str.len() == 2 && m_str.len() == 2 && y_str.len() == 4 {
                if let (Ok(d), Ok(m), Ok(y)) = (
                    d_str.parse::<u32>(),
                    m_str.parse::<u32>(),
                    y_str.parse::<i32>(),
                ) {
                    if (1970..=2100).contains(&y) {
                        if let Some(nd) = chrono::NaiveDate::from_ymd_opt(y, m, d) {
                            return Ok(Some(nd.format("%Y-%m-%d").to_string()));
                        }
                    }
                }
            }
        }
        return Err(format!(
            "Data inválida ('{s}'). Informe um dia real no formato DD/MM/AAAA (ex.: 15/12/2026)."
        ));
    }
    if chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d").is_ok() {
        return Ok(Some(s.to_string()));
    }
    Err(format!(
        "Data incompleta ou inválida ('{s}'). Use DD/MM/AAAA (ex.: 15/12/2026)."
    ))
}

/// Máscara de sigla de projeto: letras/números maiúsculos sem espaço (máx. 10).
pub fn mask_project_ident(raw: &str) -> String {
    raw.chars()
        .filter_map(fold_ascii_alnum)
        .take(10)
        .collect()
}

/// Sugere automaticamente uma sigla de 2–4 letras a partir do nome do projeto.
pub fn suggest_project_ident(name: &str) -> String {
    let stop = ["DE", "DA", "DO", "DAS", "DOS", "E", "EM", "PARA", "COM"];
    let words: Vec<String> = name
        .split_whitespace()
        .map(|w| w.chars().filter_map(fold_ascii_alnum).collect::<String>())
        .filter(|w| !w.is_empty() && !stop.contains(&w.as_str()))
        .collect();
    if words.is_empty() {
        return String::new();
    }
    if words.len() == 1 {
        return words[0].chars().take(4).collect();
    }
    let mut sigla: String = words
        .iter()
        .filter_map(|w| w.chars().next())
        .take(4)
        .collect();
    if sigla.len() < 3 {
        for ch in words[0].chars().skip(1) {
            if sigla.len() >= 3 {
                break;
            }
            sigla.push(ch);
        }
    }
    sigla
}

fn fold_ascii_alnum(c: char) -> Option<char> {
    if c.is_ascii_alphanumeric() {
        return Some(c.to_ascii_uppercase());
    }
    match c {
        'á' | 'à' | 'â' | 'ã' | 'Á' | 'À' | 'Â' | 'Ã' => Some('A'),
        'é' | 'ê' | 'É' | 'Ê' => Some('E'),
        'í' | 'Í' => Some('I'),
        'ó' | 'ô' | 'õ' | 'Ó' | 'Ô' | 'Õ' => Some('O'),
        'ú' | 'ü' | 'Ú' | 'Ü' => Some('U'),
        'ç' | 'Ç' => Some('C'),
        _ => None,
    }
}

/// Máscara para cor hexadecimal `#RRGGBB`.
pub fn mask_hex_color(raw: &str) -> String {
    let hex: String = raw
        .chars()
        .filter(|c| c.is_ascii_hexdigit())
        .take(6)
        .map(|c| c.to_ascii_uppercase())
        .collect();
    if hex.is_empty() && !raw.starts_with('#') {
        String::new()
    } else {
        format!("#{hex}")
    }
}

pub fn validate_hex_color(raw: &str) -> Result<String, String> {
    let s = raw.trim().trim_start_matches('#');
    if s.len() == 6 && s.chars().all(|c| c.is_ascii_hexdigit()) {
        Ok(format!("#{}", s.to_ascii_uppercase()))
    } else {
        Err("Cor inválida: informe 6 dígitos hexadecimais (ex.: #009FF5).".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn csv_semicolon_skip_existing_and_export_roundtrip() {
        let db = Db::open_in_memory().unwrap();
        let pid = db.list_projects(false).unwrap()[0].id.clone();
        let (ok, _) = db.import_issues_csv(&pid, "nome;prioridade\r\nA;alta\r\nB;baixa\r\nA;alta\r\n", true).unwrap();
        assert_eq!(ok, 2, "duplicata na mesma planilha é ignorada");
        let (ok, _) = db.import_issues_csv(&pid, "nome;prioridade\nA;alta\nC;baixa\n", true).unwrap();
        assert_eq!(ok, 1, "A já existe no projeto");
        // o que o export gera (aspas, vírgula e quebra de linha na descrição) volta igual no import
        db.import_issues_csv(&pid, "nome,descricao\nX,\"a, \"\"b\"\"\nlinha2\"\n", false).unwrap();
        let csv = db.export_issues_csv().unwrap();
        let db2 = Db::open_in_memory().unwrap();
        let pid2 = db2.list_projects(false).unwrap()[0].id.clone();
        let (n, e) = db2.import_issues_csv(&pid2, &csv, false).unwrap();
        assert!(e.is_empty() && n >= 4, "{e:?} {n}");
        let x = db2.list_issues(&IssueFilter::default()).unwrap().into_iter().find(|i| i.name == "X").unwrap();
        // a descrição indexada (stripped) normaliza quebras de linha em espaço
        assert_eq!(x.description_stripped.trim(), "a, \"b\" linha2");
    }

    #[test]
    fn csv_import_roundtrip_and_errors() {
        let db = Db::open_in_memory().unwrap();
        let pid = db.list_projects(false).unwrap()[0].id.clone();
        let csv = "nome,prioridade,etiquetas,descricao\r\n\"Tarefa, com vírgula\",alta,\"bug; novo\",\"linha1\nlinha2 \"\"x\"\"\"\r\n,,,\r\n'=cmd,urgent,,\r\n";
        let (ok, erros) = db.import_issues_csv(&pid, csv, false).unwrap();
        assert_eq!((ok, erros.len()), (2, 0));
        let issues = db.list_issues(&IssueFilter::default()).unwrap();
        let t = issues.iter().find(|i| i.name == "Tarefa, com vírgula").unwrap();
        assert_eq!(t.priority, "high");
        assert_eq!(t.label_names.len(), 2);
        assert!(issues.iter().any(|i| i.name == "=cmd"));
        assert!(db.import_issues_csv(&pid, "x,y\n1,2", false).is_err());
    }

    #[test]
    fn csv_escapes_and_has_header() {
        let db = Db::open_in_memory().unwrap();
        let csv = db.export_issues_csv().unwrap();
        assert!(csv.starts_with("chave,nome,"));
        assert!(csv.lines().all(|l| !l.contains(",=")));
    }

    #[test]
    fn export_json_has_core_tables_and_no_fts() {
        let db = Db::open_in_memory().unwrap();
        let v = db.export_json().unwrap();
        assert!(v.get("users").is_some());
        assert!(v.as_object().unwrap().keys().all(|k| !k.contains("_fts")));
    }

    #[test]
    fn backup_daily_copies_once() {
        let dir = std::env::temp_dir().join(format!("nexo-bk-{}", std::process::id()));
        let db = Db::open(&dir.join("t.db")).unwrap();
        assert!(db.backup_daily().unwrap().is_some());
        assert!(db.backup_daily().unwrap().is_none());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn sequence_monotonic_and_completed_sync() {
        let db = Db::open_in_memory().unwrap();
        let p = db.create_project("Teste", "TST", "", "🧪").unwrap();
        let states = db.list_states(&p.id).unwrap();
        let done_id = states.iter().find(|s| s.group == "completed").unwrap().id.clone();

        let i1 = db
            .create_issue(CreateIssueInput {
                project_id: p.id.clone(),
                name: "Primeira tarefa".into(),
                priority: Some("high".into()),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(i1.key, "TST-1");
        assert!(i1.completed_at.is_none());

        db.delete_issue(&i1.id).unwrap();
        let i2 = db
            .create_issue(CreateIssueInput {
                project_id: p.id.clone(),
                name: "Segunda tarefa".into(),
                ..Default::default()
            })
            .unwrap();
        // Sequência nunca reutiliza TST-1 deletado
        assert_eq!(i2.key, "TST-2");

        // Mover para Concluído preenche completed_at e grava atividade
        let updated = db
            .update_issue(
                &i2.id,
                UpdateIssueInput {
                    state: Some(done_id),
                    ..Default::default()
                },
            )
            .unwrap();
        assert!(updated.completed_at.is_some());
        let acts = db.list_activities(&i2.id).unwrap();
        assert!(acts.len() >= 2);

        // Busca FTS5 e filtro PQL
        let found = db
            .list_issues(&IssueFilter {
                search: Some("Segunda".into()),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(found.len(), 1);

        let closed = db
            .list_issues(&IssueFilter {
                project_id: Some(p.id),
                pql: Some("stateGroup IN closedStates()".into()),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(closed.len(), 1);
    }

    #[test]
    fn cycles_modules_estimates_relations() {
        let db = Db::open_in_memory().unwrap();
        let p = db.create_project("Plano", "PLN", "", "").unwrap();
        let mk = |n: &str| {
            db.create_issue(CreateIssueInput { project_id: p.id.clone(), name: n.into(), ..Default::default() })
                .unwrap()
        };
        let (a, b) = (mk("A"), mk("B"));

        // Estimativa: exige sistema ativo e valor do sistema; trocar sistema limpa valores inválidos
        assert!(db.set_issue_estimate(&a.id, Some("5")).is_err());
        db.set_project_estimate_system(&p.id, "fibonacci").unwrap();
        assert!(db.set_issue_estimate(&a.id, Some("4")).is_err());
        db.set_issue_estimate(&a.id, Some("8")).unwrap();
        assert_eq!(db.get_issue(&a.id).unwrap().estimate_point.as_deref(), Some("8"));
        db.set_project_estimate_system(&p.id, "linear").unwrap();
        assert_eq!(db.get_issue(&a.id).unwrap().estimate_point, None);

        // Ciclos: datas válidas, sem sobreposição, um ciclo por item, transferência só após o fim
        let past = db.create_cycle(&p.id, "S1", "", Some("2020-01-01".into()), Some("2020-01-14".into())).unwrap();
        assert_eq!(past.status, "completed");
        assert!(db.create_cycle(&p.id, "X", "", Some("2020-01-10".into()), Some("2020-01-20".into())).is_err());
        assert!(db.create_cycle(&p.id, "X", "", Some("2020-02-10".into()), None).is_err());
        let next = db.create_cycle(&p.id, "S2", "", Some("2999-01-01".into()), Some("2999-01-14".into())).unwrap();
        assert_eq!(next.status, "upcoming");
        assert!(db.set_issue_cycle(&a.id, Some(&past.id)).is_err()); // ciclo encerrado não recebe itens
        db.conn.execute("INSERT INTO cycle_issues (issue_id, cycle_id) VALUES (?1, ?2)", params![a.id, past.id]).unwrap();
        db.set_issue_cycle(&b.id, Some(&next.id)).unwrap();
        assert_eq!(db.transfer_cycle_issues(&past.id, &next.id).unwrap(), 1);
        assert_eq!(db.get_issue(&a.id).unwrap().cycle_id.as_deref(), Some(next.id.as_str()));
        assert_eq!(db.get_cycle(&next.id).unwrap().total_issues, 2);
        assert!(db.transfer_cycle_issues(&next.id, &past.id).is_err());
        assert_eq!(db.cycle_burndown(&past.id).unwrap().len(), 14);

        // Módulos: N:N, filtro de itens, status validado
        let m1 = db.create_module(&p.id, "Login", "", None, None, None).unwrap();
        let m2 = db.create_module(&p.id, "Busca", "", Some("in-progress"), None, None).unwrap();
        assert!(db.create_module(&p.id, "X", "", Some("feito"), None, None).is_err());
        db.update_issue(&a.id, UpdateIssueInput { modules: Some(vec![m1.id.clone(), m2.id.clone()]), ..Default::default() }).unwrap();
        assert_eq!(db.get_issue(&a.id).unwrap().module_ids.len(), 2);
        let in_m1 = db.list_issues(&IssueFilter { module_id: Some(m1.id.clone()), ..Default::default() }).unwrap();
        assert_eq!(in_m1.len(), 1);
        assert_eq!(db.get_module(&m1.id).unwrap().total_issues, 1);

        // Relações: inverso no outro lado, bloqueio, sem duplicar nem auto-relação
        db.create_relation(&a.id, &b.id, "blocking").unwrap();
        assert_eq!(db.list_relations(&a.id).unwrap()[0].relation_type, "blocking");
        assert_eq!(db.list_relations(&b.id).unwrap()[0].relation_type, "blocked_by");
        assert!(db.get_issue(&b.id).unwrap().is_blocked);
        assert!(!db.get_issue(&a.id).unwrap().is_blocked);
        assert!(db.create_relation(&b.id, &a.id, "relates_to").is_err());
        assert!(db.create_relation(&a.id, &a.id, "relates_to").is_err());
        db.delete_relation(&b.id, &a.id).unwrap();
        assert!(db.list_relations(&a.id).unwrap().is_empty());
    }

    #[test]
    fn masks_and_br_dates_validation() {
        assert_eq!(mask_date_br("15122026"), "15/12/2026");
        assert_eq!(mask_date_br("151"), "15/1");
        assert_eq!(mask_date_br("15"), "15");
        assert_eq!(iso_to_date_br("2026-12-15"), "15/12/2026");
        assert_eq!(
            parse_date_br_to_iso("15/12/2026").unwrap(),
            Some("2026-12-15".to_string())
        );
        assert!(parse_date_br_to_iso("31/02/2026").is_err());
        assert!(parse_date_br_to_iso("15/12").is_err());
        assert_eq!(parse_date_br_to_iso("  ").unwrap(), None);

        assert_eq!(mask_project_ident("web-app 2"), "WEBAPP2");
        assert_eq!(suggest_project_ident("Portal do Cliente"), "PC".chars().chain("O".chars()).collect::<String>());
        assert_eq!(suggest_project_ident("Financeiro"), "FINA");
        assert_eq!(mask_hex_color("009ff5"), "#009FF5");
        assert!(validate_hex_color("#009FF5").is_ok());
        assert!(validate_hex_color("#12").is_err());
    }

    /// Monta um projeto com itens de perfis diferentes e devolve as chaves que o PQL retorna.
    fn pql_fixture() -> (Db, String) {
        let db = Db::open_in_memory().unwrap();
        let p = db.create_project("Pql", "PQL", "", "🧪").unwrap();
        let st = db.list_states(&p.id).unwrap();
        let done = st.iter().find(|s| s.group == "completed").unwrap().id.clone();
        let label = db.create_label(&p.id, "bug", "#ff0000", "", None).unwrap().id;
        let mk = |name: &str, prio: &str, due: Option<&str>| {
            db.create_issue(CreateIssueInput {
                project_id: p.id.clone(),
                name: name.into(),
                priority: Some(prio.into()),
                target_date: due.map(String::from),
                ..Default::default()
            })
            .unwrap()
        };
        let a = mk("Corrigir login", "urgent", Some("2000-01-01")); // PQL-1 atrasado
        let b = mk("Escrever docs", "low", Some("2999-01-01")); // PQL-2 no futuro
        let c = mk("Deploy \"final\"", "high", None); // PQL-3
        db.update_issue(&b.id, UpdateIssueInput { state: Some(done), ..Default::default() }).unwrap(); // PQL-2 concluído
        db.update_issue(&a.id, UpdateIssueInput { labels: Some(vec![label]), ..Default::default() }).unwrap();
        db.create_issue(CreateIssueInput { project_id: p.id.clone(), name: "Filho".into(), parent: Some(c.id.clone()), ..Default::default() }).unwrap(); // PQL-4
        (db, p.id)
    }

    fn pql_keys(db: &Db, pid: &str, pql: &str) -> Result<Vec<String>, String> {
        let mut k: Vec<String> = db
            .list_issues(&IssueFilter { project_id: Some(pid.into()), pql: Some(pql.into()), ..Default::default() })?
            .into_iter()
            .map(|i| i.key)
            .collect();
        k.sort();
        Ok(k)
    }

    #[test]
    fn pql_predicates_and_comparisons() {
        let (db, pid) = pql_fixture();
        let q = |s: &str| pql_keys(&db, &pid, s).unwrap();
        assert_eq!(q(""), ["PQL-1", "PQL-2", "PQL-3", "PQL-4"]);
        assert_eq!(q("priority = \"urgent\""), ["PQL-1"]);
        assert_eq!(q("priority != 'urgent'"), ["PQL-2", "PQL-3", "PQL-4"]);
        assert_eq!(q("priority IN (high, low)"), ["PQL-2", "PQL-3"]);
        assert_eq!(q("stateGroup IN closedStates()"), ["PQL-2"]);
        assert_eq!(q("stateGroup IN openStates()"), ["PQL-1", "PQL-3", "PQL-4"]);
        assert_eq!(q("stateGroup = completed"), ["PQL-2"]);
        assert_eq!(q("isOverdue()"), ["PQL-1"]); // o concluído com prazo futuro e o sem prazo não contam
        assert_eq!(q("dueDate < today()"), ["PQL-1"]);
        assert_eq!(q("dueDate >= today()"), ["PQL-2"]);
        assert_eq!(q("hasNoLabel()"), ["PQL-2", "PQL-3", "PQL-4"]);
        assert_eq!(q("isTopLevel()"), ["PQL-1", "PQL-2", "PQL-3"]);
        assert_eq!(q("isSubWorkItem()"), ["PQL-4"]);
        assert_eq!(q("id = \"PQL-3\""), ["PQL-3"]);
        assert_eq!(q("title ~ login"), ["PQL-1"]);
        assert_eq!(q("title ~ \"Corrigir login\""), ["PQL-1"], "valor com espaço entre aspas");
        assert_eq!(q("title ~ \"login AND docs\""), Vec::<String>::new(), "AND dentro de aspas faz parte do valor");
        assert_eq!(q("title ~ \"Deploy\" AND title ~ \"final\""), ["PQL-3"]);
        assert_eq!(q("isOverdue() and priority = urgent"), ["PQL-1"], "and em minúsculas e predicado");
    }

    #[test]
    fn pql_and_combinations_and_parentheses() {
        let (db, pid) = pql_fixture();
        let q = |s: &str| pql_keys(&db, &pid, s).unwrap();
        assert_eq!(q("(priority = high) AND (stateGroup IN openStates())"), ["PQL-3"]);
        assert_eq!(q("priority = high AND priority = low"), Vec::<String>::new());
        assert_eq!(q("isTopLevel() AND stateGroup IN openStates() AND hasNoLabel()"), ["PQL-3"]);
    }

    #[test]
    fn pql_errors_are_explicit_and_safe() {
        let (db, pid) = pql_fixture();
        for bad in ["foo = 1", "priority", "stateGroup IN ()", "dueDate ? 3", "x = 1; DROP TABLE issues"] {
            assert!(pql_keys(&db, &pid, bad).is_err(), "deveria falhar: {bad}");
        }
        // injeção vai como parâmetro, não como SQL: nada casa e a tabela segue intacta
        assert_eq!(pql_keys(&db, &pid, "title ~ \"'; DROP TABLE issues; --\"").unwrap(), Vec::<String>::new());
        assert_eq!(pql_keys(&db, &pid, "").unwrap().len(), 4);
    }

    #[test]
    fn pql_or_precedence_and_grouping() {
        let (db, pid) = pql_fixture();
        let q = |s: &str| pql_keys(&db, &pid, s).unwrap();
        // fixture: 1 urgent atrasado c/ etiqueta · 2 low concluído · 3 high · 4 sub-item de 3
        assert_eq!(q("priority = urgent OR priority = low"), ["PQL-1", "PQL-2"]);
        assert_eq!(q("priority = urgent or priority = high or priority = low"), ["PQL-1", "PQL-2", "PQL-3"]);
        // AND precede OR: urgent OU (high E sem etiqueta)
        assert_eq!(q("priority = urgent OR priority = high AND hasNoLabel()"), ["PQL-1", "PQL-3"]);
        // com parênteses o resultado muda: (urgent OU high) E sem etiqueta
        assert_eq!(q("(priority = urgent OR priority = high) AND hasNoLabel()"), ["PQL-3"]);
        assert_eq!(q("isOverdue() OR stateGroup IN closedStates()"), ["PQL-1", "PQL-2"]);
        // aninhado e com predicado negativo
        assert_eq!(q("((priority = low) OR (isSubWorkItem() AND priority != high)) AND stateGroup IN openStates()"), ["PQL-4"]);
        // OR e AND dentro de aspas ou IN fazem parte do valor
        assert_eq!(q("title ~ \"login OR docs\""), Vec::<String>::new());
        assert_eq!(q("title ~ \"Corrigir login\" OR title ~ \"Escrever docs\""), ["PQL-1", "PQL-2"]);
        assert_eq!(q("priority IN (urgent, low) OR id = PQL-3"), ["PQL-1", "PQL-2", "PQL-3"]);
        // um OR no meio de um valor sem aspas não é operador ("ORDEM" não é OR)
        assert_eq!(q("title ~ ORDEM"), Vec::<String>::new());
    }

    #[test]
    fn pql_malformed_boolean_expressions_fail() {
        let (db, pid) = pql_fixture();
        for bad in [
            "priority = urgent OR",
            "OR priority = urgent",
            "priority = urgent AND OR priority = low",
            "(priority = urgent",
            "priority = urgent)",
            "((priority = urgent) OR priority = low",
            "priority = \"urgent",
            "()",
            "priority = urgent OR (foo = 1)",
        ] {
            assert!(pql_keys(&db, &pid, bad).is_err(), "deveria falhar: {bad}");
        }
    }

    #[test]
    fn deleting_project_removes_its_issues_and_pages_everywhere() {
        let db = Db::open_in_memory().unwrap();
        let before = db.dashboard_stats().total_issues;
        let p = db.create_project("Temp", "TMP", "", "").unwrap();
        db.create_issue(CreateIssueInput { project_id: p.id.clone(), name: "Fantasma único".into(), ..Default::default() }).unwrap();
        db.create_page(Some(&p.id), None, "Página fantasma", "<p>x</p>").unwrap();
        assert_eq!(db.dashboard_stats().total_issues, before + 1);
        db.delete_project(&p.id).unwrap();
        let found = |q: &str| db.list_issues(&IssueFilter { search: Some(q.into()), ..Default::default() }).unwrap().len();
        assert_eq!(found("Fantasma"), 0, "busca global");
        assert_eq!(db.dashboard_stats().total_issues, before, "painel");
        assert!(db.list_pages(None, false).unwrap().iter().all(|p| p.name != "Página fantasma"));
        assert!(db.search_pages("fantasma").unwrap().is_empty());
    }

    #[test]
    fn strip_html_and_label_helpers() {
        assert_eq!(strip_html("<p>Olá <b>mundo</b></p><p>linha 2</p>"), "Olá mundo linha 2");
        assert_eq!(strip_html("<div>a</div>\n\n  <span>b</span>"), "a b");
        assert_eq!(strip_html("sem tags"), "sem tags");
        assert_eq!(strip_html(""), "");
        assert_eq!(strip_html("<br>"), "");

        // toda relação tem inverso, e o inverso do inverso volta ao original
        for t in ["blocked_by", "blocking", "relates_to", "duplicate", "duplicate_of", "start_before", "start_after", "finish_before", "finish_after", "implemented_by", "implements"] {
            if let Some(inv) = relation_inverse(t) {
                assert_eq!(relation_inverse(inv), Some(t), "{t} <-> {inv}");
            }
        }
        assert_eq!(relation_inverse("blocking"), Some("blocked_by"));
        assert_eq!(relation_inverse("relates_to"), Some("relates_to"));
        assert_eq!(relation_inverse("inexistente"), None);

        assert!(estimate_system_label_pt("fibonacci").starts_with("Fibonacci"));
        assert_eq!(estimate_system_label_pt("xpto"), "Sem estimativa");
        assert_eq!(module_status_label_pt("in-progress"), "Em andamento");
        assert_eq!(module_status_label_pt("xpto"), "—");
        for s in ["backlog", "planned", "in-progress", "paused", "completed", "cancelled"] {
            assert_ne!(module_status_label_pt(s), "—", "{s}");
        }
    }

    #[test]
    fn backup_rotation_keeps_seven_and_backup_is_usable() {
        let dir = std::env::temp_dir().join(format!("nexo-rot-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let db = Db::open(&dir.join("t.db")).unwrap();
        db.create_project("No backup", "BKP", "", "").unwrap();
        let bk = dir.join("backups");
        std::fs::create_dir_all(&bk).unwrap();
        for d in 1..=9 {
            std::fs::write(bk.join(format!("nexo-2020-01-0{d}.db")), b"velho").unwrap();
        }
        std::fs::write(bk.join("anotacao.txt"), b"nao e backup").unwrap();
        let made = db.backup_daily().unwrap().unwrap();
        let mut names: Vec<String> = std::fs::read_dir(&bk).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into()).collect();
        names.sort();
        let dbs: Vec<_> = names.iter().filter(|n| n.starts_with("nexo-")).collect();
        assert_eq!(dbs.len(), 7, "{names:?}");
        assert!(!names.contains(&"nexo-2020-01-01.db".to_string()) && !names.contains(&"nexo-2020-01-03.db".to_string()), "os mais antigos saem");
        assert!(names.contains(&"nexo-2020-01-09.db".to_string()));
        assert!(names.contains(&"anotacao.txt".to_string()), "arquivos que não são backup ficam");
        // o backup novo abre como banco completo, com os dados
        let copy = Db::open(&made).unwrap();
        assert!(copy.list_projects(false).unwrap().iter().any(|p| p.identifier == "BKP"));
        let _ = std::fs::remove_dir_all(dir);
    }
}
