//! Webhooks de ponta a ponta: servidor receptor real, cadastro pela API, assinatura, eventos, retry e log.
use nexo::api::spawn_http_server;
use nexo::db::{CreateIssueInput, Db};
use nexo::webhook::{hmac_sha256_hex, recent_deliveries};
use serde_json::{json, Value};
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;
use std::time::{Duration, Instant};

struct Got { path: String, event: String, signature: String, body: Vec<u8> }

/// Receptor que responde com os status dados (o último se repete) e entrega o que recebeu pelo canal.
fn receiver(statuses: Vec<u16>) -> (String, Receiver<Got>) {
    let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
    let base = format!("http://127.0.0.1:{}", server.server_addr().to_ip().unwrap().port());
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        let mut n = 0;
        for mut req in server.incoming_requests() {
            let hdr = |k: &'static str| req.headers().iter().find(|h| h.field.equiv(k)).map(|h| h.value.to_string()).unwrap_or_default();
            let (event, signature) = (hdr("X-Nexo-Event"), hdr("X-Nexo-Signature"));
            let mut body = Vec::new();
            let _ = std::io::Read::read_to_end(req.as_reader(), &mut body);
            let path = req.url().to_string();
            let code = statuses[n.min(statuses.len() - 1)];
            n += 1;
            let _ = req.respond(tiny_http::Response::empty(code));
            let _ = tx.send(Got { path, event, signature, body });
        }
    });
    (base, rx)
}

fn wait_until(secs: u64, mut f: impl FnMut() -> bool) -> bool {
    let end = Instant::now() + Duration::from_secs(secs);
    while Instant::now() < end {
        if f() { return true; }
        std::thread::sleep(Duration::from_millis(50));
    }
    false
}

fn api_server(tag: &str) -> (String, String) {
    let path = std::env::temp_dir().join(format!("nexo-wh-{tag}-{}.db", std::process::id()));
    let _ = std::fs::remove_file(&path);
    let key = Db::open(&path).unwrap().get_settings().api_key;
    let port = spawn_http_server(path, 0, Arc::new(|| {})).unwrap();
    (format!("http://127.0.0.1:{port}"), key)
}

fn call(base: &str, key: &str, method: &str, path: &str, body: Option<Value>) -> (u16, Value) {
    let r = ureq::request(method, &format!("{base}/api/v1{path}")).set("X-API-Key", key);
    let res = match body { Some(b) => r.send_string(&b.to_string()), None => r.call() };
    let res = match res { Ok(r) => r, Err(ureq::Error::Status(_, r)) => r, Err(e) => panic!("{e}") };
    (res.status(), serde_json::from_str(&res.into_string().unwrap()).unwrap_or(Value::Null))
}

#[test]
fn hmac_known_vectors() {
    // RFC 4231 caso 1, chave maior que o bloco (caso 6), chave e dados vazios, bloco exato de 64 bytes
    assert_eq!(hmac_sha256_hex(&[0x0b; 20], b"Hi There"), "b0344c61d8db38535ca8afceaf0bf12b881dc200c9833da726e9376c2e32cff7");
    assert_eq!(
        hmac_sha256_hex(&[0xaa; 131], b"Test Using Larger Than Block-Size Key - Hash Key First"),
        "60e431591ee0b67f0d8a26aacbf5b77f8e0bc6213728c5140546040f0ee37f54"
    );
    assert_eq!(hmac_sha256_hex(b"", b""), "b613679a0814d9ec772f95d778c35fc5ff1697c493715653c6c712144292c5ad");
    assert_eq!(hmac_sha256_hex(&[b'k'; 64], &[b'x'; 200]), "3c469482eb841790ea999241b8c6238f7a2df12b5bf79eb6d7ab592729ed9954");
}

#[test]
fn events_are_signed_and_listed_in_logs() {
    let (base, key) = api_server("events");
    let (url, rx) = receiver(vec![200]);
    let (st, hook) = call(&base, &key, "POST", "/webhooks/", Some(json!({"url": format!("{url}/in"), "secret": "segredo"})));
    assert_eq!(st, 201);
    assert_eq!(hook["secret"], "segredo");

    let (_, p) = call(&base, &key, "POST", "/workspaces/local/projects/", Some(json!({"name": "W", "identifier": "WH"})));
    let pid = p["id"].as_str().unwrap();
    call(&base, &key, "POST", &format!("/workspaces/local/projects/{pid}/work-items/"), Some(json!({"name": "Item"})));
    call(&base, &key, "POST", &format!("/workspaces/local/projects/{pid}/cycles/"), Some(json!({"name": "C"})));
    call(&base, &key, "POST", &format!("/workspaces/local/projects/{pid}/modules/"), Some(json!({"name": "M"})));

    let mut seen: Vec<(String, String)> = Vec::new();
    while seen.len() < 3 {
        let g = rx.recv_timeout(Duration::from_secs(20)).expect("entrega não chegou");
        assert_eq!(g.path, "/in");
        // a assinatura bate com o corpo recebido e o segredo cadastrado
        assert_eq!(g.signature, hmac_sha256_hex(b"segredo", &g.body));
        let b: Value = serde_json::from_slice(&g.body).unwrap();
        assert_eq!(b["event"], g.event.as_str());
        assert!(b["data"].is_object());
        seen.push((b["event"].as_str().unwrap().into(), b["action"].as_str().unwrap().into()));
    }
    for want in [("issue", "created"), ("cycle", "created"), ("module", "created")] {
        assert!(seen.iter().any(|(e, a)| (e.as_str(), a.as_str()) == want), "faltou {want:?} em {seen:?}");
    }

    // o log da API reflete as entregas bem-sucedidas, mais recente primeiro
    let mine = |v: &Value| v["url"] == format!("{url}/in").as_str();
    assert!(wait_until(10, || recent_deliveries().iter().filter(|d| mine(d)).count() >= 3));
    let (st, logs) = call(&base, &key, "GET", "/webhooks/logs/", None);
    assert_eq!(st, 200);
    let logs: Vec<&Value> = logs.as_array().unwrap().iter().filter(|l| mine(l)).collect();
    assert_eq!(logs.len(), 3);
    assert!(logs.iter().all(|l| l["ok"] == true && l["attempts"] == 1 && l["result"] == "HTTP 200"), "{logs:?}");
    assert!(logs[0]["at"].as_str().unwrap() >= logs[2]["at"].as_str().unwrap(), "mais recente primeiro");
}

