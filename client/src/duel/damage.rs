//! 被弾時の発射元を記録する。その後の相手の移動を追跡しない。
use bevy::prelude::*;

const DURATION: u32 = 45;

#[derive(Clone, Copy, Default)]
pub(super) struct Damage {
    azimuth: f32,
    remaining: u32,
}

impl Damage {
    pub fn step(&mut self, victim: Vec3, source: Option<Vec3>, reset: bool) {
        self.remaining = self.remaining.saturating_sub(1);
        if reset {
            *self = Self::default();
        } else if let Some(source) = source {
            let offset = (source - victim).xz();
            if offset.length_squared() > 0.0001 {
                self.azimuth = offset.x.atan2(-offset.y);
                self.remaining = DURATION;
            }
        }
    }

    pub fn view(&self, yaw: f32) -> Option<(Rot2, f32)> {
        (self.remaining != 0).then(|| {
            // ワールドは左回転が正、UIは時計回りが正。
            let turn = Rot2::radians(self.azimuth + yaw);
            let strength = (self.remaining as f32 / DURATION as f32 * 1.65).min(1.);
            (turn, strength)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::FRAC_PI_2;

    #[test]
    fn front_right_back_left_follow_the_camera_and_old_hits_fade() {
        let mut d = Damage::default();
        for (source, expected) in [
            (Vec3::NEG_Z, Vec2::NEG_Y),
            (Vec3::X, Vec2::X),
            (Vec3::Z, Vec2::Y),
            (Vec3::NEG_X, Vec2::NEG_X),
        ] {
            d.step(Vec3::ZERO, Some(source), false);
            let (angle, alpha) = d.view(0.).unwrap();
            assert!((angle * Vec2::NEG_Y).distance(expected) < 1e-5);
            assert_eq!(alpha, 1.);
        }
        // 左の相手に向き直ると正面に来る。
        assert!((d.view(FRAC_PI_2).unwrap().0 * Vec2::NEG_Y).distance(Vec2::NEG_Y) < 1e-5);
        for _ in 0..DURATION - 1 {
            d.step(Vec3::X, None, false);
        }
        assert!(d.view(0.).unwrap().1 < 0.05);
        d.step(Vec3::X, None, false);
        assert!(d.view(0.).is_none());
        d.step(Vec3::X, Some(Vec3::ZERO), false);
        d.step(Vec3::ZERO, Some(Vec3::X), true);
        assert!(d.view(0.).is_none());
    }
}
