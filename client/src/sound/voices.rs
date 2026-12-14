//! 短い効果音とアナウンスの発音数を制限する。BGM と結果の曲は別枠で1曲。
use bevy::{
    audio::{SpatialScale, Volume},
    prelude::*,
};
use std::{cmp::Reverse, time::Duration};

const LIMIT: usize = 12;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Priority {
    Movement,
    Action,
    Feedback,
    Announce,
}

#[derive(Component)]
pub(super) struct Voice {
    priority: Priority,
    age: Duration,
}

impl Voice {
    pub(super) fn new(priority: Priority) -> Self {
        Self {
            priority,
            age: Duration::ZERO,
        }
    }
}

pub(super) fn play(
    commands: &mut Commands,
    assets: &AssetServer,
    file: &'static str,
    gain: f32,
    speed: f32,
    priority: Priority,
    source: Option<Vec3>,
) {
    let mut playback = PlaybackSettings::DESPAWN
        .with_volume(Volume::Linear(gain))
        .with_speed(speed);
    if source.is_some() {
        playback = playback
            .with_spatial(true)
            .with_spatial_scale(SpatialScale::new(0.08));
    }
    let mut voice = commands.spawn((
        Voice::new(priority),
        AudioPlayer::new(assets.load(file)),
        playback,
    ));
    if let Some(position) = source {
        voice.insert(Transform::from_translation(position));
    }
}

pub(super) fn limit(
    mut commands: Commands,
    time: Res<Time<Real>>,
    mut voices: Query<(Entity, &mut Voice, Has<AudioSink>, Has<SpatialAudioSink>)>,
    mut order: Local<Vec<(Priority, Reverse<Duration>, Entity)>>,
) {
    order.clear();
    for (id, mut voice, normal, spatial) in &mut voices {
        voice.age = voice.age.saturating_add(time.delta());
        // デバイスがない場合も再生開始を待ち続けない。
        if !normal && !spatial && voice.age >= Duration::from_secs(2) {
            commands.entity(id).try_despawn();
            continue;
        }
        order.push((voice.priority, Reverse(voice.age), id));
    }
    // 同じフレームに追加された音も数える。同じ優先度なら古い方から停止。
    if order.len() > LIMIT {
        order.sort_unstable();
        for &(_, _, id) in &order[..order.len() - LIMIT] {
            commands.entity(id).try_despawn();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn simultaneous_effects_keep_the_announcement_and_the_latest_steps() {
        let mut app = App::new();
        app.init_resource::<Time<Real>>().add_systems(Update, limit);
        let announce = app
            .world_mut()
            .spawn(Voice {
                priority: Priority::Announce,
                age: Duration::from_secs(1),
            })
            .id();
        let mut ids = Vec::new();
        for i in 0..LIMIT + 3 {
            ids.push(
                app.world_mut()
                    .spawn(Voice {
                        priority: Priority::Movement,
                        age: Duration::from_millis(i as u64),
                    })
                    .id(),
            );
        }
        app.update();
        assert!(app.world().get::<Voice>(announce).is_some());
        for (i, id) in ids.into_iter().enumerate() {
            assert_eq!(app.world().get::<Voice>(id).is_some(), i < LIMIT - 1);
        }
        app.world_mut()
            .resource_mut::<Time<Real>>()
            .advance_by(Duration::from_secs(2));
        app.update();
        assert!(
            app.world_mut()
                .query::<&Voice>()
                .iter(app.world())
                .next()
                .is_none()
        );
    }
}
