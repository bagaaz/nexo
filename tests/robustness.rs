//! Entradas hostis ou malformadas no servidor HTTP/MCP: nada pode derrubar o servidor nem devolver 500.
use nexo::api::spawn_http_server;
use nexo::db::Db;
use serde_json::Value;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::sync::Arc;

struct Srv { port: u16, key: String }

fn start(tag: &str) -> Srv {
    let path = std::env::temp_dir().join(format!("nexo-rob-{tag}-{}.db", std::process::id()));
    let _ = std::fs::remove_file(&path);
    let key = Db::open(&path).unwrap().get_settings().api_key;
    let port = spawn_http_server(path, 0, Arc::new(|| {})).unwrap();
    Srv { port, key }
}

impl Srv {
    /// HTTP cru: permite mandar bytes que o ureq não deixaria (UTF-8 inválido, Content-Length mentiroso).
    fn raw(&self, method: &str, path: &str, body: &[u8]) -> (u16, String) {
        let mut c = TcpStream::connect(("127.0.0.1", self.port)).unwrap();
        c.set_read_timeout(Some(std::time::Duration::from_secs(10))).unwrap();
        let head = format!("{method} {path} HTTP/1.1\r\nHost: x\r\nX-API-Key: {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", self.key, body.len());
        let _ = c.write_all(head.as_bytes());
        let _ = c.write_all(body);
        let mut out = Vec::new();
        let _ = c.read_to_end(&mut out);
        let text = String::from_utf8_lossy(&out).into_owned();
        let status = text.split_whitespace().nth(1).and_then(|s| s.parse().ok()).unwrap_or(0);
        (status, text.split("\r\n\r\n").nth(1).unwrap_or("").to_string())
    }
    fn alive(&self) {
        let (st, body) = self.raw("GET", "/health", b"");
        assert_eq!((st, body.contains("ok")), (200, true), "servidor morreu: {st} {body}");
    }
}

