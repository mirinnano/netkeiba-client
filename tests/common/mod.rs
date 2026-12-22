//! テスト用の手元の HTTP サーバー。標準ライブラリの TcpListener だけで作る。
//! 受け取った要求（パス・時刻・ヘッダー）を記録する。

#![allow(dead_code)]

use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener};
use std::sync::{Arc, Mutex};
use std::time::Instant;

/// パスの前方一致で返す応答。
pub struct Route {
    pub prefix: &'static str,
    pub status: u16,
    pub content_type: &'static str,
    pub body: Vec<u8>,
}

impl Route {
    /// 200 の HTML（UTF-8）。
    pub fn html(prefix: &'static str, body: &str) -> Self {
        Self {
            prefix,
            status: 200,
            content_type: "text/html; charset=UTF-8",
            body: body.as_bytes().to_vec(),
        }
    }

    /// 任意のステータスと本文のバイト列。
    pub fn raw(
        prefix: &'static str,
        status: u16,
        content_type: &'static str,
        body: Vec<u8>,
    ) -> Self {
        Self {
            prefix,
            status,
            content_type,
            body,
        }
    }
}

/// 受け取った 1 件の要求。
#[derive(Debug, Clone)]
pub struct Hit {
    pub path: String,
    /// 接続を受け付けた時刻
    pub at: Instant,
    /// 要求のヘッダー全体
    pub head: String,
}

pub struct TestServer {
    /// "http://" と、ループバックの待ち受けアドレス
    pub base: String,
    pub log: Arc<Mutex<Vec<Hit>>>,
}

/// サーバーを起動する。応答に無い要求は 404 を返す。スレッドはテストの終わりまで動く。
pub fn serve(routes: Vec<Route>) -> TestServer {
    let listener = TcpListener::bind(SocketAddr::from((Ipv4Addr::LOCALHOST, 0))).expect("待ち受け");
    let addr = listener.local_addr().expect("アドレス");
    let log = Arc::new(Mutex::new(Vec::new()));
    let log_for_thread = Arc::clone(&log);

    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            let mut buf = Vec::new();
            let mut chunk = [0u8; 1024];
            while !buf.windows(4).any(|w| w == b"\r\n\r\n") {
                match stream.read(&mut chunk) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => buf.extend_from_slice(&chunk[..n]),
                }
            }
            let at = Instant::now();
            let head = String::from_utf8_lossy(&buf).to_string();
            let path = head
                .lines()
                .next()
                .and_then(|line| line.split_whitespace().nth(1))
                .unwrap_or("/")
                .to_string();
            log_for_thread.lock().expect("ログ").push(Hit {
                path: path.clone(),
                at,
                head,
            });

            let (status, content_type, body) =
                match routes.iter().find(|r| path.starts_with(r.prefix)) {
                    Some(r) => (r.status, r.content_type, r.body.clone()),
                    None => (404, "text/plain; charset=UTF-8", b"not found".to_vec()),
                };
            let reason = match status {
                200 => "OK",
                404 => "Not Found",
                500 => "Internal Server Error",
                _ => "Status",
            };
            let header = format!(
                "HTTP/1.1 {status} {reason}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let _ = stream.write_all(header.as_bytes());
            let _ = stream.write_all(&body);
            let _ = stream.flush();
        }
    });

    TestServer {
        base: format!("http://{addr}"),
        log,
    }
}
