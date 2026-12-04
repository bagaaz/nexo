//! Binários de verdade: `nexo-mcp` (stdio), `nexo mcp`, `nexo --restore` e `nexo --headless`.
use nexo::db::Db;
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

fn tmp(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("nexo-cli-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn cmd(bin: &str, dir: &Path) -> Command {
    let mut c = Command::new(bin);
    c.env("NEXO_DATA_DIR", dir).env("NEXO_DB_PATH", dir.join("nexo.db")).env_remove("NEXO_REQUIRE_API_KEY");
    c
}

fn mcp(dir: &Path, input: &str) -> (Vec<Value>, std::process::ExitStatus, String) {
    let mut child = cmd(env!("CARGO_BIN_EXE_nexo-mcp"), dir).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    child.stdin.take().unwrap().write_all(input.as_bytes()).unwrap(); // fecha o stdin ao soltar
    let out = child.wait_with_output().unwrap();
    let lines = String::from_utf8_lossy(&out.stdout).lines().filter(|l| !l.trim().is_empty()).map(|l| serde_json::from_str(l).unwrap_or_else(|_| panic!("linha não é JSON: {l}"))).collect();
    (lines, out.status, String::from_utf8_lossy(&out.stderr).into())
}

#[test]
fn mcp_stdio_session_with_real_tool_call() {
    let dir = tmp("mcp");
    let input = [
        json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}),
        json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
        json!({"jsonrpc":"2.0","id":2,"method":"ping"}),
        json!({"jsonrpc":"2.0","id":3,"method":"tools/list"}),
        json!({"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"project","arguments":{"action":"list"}}}),
        json!({"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"ferramenta_que_nao_existe","arguments":{}}}),
    ]
    .iter()
    .map(|v| v.to_string() + "\n")
    .collect::<String>()
        + "isto não é json\n";
    let (out, status, err) = mcp(&dir, &input);
    assert!(status.success(), "{status} {err}");
    // notificação não responde: 5 respostas com id + 1 erro de parse
    let by_id = |id: i64| out.iter().find(|v| v["id"] == id).unwrap_or_else(|| panic!("sem resposta {id}: {out:?}"));
    assert!(by_id(1)["result"].is_object());
    assert_eq!(by_id(2)["result"], json!({}));
    assert!(by_id(3)["result"]["tools"].as_array().unwrap().len() >= 11);
    assert!(by_id(4)["result"].to_string().contains("projects") || by_id(4)["result"].to_string().contains("results"), "{}", by_id(4));
    let bad = by_id(5);
    assert!(bad["error"].is_object() || bad["result"]["isError"] == true, "{bad}");
    assert!(out.iter().any(|v| v["error"]["code"] == -32700), "JSON inválido deve dar -32700: {out:?}");
    assert_eq!(out.len(), 6);
    // o banco foi criado e o backup diário feito
    assert!(dir.join("nexo.db").exists());
    assert!(dir.join("backups").is_dir(), "backup diário em backups/");
}

#[test]
fn mcp_stdio_mutation_persists_for_next_session() {
    let dir = tmp("mcp-persist");
    let call = |id: i64, args: Value| json!({"jsonrpc":"2.0","id":id,"method":"tools/call","params":{"name":"project","arguments":args}}).to_string() + "\n";
    let (out, st, _) = mcp(&dir, &call(1, json!({"action":"create","name":"Via MCP","identifier":"VMC"})));
    assert!(st.success() && out[0]["result"].to_string().contains("VMC"), "{out:?}");
    let (out, _, _) = mcp(&dir, &call(1, json!({"action":"list"})));
    assert!(out[0]["result"].to_string().contains("VMC"), "segunda sessão não viu o projeto: {out:?}");
    let db = Db::open(&dir.join("nexo.db")).unwrap();
    assert!(db.list_projects(false).unwrap().iter().any(|p| p.identifier == "VMC"));
}

#[test]
fn nexo_mcp_subcommand_behaves_like_nexo_mcp_binary() {
    let dir = tmp("sub");
    let mut child = cmd(env!("CARGO_BIN_EXE_nexo"), &dir).arg("mcp").stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().unwrap();
    child.stdin.take().unwrap().write_all(b"{\"jsonrpc\":\"2.0\",\"id\":7,\"method\":\"ping\"}\n").unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success());
    let v: Value = serde_json::from_slice(out.stdout.split(|b| *b == b'\n').next().unwrap()).unwrap();
    assert_eq!(v["id"], 7);
}

#[test]
fn restore_swaps_database_and_keeps_the_old_one() {
    let dir = tmp("restore");
    let db_path = dir.join("nexo.db");
    {
        let db = Db::open(&db_path).unwrap();
        db.create_project("Atual", "ATU", "", "").unwrap();
    }
    // backup com outro conteúdo, em outra pasta
    let bk = tmp("restore-src").join("backup.db");
    {
        let db = Db::open(&bk).unwrap();
        db.create_project("Do backup", "BKP", "", "").unwrap();
    }
    std::fs::write(dir.join("nexo.db-wal"), b"lixo").unwrap(); // sobras do banco antigo não podem contaminar o novo
    let out = cmd(env!("CARGO_BIN_EXE_nexo"), &dir).arg("--restore").arg(&bk).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    assert!(String::from_utf8_lossy(&out.stdout).contains("restaurado"));
    let idents = |p: &Path| Db::open(p).unwrap().list_projects(false).unwrap().into_iter().map(|p| p.identifier).collect::<Vec<_>>();
    assert!(idents(&db_path).contains(&"BKP".to_string()) && !idents(&db_path).contains(&"ATU".to_string()));
    assert!(idents(&dir.join("nexo.db.antes-restore")).contains(&"ATU".to_string()), "banco anterior guardado");
}

#[test]
fn restore_fails_cleanly_without_argument_or_with_missing_file() {
    let dir = tmp("restore-bad");
    let no_arg = cmd(env!("CARGO_BIN_EXE_nexo"), &dir).arg("--restore").output().unwrap();
    assert!(!no_arg.status.success());
    assert!(String::from_utf8_lossy(&no_arg.stderr).contains("uso: nexo --restore"));
    // backup inexistente: falha e o banco atual continua no lugar, com os dados
    Db::open(&dir.join("nexo.db")).unwrap().create_project("Intacto", "INT", "", "").unwrap();
    let missing = cmd(env!("CARGO_BIN_EXE_nexo"), &dir).arg("--restore").arg(dir.join("nao-existe.db")).output().unwrap();
    assert!(!missing.status.success());
    // arquivo que existe mas não é um banco do Nexo: mesma proteção
    std::fs::write(dir.join("lixo.db"), b"isto nao e sqlite").unwrap();
    let garbage = cmd(env!("CARGO_BIN_EXE_nexo"), &dir).arg("--restore").arg(dir.join("lixo.db")).output().unwrap();
    assert!(!garbage.status.success());
    assert!(String::from_utf8_lossy(&garbage.stderr).contains("Nada foi alterado"));
    assert!(!dir.join("nexo.db.antes-restore").exists());
    assert!(dir.join("nexo.db").exists(), "banco atual sumiu após restore com arquivo inexistente");
    assert!(Db::open(&dir.join("nexo.db")).unwrap().list_projects(false).unwrap().iter().any(|p| p.identifier == "INT"));
}

struct Headless(Child);
impl Drop for Headless {
    fn drop(&mut self) { let _ = self.0.kill(); let _ = self.0.wait(); }
}

#[test]
fn headless_server_serves_api_with_auth() {
    let dir = tmp("headless");
    let child = cmd(env!("CARGO_BIN_EXE_nexo"), &dir).arg("--headless").env("NEXO_PORT", "0").stdout(Stdio::piped()).stderr(Stdio::null()).spawn().unwrap();
    let mut h = Headless(child);
    let mut line = String::new();
    BufReader::new(h.0.stdout.take().unwrap()).read_line(&mut line).unwrap();
    let port: u16 = line.split("127.0.0.1:").nth(1).and_then(|r| r.split(' ').next()).and_then(|p| p.parse().ok()).unwrap_or_else(|| panic!("porta não encontrada em: {line}"));
    let base = format!("http://127.0.0.1:{port}");
    let end = Instant::now() + Duration::from_secs(10);
    while ureq::get(&format!("{base}/health")).call().is_err() {
        assert!(Instant::now() < end, "servidor não subiu");
        std::thread::sleep(Duration::from_millis(100));
    }
    let key = Db::open(&dir.join("nexo.db")).unwrap().get_settings().api_key;
    assert_eq!(ureq::get(&format!("{base}/api/v1/users/me/")).set("X-API-Key", &key).call().unwrap().status(), 200);
    assert!(matches!(ureq::get(&format!("{base}/api/v1/users/me/")).set("X-API-Key", "errada").call(), Err(ureq::Error::Status(401, _))));
    // escrita pelo processo externo fica no mesmo arquivo de banco
    let r = ureq::post(&format!("{base}/api/v1/workspaces/local/projects/")).set("X-API-Key", &key).send_string(r#"{"name":"Headless","identifier":"HDL"}"#).unwrap();
    assert_eq!(r.status(), 201);
    assert!(Db::open(&dir.join("nexo.db")).unwrap().list_projects(false).unwrap().iter().any(|p| p.identifier == "HDL"));
}

#[test]
fn require_api_key_mode_rejects_anonymous_requests() {
    let dir = tmp("reqkey");
    let child = cmd(env!("CARGO_BIN_EXE_nexo"), &dir).arg("--headless").env("NEXO_PORT", "0").env("NEXO_REQUIRE_API_KEY", "1").stdout(Stdio::piped()).stderr(Stdio::null()).spawn().unwrap();
    let mut h = Headless(child);
    let mut line = String::new();
    BufReader::new(h.0.stdout.take().unwrap()).read_line(&mut line).unwrap();
    let port: u16 = line.split("127.0.0.1:").nth(1).and_then(|r| r.split(' ').next()).and_then(|p| p.parse().ok()).unwrap_or_else(|| panic!("porta não encontrada em: {line}"));
    let base = format!("http://127.0.0.1:{port}");
    let end = Instant::now() + Duration::from_secs(10);
    while ureq::get(&format!("{base}/health")).call().is_err() {
        assert!(Instant::now() < end, "servidor não subiu");
        std::thread::sleep(Duration::from_millis(100));
    }
    let key = Db::open(&dir.join("nexo.db")).unwrap().get_settings().api_key;
    let status = |r: Result<ureq::Response, ureq::Error>| match r { Ok(r) => r.status(), Err(ureq::Error::Status(c, _)) => c, Err(e) => panic!("{e}") };
    // sem chave: nada de dados, nem pela REST nem pelo MCP
    assert_eq!(status(ureq::get(&format!("{base}/api/v1/users/me/")).call()), 401);
    assert_eq!(status(ureq::get(&format!("{base}/api/v1/workspaces/local/projects/")).call()), 401);
    assert_eq!(status(ureq::post(&format!("{base}/mcp")).send_string(r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#)), 401);
    assert_eq!(status(ureq::get(&format!("{base}/api/v1/export/")).call()), 401);
    // chave errada continua barrada, a certa passa
    assert_eq!(status(ureq::get(&format!("{base}/api/v1/users/me/")).set("X-API-Key", "errada").call()), 401);
    assert_eq!(status(ureq::get(&format!("{base}/api/v1/users/me/")).set("X-API-Key", &key).call()), 200);
    assert_eq!(status(ureq::post(&format!("{base}/mcp")).set("X-API-Key", &key).send_string(r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#)), 200);
    // health e preflight CORS seguem abertos
    assert_eq!(status(ureq::get(&format!("{base}/health")).call()), 200);
    assert_eq!(status(ureq::request("OPTIONS", &format!("{base}/api/v1/projects/")).call()), 204);
}

/// Sobe o binário com `args` e devolve (processo, porta, stderr lido até a linha de "ativo").
fn start_server(dir: &Path, args: &[&str]) -> (Headless, u16, std::process::ChildStderr) {
    let child = cmd(env!("CARGO_BIN_EXE_nexo"), dir).args(args).env("NEXO_PORT", "0").stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    let mut h = Headless(child);
    let mut line = String::new();
    BufReader::new(h.0.stdout.take().unwrap()).read_line(&mut line).unwrap();
    let port: u16 = line.rsplit(':').next().and_then(|r| r.split(' ').next()).and_then(|p| p.parse().ok()).unwrap_or_else(|| panic!("porta não encontrada em: {line}"));
    let end = Instant::now() + Duration::from_secs(10);
    while ureq::get(&format!("http://127.0.0.1:{port}/health")).call().is_err() {
        assert!(Instant::now() < end, "servidor não subiu");
        std::thread::sleep(Duration::from_millis(100));
    }
    let err = h.0.stderr.take().unwrap();
    (h, port, err)
}

fn status(r: Result<ureq::Response, ureq::Error>) -> u16 {
    match r { Ok(r) => r.status(), Err(ureq::Error::Status(c, _)) => c, Err(e) => panic!("{e}") }
}

#[test]
fn server_mode_listens_on_the_network_and_forces_the_api_key() {
    let dir = tmp("server");
    let (h, port, mut stderr) = start_server(&dir, &["--server"]);
    let url = format!("http://127.0.0.1:{port}/api/v1/users/me/");
    // 0.0.0.0 é alcançável por 127.0.0.1; sem NEXO_REQUIRE_API_KEY a chave é obrigatória mesmo assim
    assert_eq!(status(ureq::get(&url).call()), 401, "servidor na rede aceitou requisição anônima");
    let key = Db::open(&dir.join("nexo.db")).unwrap().get_settings().api_key;
    assert_eq!(status(ureq::get(&url).set("X-API-Key", &key).call()), 200);
    assert_eq!(status(ureq::get(&format!("http://127.0.0.1:{port}/health")).call()), 200, "/health segue aberto");
    drop(h); // mata o processo para o stderr chegar ao fim
    let mut text = String::new();
    std::io::Read::read_to_string(&mut stderr, &mut text).unwrap();
    assert!(text.contains("AVISO") && text.contains("TLS"), "faltou o aviso de TLS: {text}");
}

#[test]
fn loopback_bind_stays_open_without_warning_and_env_var_is_honoured() {
    // --server --bind 127.0.0.1: só esta máquina, então não força a chave nem avisa
    let dir = tmp("server-lo");
    let (h, port, mut stderr) = start_server(&dir, &["--server", "--bind", "127.0.0.1"]);
    assert_eq!(status(ureq::get(&format!("http://127.0.0.1:{port}/api/v1/users/me/")).call()), 200);
    drop(h);
    let mut text = String::new();
    std::io::Read::read_to_string(&mut stderr, &mut text).unwrap();
    assert!(!text.contains("AVISO"), "{text}");

    // NEXO_BIND=0.0.0.0 sem --server (modo headless) também expõe e força a chave
    let dir = tmp("server-env");
    let child = cmd(env!("CARGO_BIN_EXE_nexo"), &dir).arg("--headless").env("NEXO_PORT", "0").env("NEXO_BIND", "0.0.0.0").stdout(Stdio::piped()).stderr(Stdio::null()).spawn().unwrap();
    let mut h = Headless(child);
    let mut line = String::new();
    BufReader::new(h.0.stdout.take().unwrap()).read_line(&mut line).unwrap();
    let port: u16 = line.rsplit(':').next().and_then(|r| r.split(' ').next()).and_then(|p| p.parse().ok()).unwrap();
    let end = Instant::now() + Duration::from_secs(10);
    while ureq::get(&format!("http://127.0.0.1:{port}/health")).call().is_err() {
        assert!(Instant::now() < end);
        std::thread::sleep(Duration::from_millis(100));
    }
    assert_eq!(status(ureq::get(&format!("http://127.0.0.1:{port}/api/v1/users/me/")).call()), 401);
}

#[test]
fn bad_bind_address_fails_loudly_and_show_api_key_prints_the_key() {
    let dir = tmp("server-bad");
    let out = cmd(env!("CARGO_BIN_EXE_nexo"), &dir).args(["--server", "--bind", "999.1.1.1"]).env("NEXO_PORT", "0").output().unwrap();
    assert!(!out.status.success(), "endereço inválido não pode subir");
    assert!(String::from_utf8_lossy(&out.stderr).contains("Falha ao iniciar servidor HTTP"), "{}", String::from_utf8_lossy(&out.stderr));
    let out = cmd(env!("CARGO_BIN_EXE_nexo"), &dir).arg("--show-api-key").output().unwrap();
    let key = Db::open(&dir.join("nexo.db")).unwrap().get_settings().api_key;
    assert!(out.status.success() && String::from_utf8_lossy(&out.stdout).trim() == key, "{}", String::from_utf8_lossy(&out.stdout));
}
