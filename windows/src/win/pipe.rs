//! Канал между окном и службой. Доступен только пользователям этого компьютера.

use std::io::{BufRead, BufReader, Write};
use std::sync::Arc;
use std::time::Duration;

use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader as AsyncBufReader};
use tokio::net::windows::named_pipe::{NamedPipeServer, ServerOptions};
use tokio_util::sync::CancellationToken;
use windows::Win32::Security::SECURITY_ATTRIBUTES;

use super::controller::Controller;
use super::setup::Descriptor;
use crate::ipc::{MAX_LINE, PIPE, Request, Response};

/// Обычному пользователю: читать и писать, но не создавать свой канал с этим именем.
const RIGHTS: &str = "D:P(A;;GA;;;SY)(A;;GA;;;BA)(A;;0x12019b;;;IU)";

fn listen(first: bool) -> Result<NamedPipeServer, String> {
    let rights = Descriptor::parse(RIGHTS)?;
    let mut attributes = SECURITY_ATTRIBUTES {
        nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: rights.0.0,
        bInheritHandle: false.into(),
    };
    unsafe {
        ServerOptions::new()
            .first_pipe_instance(first)
            .create_with_security_attributes_raw(PIPE, (&raw mut attributes).cast())
    }
    .map_err(|e| format!("канал службы: {e}"))
}

pub async fn serve(controller: Arc<Controller>, stop: CancellationToken) -> Result<(), String> {
    let mut server = listen(true)?;
    loop {
        tokio::select! {
            _ = stop.cancelled() => return Ok(()),
            connected = server.connect() => {
                let client = std::mem::replace(&mut server, listen(false)?);
                if connected.is_ok() {
                    tokio::spawn(talk(client, Arc::clone(&controller)));
                }
            }
        }
    }
}

async fn talk(client: NamedPipeServer, controller: Arc<Controller>) {
    let (read, mut write) = tokio::io::split(client);
    let mut read = AsyncBufReader::new(read);
    loop {
        let mut line = Vec::new();
        match (&mut read).take(MAX_LINE as u64).read_until(b'\n', &mut line).await {
            Ok(n) if n > 0 && line.ends_with(b"\n") => {}
            _ => return,
        }
        let response = match serde_json::from_slice::<Request>(&line) {
            Ok(request) => controller.handle(request),
            Err(e) => Response::Error { message: e.to_string() },
        };
        let mut reply = serde_json::to_vec(&response).unwrap_or_default();
        reply.push(b'\n');
        if write.write_all(&reply).await.is_err() {
            return;
        }
    }
}

/// Один вопрос службе из окна программы.
pub fn ask(request: &Request) -> Result<Response, String> {
    let mut attempt = 0;
    let mut pipe = loop {
        match std::fs::OpenOptions::new().read(true).write(true).open(PIPE) {
            Ok(pipe) => break pipe,
            // 231: все экземпляры канала заняты, служба сейчас откроет новый.
            Err(e) if e.raw_os_error() == Some(231) && attempt < 20 => {
                attempt += 1;
                std::thread::sleep(Duration::from_millis(50));
            }
            Err(e) => return Err(e.to_string()),
        }
    };
    let mut line = serde_json::to_string(request).map_err(|e| e.to_string())?;
    line.push('\n');
    pipe.write_all(line.as_bytes()).map_err(|e| e.to_string())?;
    let mut reply = String::new();
    BufReader::new(pipe).read_line(&mut reply).map_err(|e| e.to_string())?;
    serde_json::from_str(&reply).map_err(|e| e.to_string())
}
