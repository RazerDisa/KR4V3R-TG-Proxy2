//! Сетевой адаптер KR4V3R на драйвере Wintun. Живёт, пока жива служба.

use std::sync::Arc;

use bytes::BytesMut;
use tokio::sync::mpsc;

use crate::engine::TunWriter;

const GUID: u128 = 0x4b523456_3352_4d5e_9a11_5d0c7e1f2a00;
const RING: u32 = 8 * 1024 * 1024;

pub struct Tun {
    session: Arc<wintun::Session>,
    adapter: Arc<wintun::Adapter>,
    reader: Option<std::thread::JoinHandle<()>>,
}

pub struct Writer(Arc<wintun::Session>);

impl TunWriter for Writer {
    fn write(&self, packet: &[u8]) {
        let Ok(len) = u16::try_from(packet.len()) else { return };
        // Кольцо заполнено — пакет теряется, как в любой перегруженной сети.
        if let Ok(mut slot) = self.0.allocate_send_packet(len) {
            slot.bytes_mut().copy_from_slice(packet);
            self.0.send_packet(slot);
        }
    }
}

impl Tun {
    pub fn open() -> Result<(Self, mpsc::Receiver<BytesMut>), String> {
        let dll = super::install_dir().join("wintun.dll");
        let library = unsafe { wintun::load_from_path(&dll) }.map_err(|e| format!("wintun.dll: {e}"))?;
        let adapter = wintun::Adapter::create(&library, "KR4V3R", "KR4V3R", Some(GUID))
            .map_err(|e| format!("не удалось создать адаптер: {e}"))?;
        let session = Arc::new(adapter.start_session(RING).map_err(|e| format!("адаптер: {e}"))?);
        let (tx, rx) = mpsc::channel(1024);
        let source = Arc::clone(&session);
        let reader = std::thread::Builder::new()
            .name("tun-reader".into())
            .spawn(move || {
                while let Ok(packet) = source.receive_blocking() {
                    if tx.blocking_send(BytesMut::from(packet.bytes())).is_err() {
                        break;
                    }
                }
            })
            .map_err(|e| e.to_string())?;
        Ok((Self { session, adapter, reader: Some(reader) }, rx))
    }

    pub fn writer(&self) -> Arc<Writer> {
        Arc::new(Writer(Arc::clone(&self.session)))
    }

    pub fn luid(&self) -> u64 {
        unsafe { self.adapter.get_luid().Value }
    }

    pub fn index(&self) -> Result<u32, String> {
        self.adapter.get_adapter_index().map_err(|e| e.to_string())
    }
}

impl Drop for Tun {
    fn drop(&mut self) {
        let _ = self.session.shutdown();
        if let Some(reader) = self.reader.take() {
            let _ = reader.join();
        }
    }
}
