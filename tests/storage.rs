//! Armazenamento: migração de bancos antigos, escolha das pastas/arquivos (inclusive nomes legados) e chave de API exigida.
//! Um único processo: as variáveis de ambiente são globais, então tudo roda em sequência dentro de um #[test].
use nexo::db::{default_data_dir, default_db_path, env_var, CreateIssueInput, Db};
use std::path::PathBuf;

fn tmp(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("nexo-st-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn clear_env() {
    for k in ["NEXO_DATA_DIR", "NEXO_DB_PATH", "PLANE_DATA_DIR", "PLANE_DB_PATH", "NEXO_PORT", "PLANE_PORT"] {
        std::env::remove_var(k);
    }
}

#[test]
fn storage_paths_and_migration() {
    clear_env();

    // --- NEXO_* vence PLANE_*; PLANE_* ainda funciona sozinho ---
    std::env::set_var("PLANE_PORT", "1111");
    assert_eq!(env_var("PORT").as_deref(), Some("1111"), "variável antiga ainda vale");
    std::env::set_var("NEXO_PORT", "2222");
    assert_eq!(env_var("PORT").as_deref(), Some("2222"), "a nova tem prioridade");
    std::env::remove_var("NEXO_PORT");
    std::env::remove_var("PLANE_PORT");
    assert_eq!(env_var("PORT"), None);

    // --- pasta de dados: DATA_DIR manda; DB_PATH manda mais ainda ---
    let dir = tmp("paths");
    std::env::set_var("NEXO_DATA_DIR", &dir);
    assert_eq!(default_data_dir(), dir);
    assert_eq!(default_db_path(), dir.join("nexo.db"));
    // banco antigo "plane.db" é reaproveitado só se o novo não existe
    std::fs::write(dir.join("plane.db"), b"").unwrap();
    assert_eq!(default_db_path(), dir.join("plane.db"), "legado reaproveitado");
    std::fs::write(dir.join("nexo.db"), b"").unwrap();
    assert_eq!(default_db_path(), dir.join("nexo.db"), "o novo vence quando os dois existem");
    std::env::set_var("PLANE_DATA_DIR", tmp("ignored")); // NEXO_ tem prioridade sobre PLANE_
    assert_eq!(default_data_dir(), dir);
    let explicit = dir.join("outro/arquivo.db");
    std::env::set_var("NEXO_DB_PATH", &explicit);
    assert_eq!(default_db_path(), explicit);
    // abrir cria as pastas que faltam
    let db = Db::open(&explicit).unwrap();
    assert!(explicit.exists());
    drop(db);
    clear_env();

    // --- banco antigo, sem as colunas acrescentadas depois: abre, migra e preserva os dados ---
    let old = tmp("migrate").join("antigo.db");
    let (pid, issue_id) = {
        let db = Db::open(&old).unwrap();
        let p = db.create_project("Legado", "LEG", "", "").unwrap();
        db.set_project_estimate_system(&p.id, "fibonacci").unwrap();
        let i = db.create_issue(CreateIssueInput { project_id: p.id.clone(), name: "Sobrevive".into(), ..Default::default() }).unwrap();
        (p.id, i.id)
    };
    {
        // simula a versão anterior do app: tira as colunas que vieram depois
        let raw = rusqlite::Connection::open(&old).unwrap();
        raw.execute_batch("ALTER TABLE issues DROP COLUMN estimate_point; ALTER TABLE projects DROP COLUMN estimate_system;").unwrap();
        let cols: i64 = raw.query_row("SELECT COUNT(*) FROM pragma_table_info('issues') WHERE name='estimate_point'", [], |r| r.get(0)).unwrap();
        assert_eq!(cols, 0, "preparação do banco antigo");
    }
    let db = Db::open(&old).expect("banco antigo deve abrir");
    let proj = db.get_project(&pid).unwrap();
    assert_eq!(proj.estimate_system, "none", "coluna nova com valor padrão");
    let iss = db.get_issue(&issue_id).unwrap();
    assert_eq!((iss.name.as_str(), iss.key.as_str(), iss.estimate_point.clone()), ("Sobrevive", "LEG-1", None));
    // e já funciona com os recursos novos
    db.set_project_estimate_system(&pid, "linear").unwrap();
    db.set_issue_estimate(&issue_id, Some("3")).unwrap();
    assert_eq!(db.get_issue(&issue_id).unwrap().estimate_point.as_deref(), Some("3"));
    // abrir de novo (migração idempotente) não muda nada
    drop(db);
    let again = Db::open(&old).unwrap();
    assert_eq!(again.get_issue(&issue_id).unwrap().estimate_point.as_deref(), Some("3"));
    assert_eq!(again.list_projects(false).unwrap().iter().filter(|p| p.identifier == "LEG").count(), 1);

    // banco que não é SQLite: erro claro, sem apagar o arquivo
    let junk = tmp("junk").join("lixo.db");
    std::fs::write(&junk, b"isto nao e um banco sqlite, e so texto qualquer ".repeat(10)).unwrap();
    assert!(Db::open(&junk).is_err());
    assert!(junk.exists(), "arquivo inválido não pode ser apagado");
}
