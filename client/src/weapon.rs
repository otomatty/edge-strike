//! 練習モードと対戦で使う共通の状態をクライアントに接続する。
mod simulation;

pub use edge_shared::weapon::{WeaponEvent, WeaponInput, WeaponSpec, WeaponState};
pub use simulation::{ShotFired, Weapon, WeaponPlugin};
