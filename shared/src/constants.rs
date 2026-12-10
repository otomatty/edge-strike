//! クライアントと試合サーバーが共有する定数。

pub const TICK_RATES_HZ: [u32; 2] = [30, 60];
pub const DEFAULT_TICK_HZ: u32 = 30;
pub const MAX_PLAYERS: usize = 16;
pub const PROTOCOL_VERSION: u16 = 0;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_tick_rate_is_supported() {
        assert!(TICK_RATES_HZ.contains(&DEFAULT_TICK_HZ));
    }
}
