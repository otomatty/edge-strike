//! 練習モードと対戦で使う共通の状態をクライアントに接続する。
pub(crate) mod armory;
mod handling;
mod simulation;
mod view;

pub(crate) use handling::{Sights, aim};
pub(crate) use view::{SupportHand, TriggerHand, WeaponViewPlugin};

pub use armory::Loadout;
pub use edge_shared::weapon::{WeaponEvent, WeaponInput, WeaponKind, WeaponSpec, WeaponState};
pub use simulation::{ShotFired, Weapon, WeaponPlugin};
