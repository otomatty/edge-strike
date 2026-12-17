//! 1人目と2人目の武器を試合開始前に選ぶ。通信対戦では自分の選択だけを送る。
use super::WeaponKind;
use bevy::prelude::*;

#[derive(Resource, Debug, Clone, Copy, Default, PartialEq)]
pub struct Loadout(pub [WeaponKind; 2]);

pub(crate) fn parse(name: &str) -> Result<WeaponKind, &'static str> {
    match name {
        "kite" => Ok(WeaponKind::Kite),
        "moth" => Ok(WeaponKind::Moth),
        "wren" => Ok(WeaponKind::Wren),
        _ => Err("kite / moth / wren のいずれかを指定してください"),
    }
}

impl Loadout {
    pub(crate) fn next(&mut self, seat: usize) {
        self.0[seat] = match self.0[seat] {
            WeaponKind::Kite => WeaponKind::Moth,
            WeaponKind::Moth => WeaponKind::Wren,
            WeaponKind::Wren => WeaponKind::Kite,
        }
    }
}

pub(crate) fn name(kind: WeaponKind) -> &'static str {
    match kind {
        WeaponKind::Kite => "KITE",
        WeaponKind::Moth => "MOTH",
        WeaponKind::Wren => "WREN",
    }
}

#[derive(Component)]
pub(crate) struct KiteBadge;

#[derive(Component)]
pub(crate) struct Equipped {
    seat: Option<usize>,
    kind: WeaponKind,
}

impl Equipped {
    pub(crate) fn local() -> Self {
        Self {
            seat: None,
            kind: WeaponKind::Kite,
        }
    }
    pub(crate) fn remote(seat: usize) -> Self {
        Self {
            seat: Some(seat),
            kind: WeaponKind::Kite,
        }
    }
}

pub(crate) fn asset(kind: WeaponKind, detail: bool) -> &'static str {
    match (kind, detail) {
        (WeaponKind::Kite, true) => "weapons/ar_kite_lod0.glb",
        (WeaponKind::Kite, false) => "weapons/ar_kite_lod1.glb",
        (WeaponKind::Moth, true) => "weapons/smg_moth_lod0.glb",
        (WeaponKind::Moth, false) => "weapons/smg_moth_lod1.glb",
        (WeaponKind::Wren, true) => "weapons/pistol_wren_lod0.glb",
        (WeaponKind::Wren, false) => "weapons/pistol_wren_lod1.glb",
    }
}

pub(crate) fn equip(
    round: Res<crate::round::Round>,
    weapon: Res<super::Weapon>,
    choices: Res<Loadout>,
    server: Res<AssetServer>,
    mut models: Query<(&mut Equipped, &mut WorldAssetRoot)>,
    mut badges: Query<&mut Visibility, With<KiteBadge>>,
) {
    use crate::round::Screen;
    let local = if round.screen == Screen::Home {
        choices.0[0]
    } else {
        weapon.spec.kind
    };
    for (mut model, mut root) in &mut models {
        let kind = if let Some(i) = model.seat {
            let Some(duel) = round.duel() else {
                continue;
            };
            let Some(fighter) = duel.game.fighters().get(i) else {
                continue;
            };
            fighter.loadout
        } else {
            local
        };
        if model.kind != kind {
            root.0 =
                server.load(GltfAssetLabel::Scene(0).from_asset(asset(kind, model.seat.is_none())));
            model.kind = kind;
        }
    }
    for mut badge in &mut badges {
        badge.set_if_neq(if local == WeaponKind::Kite {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
    }
}
