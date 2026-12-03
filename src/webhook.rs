//! Webhooks de saída: POST assinado (HMAC-SHA256) para URLs `http://` configuradas em `app_kv["webhooks"]`.
//! shortcut: só http (sem TLS), 1 tentativa, sem log de entregas; use um proxy local ou suba para ureq+rustls quando precisar de https/retry.
use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::{mpsc, OnceLock};
use std::time::Duration;

const K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5, 0xd807aa98, 0x12835b01,
    0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc,
    0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147,
    0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116, 0x1e376c08,
    0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3, 0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208,
    0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

fn sha256(data: &[u8]) -> [u8; 32] {
    let mut h: [u32; 8] = [0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19];
    let mut msg = data.to_vec();
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&((data.len() as u64) * 8).to_be_bytes());
    for chunk in msg.chunks(64) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes(chunk[i * 4..i * 4 + 4].try_into().unwrap());
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let mut v = h;
        for i in 0..64 {
            let s1 = v[4].rotate_right(6) ^ v[4].rotate_right(11) ^ v[4].rotate_right(25);
            let ch = (v[4] & v[5]) ^ (!v[4] & v[6]);
            let t1 = v[7].wrapping_add(s1).wrapping_add(ch).wrapping_add(K[i]).wrapping_add(w[i]);
            let s0 = v[0].rotate_right(2) ^ v[0].rotate_right(13) ^ v[0].rotate_right(22);
            let maj = (v[0] & v[1]) ^ (v[0] & v[2]) ^ (v[1] & v[2]);
            let t2 = s0.wrapping_add(maj);
            v = [t1.wrapping_add(t2), v[0], v[1], v[2], v[3].wrapping_add(t1), v[4], v[5], v[6]];
        }
        for i in 0..8 {
            h[i] = h[i].wrapping_add(v[i]);
        }
    }
    let mut out = [0u8; 32];
    for (i, x) in h.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&x.to_be_bytes());
    }
    out
}

pub fn hmac_sha256_hex(key: &[u8], data: &[u8]) -> String {
    let mut k = if key.len() > 64 { sha256(key).to_vec() } else { key.to_vec() };
    k.resize(64, 0);
    let mut inner: Vec<u8> = k.iter().map(|b| b ^ 0x36).collect();
    inner.extend_from_slice(data);
    let mut outer: Vec<u8> = k.iter().map(|b| b ^ 0x5c).collect();
    outer.extend_from_slice(&sha256(&inner));
    sha256(&outer).iter().map(|b| format!("{b:02x}")).collect()
}

struct Job {
    url: String,
    secret: String,
    event: String,
    body: Vec<u8>,
}

fn deliver(j: &Job) -> Result<u16, String> {
    let rest = j.url.strip_prefix("http://").ok_or("apenas URLs http:// são suportadas")?;
    let (host, path) = rest.split_once('/').map(|(h, p)| (h, format!("/{p}"))).unwrap_or((rest, "/".into()));
    let addr = if host.contains(':') { host.to_string() } else { format!("{host}:80") };
    let sock = addr.to_socket_addrs().map_err(|e| e.to_string())?.next().ok_or("host inválido")?;
    let mut s = TcpStream::connect_timeout(&sock, Duration::from_secs(10)).map_err(|e| e.to_string())?;
    let _ = s.set_read_timeout(Some(Duration::from_secs(10)));
    let _ = s.set_write_timeout(Some(Duration::from_secs(10)));
    let head = format!(
        "POST {path} HTTP/1.1\r\nHost: {host}\r\nContent-Type: application/json\r\nUser-Agent: Nexo\r\nX-Nexo-Event: {}\r\nX-Nexo-Delivery: {}\r\nX-Nexo-Signature: {}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        j.event,
        uuid::Uuid::new_v4(),
        hmac_sha256_hex(j.secret.as_bytes(), &j.body),
        j.body.len()
    );
    s.write_all(head.as_bytes()).and_then(|_| s.write_all(&j.body)).map_err(|e| e.to_string())?;
    let mut buf = [0u8; 64];
    let n = s.read(&mut buf).map_err(|e| e.to_string())?;
    String::from_utf8_lossy(&buf[..n]).split(' ').nth(1).and_then(|c| c.parse().ok()).ok_or_else(|| "resposta inválida".into())
}

static TX: OnceLock<mpsc::Sender<Job>> = OnceLock::new();

/// Enfileira o envio para todos os webhooks ativos em `hooks` (array JSON de `{url, secret, active}`).
pub fn dispatch(hooks: &serde_json::Value, event: &str, action: &str, data: serde_json::Value) {
    let Some(list) = hooks.as_array().filter(|l| !l.is_empty()) else { return };
    let tx = TX.get_or_init(|| {
        let (tx, rx) = mpsc::channel::<Job>();
        std::thread::spawn(move || {
            for j in rx {
                if let Err(e) = deliver(&j) {
                    eprintln!("Webhook {} falhou: {e}", j.url);
                }
            }
        });
        tx
    });
    let body = serde_json::to_vec(&serde_json::json!({ "event": event, "action": action, "data": data })).unwrap_or_default();
    for h in list.iter().filter(|h| h["active"].as_bool().unwrap_or(true)) {
        let _ = tx.send(Job {
            url: h["url"].as_str().unwrap_or_default().into(),
            secret: h["secret"].as_str().unwrap_or_default().into(),
            event: event.into(),
            body: body.clone(),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hmac_rfc4231_case2() {
        assert_eq!(
            hmac_sha256_hex(b"Jefe", b"what do ya want for nothing?"),
            "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"
        );
    }

    #[test]
    fn delivers_signed_post() {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        let t = std::thread::spawn(move || {
            let (mut c, _) = l.accept().unwrap();
            let mut b = [0u8; 2048];
            let n = c.read(&mut b).unwrap();
            c.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\n\r\n").unwrap();
            String::from_utf8_lossy(&b[..n]).into_owned()
        });
        let body = br#"{"a":1}"#.to_vec();
        let j = Job { url: format!("http://127.0.0.1:{port}/hook"), secret: "s".into(), event: "issue".into(), body: body.clone() };
        assert_eq!(deliver(&j).unwrap(), 200);
        let req = t.join().unwrap();
        assert!(req.starts_with("POST /hook HTTP/1.1"));
        assert!(req.contains(&format!("X-Nexo-Signature: {}", hmac_sha256_hex(b"s", &body))));
    }
}
