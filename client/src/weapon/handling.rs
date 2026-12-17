//! 照準の上げ下げ。視野と入力倍率だけを変え、判定に渡す射線は変えない。
use crate::{
    duel::{Opponent, SecondInput, Status},
    input::{CursorGrab, PlayerIntent},
    round::{Round, Screen},
};
use bevy::prelude::*;

use super::Weapon;

#[derive(Resource, Default)]
pub(crate) struct Sights([f32; 2]);

impl Sights {
    fn advance(&mut self, side: usize, held: bool, dt: f32) {
        let rate = if held { 1. / 0.18 } else { -1. / 0.14 };
        self.0[side] = (self.0[side] + rate * dt).clamp(0., 1.);
    }

    pub(super) fn lift(&self, side: usize) -> f32 {
        let t = self.0[side];
        t * t * (3. - 2. * t)
    }

    pub(crate) fn raised(&self, side: usize) -> bool {
        self.lift(side) >= 0.8
    }

    // 画面中心での見かけの移動速度を揃える。縦 FOV の大小にかかわらず 1.45 倍。
    pub(crate) fn scale(&self, side: usize) -> f32 {
        (1. + self.lift(side) * 0.45).recip()
    }

    pub(crate) fn fov(&self, base: f32, side: usize) -> f32 {
        if self.0[side] == 0. {
            return base;
        }
        2. * ((base * 0.5).tan() * self.scale(side)).atan()
    }
}

pub(crate) fn aim(
    time: Res<Time>,
    round: Res<Round>,
    grab: Res<CursorGrab>,
    first: Res<PlayerIntent>,
    second: Res<SecondInput>,
    (weapon, body): (
        Res<Weapon>,
        Single<&crate::player::SimState, With<crate::player::Player>>,
    ),
    mut sights: ResMut<Sights>,
) {
    let duel = round.duel();
    if round.screen != Screen::Playing
        || !grab.0
        || duel
            .and_then(|s| s.network_status())
            .is_some_and(|s| s != Status::Playing)
    {
        *sights = default();
        return;
    }
    for (i, held) in [first.aim, second.aim].into_iter().enumerate() {
        let available = if let Some(s) = duel {
            let pilot = &s.game.fighters()[i];
            if !pilot.alive() || (i == 1 && s.opponent != Opponent::Local) {
                sights.0[i] = 0.;
                continue;
            }
            pilot.weapon.reload_remaining.is_none() && !pilot.body.vaulting
        } else {
            i == 0 && weapon.state.reload_remaining.is_none() && !body.current.vaulting
        };
        sights.advance(i, held && available, time.delta_secs());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn magnification_and_look_speed_match_and_release_does_not_drift() {
        for angle in [30_f32, 80., 120.] {
            let base = angle.to_radians();
            let mut sights = Sights::default();
            for _ in 0..100 {
                sights.advance(0, true, 0.09);
                assert!((sights.lift(0) - 0.5).abs() < 1e-5);
                sights.advance(0, true, 0.1);
                assert!(sights.raised(0));
                assert!(!sights.raised(1));
                assert_eq!(base, sights.fov(base, 1));
                let ratio = (base * 0.5).tan() / (sights.fov(base, 0) * 0.5).tan();
                assert!((ratio - 1.45).abs() < 1e-5);
                assert!((ratio * sights.scale(0) - 1.).abs() < 1e-5);
                sights.advance(0, false, 0.15);
                assert_eq!(base, sights.fov(base, 0));
            }
        }
    }
}
