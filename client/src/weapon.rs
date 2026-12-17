//! 練習モードと対戦で使う共通の状態をクライアントに接続する。
mod handling;
mod simulation;
mod view;

pub(crate) use handling::{Sights, aim};
pub(crate) use view::{SupportHand, WeaponViewPlugin};

pub use edge_shared::weapon::{WeaponEvent, WeaponInput, WeaponSpec, WeaponState};
pub use simulation::{ShotFired, Weapon, WeaponPlugin};
