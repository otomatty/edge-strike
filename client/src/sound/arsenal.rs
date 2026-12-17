//! 武器別の発射音と、装填アニメーションに同期する短い機械音。
use crate::weapon::WeaponKind;
use bevy::prelude::*;

pub(super) struct Sounds {
    pub shot: &'static str,
    release: &'static str,
    pitch: f32,
}

impl Sounds {
    pub fn for_kind(kind: WeaponKind) -> Self {
        let (shot, release, pitch) = match kind {
            WeaponKind::Kite => ("desktop/kite_shot.ogg", "desktop/kite_release.ogg", 1.),
            WeaponKind::Moth => ("desktop/moth_shot.ogg", "desktop/moth_release.ogg", 1.24),
            WeaponKind::Wren => ("desktop/wren_shot.ogg", "desktop/wren_release.ogg", 0.87),
        };
        Self {
            shot,
            release,
            pitch,
        }
    }

    pub fn reload(&self, stage: u8) -> Option<(&'static str, f32)> {
        match stage {
            1 => Some((self.release, 1.)),
            2 => Some(("desktop/seat.ogg", self.pitch)),
            3 => Some(("desktop/rack.ogg", self.pitch)),
            _ => None,
        }
    }
}

pub(super) const EMPTY: &str = "desktop/empty.ogg";
pub(super) const LAND: &str = "desktop/land.ogg";

#[derive(Resource)]
struct Samples {
    _handles: Vec<Handle<AudioSource>>,
}

pub(super) fn preload(mut commands: Commands, assets: Res<AssetServer>) {
    use super::ground::Ground;
    let mut files = vec![EMPTY, LAND];
    for kind in WeaponKind::ALL {
        let sounds = Sounds::for_kind(kind);
        files.push(sounds.shot);
        files.extend((1..=3).filter_map(|i| sounds.reload(i).map(|s| s.0)));
    }
    files.extend(
        [
            Ground::Concrete,
            Ground::Steel,
            Ground::Wood,
            Ground::Canvas,
        ]
        .map(Ground::file),
    );
    files.sort_unstable();
    files.dedup();
    commands.insert_resource(Samples {
        _handles: files.into_iter().map(|f| assets.load(f)).collect(),
    });
}

#[derive(Default)]
pub(super) struct Reload(u8);

impl Reload {
    // 進捗が飛んだら直近の音だけを鳴らす。遅いフレームで音が重なるのを防ぐ。
    pub fn advance(
        &mut self,
        kind: WeaponKind,
        remaining: Option<f32>,
    ) -> Option<(&'static str, f32)> {
        let Some(t) = remaining else {
            self.0 = 0;
            return None;
        };
        let progress = 1. - t / kind.spec().reload_seconds;
        let stage = if progress >= 0.755 {
            3
        } else if progress >= 0.645 {
            2
        } else if progress >= 0.14 {
            1
        } else {
            0
        };
        if stage <= self.0 {
            return None;
        }
        self.0 = stage;
        Sounds::for_kind(kind).reload(stage)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mechanics_follow_the_magazine_and_bolt_once_per_reload() {
        for kind in WeaponKind::ALL {
            let mut action = Reload::default();
            let time = |elapsed: f32| Some((1. - elapsed) * kind.spec().reload_seconds);
            let sounds = Sounds::for_kind(kind);
            for (progress, expected) in [
                (0.01, 0),
                (0.15, 1),
                (0.60, 0),
                (0.68, 2),
                (0.72, 0),
                (0.78, 3),
                (0.93, 0),
            ] {
                assert_eq!(
                    action.advance(kind, time(progress)),
                    sounds.reload(expected)
                );
            }
            assert_eq!(action.advance(kind, None), None);
            assert_eq!(action.advance(kind, time(0.77)), sounds.reload(3));
            assert_eq!(action.advance(kind, time(0.65)), None);
        }
    }
}
