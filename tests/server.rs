//! Escuta da API: quais endereços contam como "só esta máquina" e o que muda quando a API é exposta.
use nexo::api::{is_loopback_host, spawn_http_server_on};
use nexo::db::Db;
use std::sync::Arc;

#[test]
fn loopback_detection() {
    for h in ["127.0.0.1", "127.1.2.3", "::1", "[::1]", "localhost", "LOCALHOST"] {
        assert!(is_loopback_host(h), "{h} deveria ser loopback");
    }
    for h in ["0.0.0.0", "::", "[::]", "192.168.0.10", "10.0.0.1", "exemplo.com", "", "127.0.0.1.evil.com", "999.1.1.1"] {
        assert!(!is_loopback_host(h), "{h} NÃO é loopback");
    }
}

fn db_path(tag: &str) -> std::path::PathBuf {
    let p = std::env::temp_dir().join(format!("nexo-srv-{tag}-{}.db", std::process::id()));
    let _ = std::fs::remove_file(&p);
    p
}

fn code(r: Result<ureq::Response, ureq::Error>) -> u16 {
    match r { Ok(r) => r.status(), Err(ureq::Error::Status(c, _)) => c, Err(e) => panic!("{e}") }
}

#[test]
fn exposed_bind_requires_the_key_and_loopback_does_not() {
    std::env::remove_var("NEXO_REQUIRE_API_KEY");
    std::env::remove_var("PLANE_REQUIRE_API_KEY");
    for (host, anon_ok) in [("127.0.0.1", true), ("localhost", true), ("::1", true), ("0.0.0.0", false), ("::", false)] {
        let path = db_path("bind");
        let key = Db::open(&path).unwrap().get_settings().api_key;
        let Ok(port) = spawn_http_server_on(host, path, 0, Arc::new(|| {})) else {
            assert!(host.contains(':'), "{host} deveria subir"); // IPv6 pode não existir no ambiente
            continue;
        };
        let url = format!("http://127.0.0.1:{port}/api/v1/users/me/");
        let url = if host.contains(':') { format!("http://[::1]:{port}/api/v1/users/me/") } else { url };
        let anon = code(ureq::get(&url).call());
        assert_eq!(anon, if anon_ok { 200 } else { 401 }, "{host}: anônimo");
        assert_eq!(code(ureq::get(&url).set("X-API-Key", &key).call()), 200, "{host}: com chave");
        assert_eq!(code(ureq::get(&url).set("X-API-Key", "errada").call()), 401, "{host}: chave errada");
    }
}

#[test]
fn exposed_server_also_protects_mcp_and_export() {
    let path = db_path("mcp");
    let key = Db::open(&path).unwrap().get_settings().api_key;
    let port = spawn_http_server_on("0.0.0.0", path, 0, Arc::new(|| {})).unwrap();
    let base = format!("http://127.0.0.1:{port}");
    let rpc = r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#;
    assert_eq!(code(ureq::post(&format!("{base}/mcp")).send_string(rpc)), 401);
    assert_eq!(code(ureq::post(&format!("{base}/mcp")).set("X-API-Key", &key).send_string(rpc)), 200);
    assert_eq!(code(ureq::get(&format!("{base}/api/v1/workspaces/local/export/?format=csv")).call()), 401);
    assert_eq!(code(ureq::get(&format!("{base}/api/v1/workspaces/local/projects/")).call()), 401);
    // preflight CORS não carrega dados e precisa continuar respondendo
    assert_eq!(code(ureq::request("OPTIONS", &format!("{base}/api/v1/workspaces/local/projects/")).call()), 204);
}

#[test]
fn bind_failures_are_reported() {
    let path = db_path("fail");
    let t = std::time::Instant::now();
    for bad in ["999.1.1.1", "exemplo.com", "", "0.0.0"] {
        let e = spawn_http_server_on(bad, path.clone(), 0, Arc::new(|| {})).unwrap_err();
        assert!(e.contains("inválido"), "{bad:?}: {e}");
    }
    assert!(t.elapsed().as_secs() < 2, "endereço inválido não pode ir ao DNS");
    // porta ocupada
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let busy = l.local_addr().unwrap().port();
    assert!(spawn_http_server_on("127.0.0.1", path, busy, Arc::new(|| {})).is_err());
}
