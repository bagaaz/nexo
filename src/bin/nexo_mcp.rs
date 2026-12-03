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
    if let Err(e) = run_stdio(&db) {
        eprintln!("Erro no transporte MCP stdio: {e}");
        std::process::exit(1);
    }
}