#[test]
fn malformed_and_oddly_shaped_bodies_never_crash_or_500() {
    let s = start("bodies");
    let base = "/api/v1/workspaces/local/projects/";
    let bodies: Vec<(&str, Vec<u8>)> = vec![
        ("json quebrado", b"{\"name\": ".to_vec()),
        ("array", b"[1,2,3]".to_vec()),
        ("string", b"\"oi\"".to_vec()),
        ("número", b"42".to_vec()),
        ("null", b"null".to_vec()),
        ("campos com tipo errado", br#"{"name": 123, "identifier": ["x"]}"#.to_vec()),
        ("UTF-8 inválido", vec![b'{', b'"', 0xff, 0xfe, b'"', b':', b'1', b'}']),
        ("aninhado fundo", format!("{}1{}", "[".repeat(5000), "]".repeat(5000)).into_bytes()),
        ("nome gigante", format!(r#"{{"name":"{}","identifier":"BIG"}}"#, "a".repeat(2_000_000)).into_bytes()),
    ];
    for (tag, b) in &bodies {
        let (st, resp) = s.raw("POST", base, b);
        assert!((400..500).contains(&st) || st == 201, "{tag}: status {st} {resp:.200}");
        s.alive();
    }
}

#[test]
fn hostile_paths_ids_and_query_params() {
    let s = start("paths");
    let ws = "/api/v1/workspaces/local";
    let long = "x".repeat(10_000);
    let paths = [
        format!("{ws}/projects/' OR 1=1 --/work-items/"),
        format!("{ws}/projects/%27%3B%20DROP%20TABLE%20issues%3B--/"),
        format!("{ws}/projects/../../etc/passwd/"),
        format!("{ws}/projects/%00/"),
        format!("{ws}/projects/%ff%fe/"),
        format!("{ws}/projects/{long}/"),
        format!("{ws}/projects/%F0%9F%98%80/work-items/"),
        format!("{ws}/projects//work-items//"),
        "/api/v1/".to_string(),
        "/api/".to_string(),
        "/".to_string(),
        "//".to_string(),
    ];
    for p in &paths {
        let (st, body) = s.raw("GET", p, b"");
        assert!((400..500).contains(&st) || st == 200, "GET {p:.60}: {st} {body:.120}");
    }
    s.alive();
    // dados continuam inteiros depois do "DROP TABLE"
    let (st, body) = s.raw("GET", &format!("{ws}/projects/"), b"");
    assert_eq!(st, 200, "{body}");

    let (st, _) = s.raw("POST", &format!("{ws}/projects/"), br#"{"name":"P","identifier":"PPP"}"#);
    assert_eq!(st, 201);
    let pid = serde_json::from_str::<Value>(&s.raw("GET", &format!("{ws}/projects/"), b"").1).unwrap()["results"][0]["id"].as_str().unwrap().to_string();
    for q in ["per_page=0", "per_page=-1", "per_page=999999999", "per_page=abc", "page=-5", "page=99999999999999999999", "per_page=&page=", "order_by=;DROP", "pql=%22", "pql=((((", "search=%00", "search=%27", "expand=%ff"] {
        let (st, body) = s.raw("GET", &format!("{ws}/projects/{pid}/work-items/?{q}"), b"");
        assert!(st == 200 || (400..500).contains(&st), "?{q}: {st} {body:.150}");
    }
    s.alive();
}

#[test]
fn mcp_http_survives_garbage_jsonrpc() {
    let s = start("mcp");
    let rpc = |body: &str| -> Value { serde_json::from_str(&s.raw("POST", "/mcp", body.as_bytes()).1).unwrap_or(Value::Null) };
    assert_eq!(rpc("{nope")["error"]["code"], -32700);
    assert_eq!(rpc("")["error"]["code"], -32700);
    // formas válidas de JSON mas não de requisição
    for b in ["[]", "42", "null", "\"x\"", "{}", r#"{"id":1}"#, r#"{"id":1,"method":42}"#, r#"{"id":1,"method":"tools/call"}"#, r#"{"id":1,"method":"tools/call","params":"x"}"#, r#"{"id":1,"method":"tools/call","params":{"name":42}}"#, r#"{"id":1,"method":"tools/call","params":{"name":"inexistente","arguments":{}}}"#, r#"{"id":1,"method":"tools/call","params":{"name":"project","arguments":"não é objeto"}}"#, r#"{"id":1,"method":"tools/call","params":{"name":"project","arguments":{"action":42}}}"#, r#"{"id":1,"method":"tools/call","params":{"name":"workitem","arguments":{"action":"get","id":{"a":1}}}}"#] {
        let (st, body) = s.raw("POST", "/mcp", b.as_bytes());
        assert!(st == 200 || st == 202, "{b}: {st} {body:.150}");
        s.alive();
    }
    // erro de ferramenta vem como resultado com isError, não como queda
    let r = rpc(r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"inexistente","arguments":{}}}"#);
    assert!(r["error"].is_object() || r["result"]["isError"] == true, "{r}");
    // lote JSON-RPC (array): hoje é ignorado em silêncio (202 sem corpo); só garante que não derruba nem dá 500
    let (st, _) = s.raw("POST", "/mcp", br#"[{"jsonrpc":"2.0","id":1,"method":"tools/list"}]"#);
    assert!(st == 200 || st == 202, "{st}");
    s.alive();
}

#[test]
fn many_parallel_clients_do_not_starve_the_server() {
    let s = Arc::new(start("par"));
    let hs: Vec<_> = (0..12).map(|i| {
        let s = s.clone();
        std::thread::spawn(move || {
            for n in 0..10 {
                let (st, _) = if (i + n) % 2 == 0 { s.raw("GET", "/api/v1/workspaces/local/projects/", b"") } else { s.raw("POST", "/mcp", br#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#) };
                assert_eq!(st, 200);
            }
        })
    }).collect();
    for h in hs { h.join().unwrap(); }
    s.alive();
}

#[test]
fn a_stalled_client_does_not_block_others() {
    let s = start("slow");
    // promete 1000 bytes de corpo e nunca envia
    let mut c = TcpStream::connect(("127.0.0.1", s.port)).unwrap();
    c.write_all(format!("POST /mcp HTTP/1.1\r\nHost: x\r\nX-API-Key: {}\r\nContent-Length: 1000\r\n\r\n{{", s.key).as_bytes()).unwrap();
    let t = std::time::Instant::now();
    let (st, _) = s.raw("GET", "/health", b"");
    assert_eq!(st, 200);
    assert!(t.elapsed().as_secs() < 5, "cliente parado bloqueou o servidor por {:?}", t.elapsed());
    drop(c);
}

#[test]
fn oversized_body_gets_413_and_the_server_keeps_working() {
    let s = start("big");
    // 17 MiB de um JSON válido: acima do teto de 16 MiB
    let big = format!(r#"{{"name":"{}","identifier":"BIG"}}"#, "a".repeat(17 << 20));
    let (st, body) = s.raw("POST", "/api/v1/workspaces/local/projects/", big.as_bytes());
    assert!(st == 413 || st == 0, "esperava 413 (ou conexão cortada), veio {st} {body:.100}");
    s.alive();
    // logo abaixo do teto ainda é aceito
    let ok = format!(r#"{{"name":"{}","identifier":"OKK"}}"#, "a".repeat(1 << 20));
    assert_eq!(s.raw("POST", "/api/v1/workspaces/local/projects/", ok.as_bytes()).0, 201);
    // o MCP tem o mesmo teto
    let (st, _) = s.raw("POST", "/mcp", "x".repeat(17 << 20).as_bytes());
    assert!(st == 413 || st == 0, "{st}");
    s.alive();
}
