use nexo::db::Db;
use nexo::mcp::run_stdio;

fn main() {
    let db = match Db::open_default() {
        Ok(d) => d,
        Err(e) => {
            eprintln!("Erro ao abrir banco Nexo: {e}");
            std::process::exit(1);
        }
    };
    if let Err(e) = db.backup_daily() {
        eprintln!("Backup diário falhou: {e}");
    }
    let res = run_stdio(&db);
    nexo::webhook::flush(std::time::Duration::from_secs(15));
    if let Err(e) = res {
        eprintln!("Erro no transporte MCP stdio: {e}");
        std::process::exit(1);
    }
}