#[test]
fn inactive_hook_is_skipped_and_active_one_receives() {
    let db = Db::open_in_memory().unwrap();
    let (on_url, on_rx) = receiver(vec![200]);
    let (off_url, off_rx) = receiver(vec![200]);
    db.set_kv(
        "webhooks",
        &json!([{"url": off_url, "secret": "a", "active": false}, {"url": on_url, "secret": "b", "active": true}]).to_string(),
    )
    .unwrap();
    let pid = db.list_projects(false).unwrap()[0].id.clone();
    db.create_issue(CreateIssueInput { project_id: pid, name: "X".into(), ..Default::default() }).unwrap();
    let g = on_rx.recv_timeout(Duration::from_secs(20)).expect("hook ativo não recebeu");
    assert_eq!(g.signature, hmac_sha256_hex(b"b", &g.body));
    assert!(off_rx.recv_timeout(Duration::from_millis(800)).is_err(), "hook inativo recebeu");
}

#[test]
fn retries_until_success() {
    let db = Db::open_in_memory().unwrap();
    let (url, rx) = receiver(vec![500, 503, 200]);
    let url = format!("{url}/retry-ok");
    db.set_kv("webhooks", &json!([{"url": url, "secret": "s"}]).to_string()).unwrap();
    let pid = db.list_projects(false).unwrap()[0].id.clone();
    db.create_issue(CreateIssueInput { project_id: pid, name: "R".into(), ..Default::default() }).unwrap();
    for _ in 0..3 {
        rx.recv_timeout(Duration::from_secs(30)).expect("tentativa não chegou");
    }
    assert!(wait_until(10, || recent_deliveries().iter().any(|d| d["url"] == url.as_str())));
    let d = recent_deliveries().into_iter().find(|d| d["url"] == url.as_str()).unwrap();
    assert_eq!((d["ok"].clone(), d["attempts"].clone(), d["result"].clone()), (json!(true), json!(3), json!("HTTP 200")));
}

#[test]
fn gives_up_after_three_attempts_and_logs_failure() {
    let db = Db::open_in_memory().unwrap();
    let (url, rx) = receiver(vec![500]);
    let url = format!("{url}/retry-fail");
    db.set_kv("webhooks", &json!([{"url": url, "secret": "s"}]).to_string()).unwrap();
    let pid = db.list_projects(false).unwrap()[0].id.clone();
    db.create_issue(CreateIssueInput { project_id: pid, name: "F".into(), ..Default::default() }).unwrap();
    assert!(wait_until(40, || recent_deliveries().iter().any(|d| d["url"] == url.as_str())));
    let d = recent_deliveries().into_iter().find(|d| d["url"] == url.as_str()).unwrap();
    assert_eq!((d["ok"].clone(), d["attempts"].clone(), d["result"].clone()), (json!(false), json!(3), json!("HTTP 500")));
    assert_eq!(rx.try_iter().count(), 3, "exatamente 3 tentativas");
}

#[test]
fn unreachable_url_is_logged_as_failure() {
    let db = Db::open_in_memory().unwrap();
    let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port(); // porta liberada em seguida
    let url = format!("http://127.0.0.1:{port}/fora");
    db.set_kv("webhooks", &json!([{"url": url, "secret": "s"}]).to_string()).unwrap();
    let pid = db.list_projects(false).unwrap()[0].id.clone();
    db.create_issue(CreateIssueInput { project_id: pid, name: "U".into(), ..Default::default() }).unwrap();
    assert!(wait_until(60, || recent_deliveries().iter().any(|d| d["url"] == url.as_str())));
    let d = recent_deliveries().into_iter().find(|d| d["url"] == url.as_str()).unwrap();
    assert_eq!((d["ok"].clone(), d["attempts"].clone()), (json!(false), json!(3)));
    assert!(!d["result"].as_str().unwrap().starts_with("HTTP"), "{d}");
}
