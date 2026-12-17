//! メニュー、試合、結果に合わせて音源を切り替える。
mod arsenal;
mod effects;
mod ground;
mod voices;

use effects::effects;
use voices::Priority;

use crate::{
    duel::Opponent,
    player::PlayerCamera,
    round::{GOAL, Round, Screen},
    settings::Settings,
};
use bevy::{audio::Volume, prelude::*, transform::TransformSystems};

pub struct SoundPlugin;
impl Plugin for SoundPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(PostStartup, (add_listener, arsenal::preload))
            .add_systems(
                PostUpdate,
                (volume, soundtrack, effects, voices::limit)
                    .chain()
                    .before(TransformSystems::Propagate),
            );
    }
}

fn add_listener(mut commands: Commands, camera: Single<Entity, With<PlayerCamera>>) {
    commands.entity(*camera).insert(SpatialListener::default());
}

#[derive(Component)]
struct Track;

fn volume(
    settings: Res<Settings>,
    mut global: ResMut<GlobalVolume>,
    mut sinks: Query<(&mut AudioSink, &PlaybackSettings)>,
    mut spatial: Query<(&mut SpatialAudioSink, &PlaybackSettings)>,
) {
    if settings.is_changed() {
        global.volume = Volume::Linear(settings.audio.volume as f32 / 100.);
    }
    // Bevy が同じフレームの処理後に追加した音源にも次回の実行で反映する。
    for (mut sink, spec) in &mut sinks {
        if global.is_changed() || sink.is_added() {
            sink.set_volume(spec.volume * global.volume);
        }
    }
    for (mut sink, spec) in &mut spatial {
        if global.is_changed() || sink.is_added() {
            sink.set_volume(spec.volume * global.volume);
        }
    }
}

fn announce(commands: &mut Commands, assets: &AssetServer, file: &'static str) {
    voices::play(commands, assets, file, 0.85, 1., Priority::Announce, None);
}

fn soundtrack(
    mut commands: Commands,
    assets: Res<AssetServer>,
    round: Res<Round>,
    tracks: Query<Entity, With<Track>>,
    mut previous: Local<Option<Screen>>,
    mut last: Local<u32>,
) {
    use Screen::*;
    let network = round.duel().and_then(|duel| duel.network_status());
    let screen = if round.screen == Network
        || matches!(
            network,
            Some(
                crate::duel::Status::Connecting
                    | crate::duel::Status::Preparing
                    | crate::duel::Status::Waiting
            )
        ) {
        Home
    } else {
        round.screen
    };
    if screen == Playing && *last > 10 && round.seconds() <= 10 {
        announce(&mut commands, &assets, "audio/voice/ann_ten_seconds.ogg");
    }
    *last = round.seconds();
    if *previous == Some(screen) {
        return;
    }
    let from = previous.replace(screen);
    if from.is_some() {
        voices::play(
            &mut commands,
            &assets,
            "desktop/click.ogg",
            0.6,
            1.,
            Priority::Feedback,
            None,
        );
    }
    if screen == Options || (screen == Home && from == Some(Options)) {
        return;
    }
    for entity in &tracks {
        commands.entity(entity).despawn();
    }
    let track = match screen {
        Home => "desktop/menu.ogg",
        Playing => {
            if from != Some(Pause) {
                announce(&mut commands, &assets, "audio/voice/ann_match_start.ogg");
            }
            "desktop/play.ogg"
        }
        Results if network.is_some_and(crate::duel::Status::failed) => return,
        Results => {
            let won = round.duel().map_or_else(
                || round.turns() || round.score >= GOAL,
                |duel| {
                    duel.opponent == Opponent::Local
                        || duel.game.outcome() == Some(edge_shared::duel::Outcome::First)
                },
            );
            let end = if won {
                "audio/music/jingle_victory.ogg"
            } else {
                "audio/music/jingle_defeat.ogg"
            };
            commands.spawn((
                Track,
                AudioPlayer::new(assets.load(end)),
                PlaybackSettings::DESPAWN.with_volume(Volume::Linear(0.45)),
            ));
            return;
        }
        _ => return,
    };
    commands.spawn((
        Track,
        AudioPlayer::new(assets.load(track)),
        PlaybackSettings::LOOP.with_volume(Volume::Linear(0.23)),
    ));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn late_spatial_sink_observes_mute_and_ignores_pending_timeout() {
        use std::time::Duration;
        let mut app = App::new();
        app.init_resource::<Settings>()
            .init_resource::<GlobalVolume>()
            .init_resource::<Time<Real>>()
            .add_systems(PostUpdate, (volume, voices::limit).chain());
        app.update();
        app.world_mut().resource_mut::<Settings>().audio.volume = 0;
        app.update();
        let (mixer, _samples) =
            rodio::mixer::mixer(2.try_into().unwrap(), 48_000.try_into().unwrap());
        let spatial =
            rodio::SpatialPlayer::connect_new(&mixer, [1., 0., 0.], [-1., 0., 0.], [1., 0., 0.]);
        let id = app
            .world_mut()
            .spawn((
                SpatialAudioSink::new(spatial),
                PlaybackSettings::DESPAWN
                    .with_volume(Volume::Linear(0.5))
                    .with_spatial(true),
                voices::Voice::new(Priority::Action),
            ))
            .id();
        app.world_mut()
            .resource_mut::<Time<Real>>()
            .advance_by(Duration::from_secs(3));
        app.update();
        assert_eq!(
            app.world()
                .get::<SpatialAudioSink>(id)
                .unwrap()
                .volume()
                .to_linear(),
            0.
        );
        app.world_mut().resource_mut::<Settings>().audio.volume = 50;
        app.update();
        assert_eq!(
            app.world()
                .get::<SpatialAudioSink>(id)
                .unwrap()
                .volume()
                .to_linear(),
            0.25
        );
    }

    #[test]
    fn late_sink_observes_mute_and_preserves_track_gain() {
        let mut app = App::new();
        app.init_resource::<Settings>()
            .init_resource::<GlobalVolume>()
            .add_systems(PostUpdate, volume);
        app.update();
        app.world_mut().resource_mut::<Settings>().audio.volume = 0;
        app.update();

        // 同じフレームの音量処理後に Commands が反映された状態を再現する。
        let (player, _output) = rodio::Player::new();
        let id = app
            .world_mut()
            .spawn((
                AudioSink::new(player),
                PlaybackSettings::LOOP.with_volume(Volume::Linear(0.25)),
            ))
            .id();
        app.update();
        assert_eq!(
            app.world()
                .get::<AudioSink>(id)
                .unwrap()
                .volume()
                .to_linear(),
            0.
        );
        app.world_mut().resource_mut::<Settings>().audio.volume = 50;
        app.update();
        assert_eq!(
            app.world()
                .get::<AudioSink>(id)
                .unwrap()
                .volume()
                .to_linear(),
            0.125
        );
    }
}
