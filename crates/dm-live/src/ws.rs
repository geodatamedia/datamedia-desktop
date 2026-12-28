//! 轻量级 RFC 6455 TLS WebSocket 客户端，支持读写分离以保证 tokio::select! 下的取消安全性。

use std::sync::Arc;

use base64::Engine;
use rustls::pki_types::ServerName;
use tokio::io::{
    AsyncBufReadExt, AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, BufReader, ReadHalf,
    WriteHalf,
};
use tokio::net::TcpStream;
use tokio_rustls::TlsConnector;
use url::Url;

#[derive(Debug, thiserror::Error)]
pub enum WsError {
    #[error("无效的 WebSocket URL: {0}")]
    InvalidUrl(String),
    #[error("连接失败: {0}")]
    Io(#[from] std::io::Error),
    #[error("TLS 配置失败: {0}")]
    Tls(String),
    #[error("握手失败: {0}")]
    Handshake(String),
    #[error("连接已关闭")]
    Closed,
}

#[derive(Debug, Clone)]
pub enum WsFrame {
    Binary(Vec<u8>),
    Text(String),
    Ping(Vec<u8>),
    Pong(Vec<u8>),
    Close,
}

trait AsyncReadWrite: AsyncRead + AsyncWrite + Unpin + Send {}
impl<T: AsyncRead + AsyncWrite + Unpin + Send> AsyncReadWrite for T {}

pub struct WsReader {
    reader: BufReader<ReadHalf<Box<dyn AsyncReadWrite>>>,
}

pub struct WsWriter {
    writer: WriteHalf<Box<dyn AsyncReadWrite>>,
}

pub struct WsClient {
    reader: WsReader,
    writer: WsWriter,
}

fn tls_connector() -> Result<TlsConnector, WsError> {
    let mut root_store = rustls::RootCertStore::empty();
    root_store.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    let config = rustls::ClientConfig::builder_with_provider(Arc::new(
        rustls::crypto::ring::default_provider(),
    ))
    .with_safe_default_protocol_versions()
    .map_err(|e| WsError::Tls(e.to_string()))?
    .with_root_certificates(root_store)
    .with_no_client_auth();
    Ok(TlsConnector::from(Arc::new(config)))
}

async fn connect_tcp(host: &str, port: u16, http_proxy: Option<&str>) -> Result<TcpStream, WsError> {
    if let Some(proxy_raw) = http_proxy.filter(|s| !s.trim().is_empty()) {
        if let Ok(proxy_url) = Url::parse(proxy_raw) {
            if matches!(proxy_url.scheme(), "http" | "https") {
                if let (Some(ph), Some(pp)) =
                    (proxy_url.host_str(), proxy_url.port_or_known_default())
                {
                    let mut tcp = TcpStream::connect((ph, pp)).await?;
                    let mut req =
                        format!("CONNECT {host}:{port} HTTP/1.1\r\nHost: {host}:{port}\r\n");
                    if !proxy_url.username().is_empty() {
                        let creds = format!(
                            "{}:{}",
                            proxy_url.username(),
                            proxy_url.password().unwrap_or("")
                        );
                        let encoded = base64::engine::general_purpose::STANDARD.encode(creds);
                        req.push_str(&format!("Proxy-Authorization: Basic {encoded}\r\n"));
                    }
                    req.push_str("\r\n");
                    tcp.write_all(req.as_bytes()).await?;
                    tcp.flush().await?;
                    let mut reader = BufReader::new(tcp);
                    let mut status_line = String::new();
                    reader.read_line(&mut status_line).await?;
                    if !status_line.contains(" 200") {
                        return Err(WsError::Handshake(format!(
                            "代理 CONNECT 失败: {}",
                            status_line.trim()
                        )));
                    }
                    loop {
                        let mut line = String::new();
                        let n = reader.read_line(&mut line).await?;
                        if n == 0 || line == "\r\n" || line == "\n" {
                            break;
                        }
                    }
                    return Ok(reader.into_inner());
                }
            }
        }
    }
    Ok(TcpStream::connect((host, port)).await?)
}

impl WsClient {
    pub async fn connect(
        raw_url: &str,
        extra_headers: &[(&str, &str)],
        http_proxy: Option<&str>,
    ) -> Result<Self, WsError> {
        let parsed = Url::parse(raw_url).map_err(|e| WsError::InvalidUrl(e.to_string()))?;
        let is_tls = match parsed.scheme() {
            "wss" => true,
            "ws" => false,
            other => return Err(WsError::InvalidUrl(format!("不支持的协议: {other}"))),
        };
        let host = parsed
            .host_str()
            .ok_or_else(|| WsError::InvalidUrl("缺少 host".into()))?
            .to_string();
        let port = parsed.port().unwrap_or(if is_tls { 443 } else { 80 });
        let path_and_query = match parsed.query() {
            Some(q) => format!("{}?{q}", parsed.path()),
            None => parsed.path().to_string(),
        };

        let tcp = connect_tcp(&host, port, http_proxy).await?;
        let boxed: Box<dyn AsyncReadWrite> = if is_tls {
            let connector = tls_connector()?;
            let server_name =
                ServerName::try_from(host.clone()).map_err(|e| WsError::Tls(e.to_string()))?;
            let tls = connector
                .connect(server_name, tcp)
                .await
                .map_err(|e| WsError::Tls(e.to_string()))?;
            Box::new(tls)
        } else {
            Box::new(tcp)
        };

        let (read_half, mut write_half) = tokio::io::split(boxed);
        let mut reader = BufReader::new(read_half);

        let mut key_bytes = [0u8; 16];
        crate::fill_random_bytes(&mut key_bytes);
        let ws_key = base64::engine::general_purpose::STANDARD.encode(key_bytes);

        let mut req = format!(
            "GET {path_and_query} HTTP/1.1\r\n\
             Host: {host}\r\n\
             Upgrade: websocket\r\n\
             Connection: Upgrade\r\n\
             Sec-WebSocket-Key: {ws_key}\r\n\
             Sec-WebSocket-Version: 13\r\n"
        );
        for (k, v) in extra_headers {
            req.push_str(&format!("{k}: {v}\r\n"));
        }
        req.push_str("\r\n");

        write_half.write_all(req.as_bytes()).await?;
        write_half.flush().await?;

        let mut status = String::new();
        reader.read_line(&mut status).await?;
        if !status.contains(" 101 ") {
            return Err(WsError::Handshake(format!(
                "服务端拒绝升级 WebSocket: {}",
                status.trim()
            )));
        }
        loop {
            let mut line = String::new();
            let n = reader.read_line(&mut line).await?;
            if n == 0 || line == "\r\n" || line == "\n" {
                break;
            }
        }

        Ok(Self {
            reader: WsReader { reader },
            writer: WsWriter { writer: write_half },
        })
    }

