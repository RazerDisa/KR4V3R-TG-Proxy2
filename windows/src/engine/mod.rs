pub mod bypass;
pub mod packet;
pub mod session;
mod tcp_relay;

/// Куда движок отдаёт пакеты для программ этого компьютера.
pub trait TunWriter: Send + Sync + 'static {
    fn write(&self, packet: &[u8]);
}