    pub fn split(self) -> (WsReader, WsWriter) {
        (self.reader, self.writer)
    }
}

impl WsWriter {
    pub async fn send_binary(&mut self, payload: &[u8]) -> Result<(), WsError> {
        self.write_frame(0x02, payload).await
    }

    pub async fn send_pong(&mut self, payload: &[u8]) -> Result<(), WsError> {
        self.write_frame(0x0A, payload).await
    }

    pub async fn send_close(&mut self) -> Result<(), WsError> {
        let _ = self.write_frame(0x08, &[]).await;
        Ok(())
    }

    async fn write_frame(&mut self, opcode: u8, payload: &[u8]) -> Result<(), WsError> {
        let mut header = Vec::with_capacity(14);
        header.push(0x80 | (opcode & 0x0f));
        let len = payload.len();
        if len < 126 {
            header.push(0x80 | (len as u8));
        } else if len <= 65535 {
            header.push(0x80 | 126);
            header.extend_from_slice(&(len as u16).to_be_bytes());
        } else {
            header.push(0x80 | 127);
            header.extend_from_slice(&(len as u64).to_be_bytes());
        }

        let mut mask = [0u8; 4];
        crate::fill_random_bytes(&mut mask);
        header.extend_from_slice(&mask);

        let mut masked = Vec::with_capacity(len);
        for (i, &b) in payload.iter().enumerate() {
            masked.push(b ^ mask[i & 3]);
        }

        self.writer.write_all(&header).await?;
        if !masked.is_empty() {
            self.writer.write_all(&masked).await?;
        }
        self.writer.flush().await?;
        Ok(())
    }
}

impl WsReader {
    pub async fn next_frame(&mut self) -> Result<WsFrame, WsError> {
        let mut acc = Vec::new();
        let mut acc_opcode = 0u8;

        loop {
            let mut head = [0u8; 2];
            if let Err(e) = self.reader.read_exact(&mut head).await {
                if e.kind() == std::io::ErrorKind::UnexpectedEof {
                    return Err(WsError::Closed);
                }
                return Err(WsError::Io(e));
            }
            let fin = (head[0] & 0x80) != 0;
            let opcode = head[0] & 0x0f;
            let masked = (head[1] & 0x80) != 0;
            let mut payload_len = (head[1] & 0x7f) as u64;

            if payload_len == 126 {
                let mut ext = [0u8; 2];
                self.reader.read_exact(&mut ext).await?;
                payload_len = u16::from_be_bytes(ext) as u64;
            } else if payload_len == 127 {
                let mut ext = [0u8; 8];
                self.reader.read_exact(&mut ext).await?;
                payload_len = u64::from_be_bytes(ext);
            }

            if payload_len > 16 * 1024 * 1024 {
                return Err(WsError::Handshake("帧体积过大".into()));
            }

            let mask = if masked {
                let mut m = [0u8; 4];
                self.reader.read_exact(&mut m).await?;
                Some(m)
            } else {
                None
            };

            let mut data = vec![0u8; payload_len as usize];
            if payload_len > 0 {
                self.reader.read_exact(&mut data).await?;
            }
            if let Some(m) = mask {
                for (i, b) in data.iter_mut().enumerate() {
                    *b ^= m[i & 3];
                }
            }

            match opcode {
                0x08 => return Ok(WsFrame::Close),
                0x09 => return Ok(WsFrame::Ping(data)),
                0x0A => return Ok(WsFrame::Pong(data)),
                0x01 | 0x02 => {
                    if fin && acc.is_empty() {
                        return Ok(if opcode == 0x01 {
                            WsFrame::Text(String::from_utf8_lossy(&data).into_owned())
                        } else {
                            WsFrame::Binary(data)
                        });
                    }
                    acc_opcode = opcode;
                    acc.extend_from_slice(&data);
                    if fin {
                        let out = std::mem::take(&mut acc);
                        return Ok(if acc_opcode == 0x01 {
                            WsFrame::Text(String::from_utf8_lossy(&out).into_owned())
                        } else {
                            WsFrame::Binary(out)
                        });
                    }
                }
                0x00 => {
                    acc.extend_from_slice(&data);
                    if fin {
                        let out = std::mem::take(&mut acc);
                        return Ok(if acc_opcode == 0x01 {
                            WsFrame::Text(String::from_utf8_lossy(&out).into_owned())
                        } else {
                            WsFrame::Binary(out)
                        });
                    }
                }
                _ => {}
            }
        }
    }
}
