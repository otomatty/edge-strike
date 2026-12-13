//! メニュー、試合、結果に合わせて音源を切り替える。
use crate::{
    duel::{DuelCue, Opponent},
    player::SimState,
    round::{GOAL, Round, Screen},
    settings::Settings,
    target::TargetHit,
    weapon::{ShotFired, Weapon},
};
use bevy::{audio::Volume, prelude::*};

pub struct SoundPlugin;
impl Plugin for SoundPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            PostUpdate,
            (volume, soundtrack, effects, expire_unplayed).chain(),
        );
    }
}

#[derive(Component)]
struct Track;

fn volume(
    settings: Res<Settings>,
    mut global: ResMut<GlobalVolume>,
    mut sinks: Query<(&mut AudioSink, &PlaybackSettings)>,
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
}

// 音声デバイスがないと Bevy は再生待ちのままなので、短い音を蓄積させない。
#[derive(Component)]
struct Pending(f32);

fn expire_unplayed(
    mut commands: Commands,
    time: Res<Time>,
    mut pending: Query<(Entity, &mut Pending), Without<AudioSink>>,
) {
    for (entity, mut age) in &mut pending {
        age.0 += time.delta_secs();
        if age.0 > 2.0 {
            commands.entity(entity).despawn();
        }
    }
}

fn play(commands: &mut Commands, assets: &AssetServer, file: &'static str, gain: f32) {
    commands.spawn((
        Pending(0.),
        AudioPlayer::new(assets.load(file)),
        PlaybackSettings::DESPAWN.with_volume(Volume::Linear(gain)),
    ));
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
    let screen = round.screen;
    if screen == Playing && *last > 10 && round.seconds() <= 10 {
        play(
            &mut commands,
            &assets,
            "audio/voice/ann_ten_seconds.ogg",
            0.85,
        );
    }
    *last = round.seconds();
    if *previous == Some(screen) {
        return;
    }
    let from = previous.replace(screen);
    if from.is_some() {
        play(&mut commands, &assets, "desktop/click.ogg", 0.6);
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
                play(
                    &mut commands,
                    &assets,
                    "audio/voice/ann_match_start.ogg",
                    0.85,
                );
            }
            "desktop/play.ogg"
        }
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

fn effects(
    mut commands: Commands,
    assets: Res<AssetServer>,
    round: Res<Round>,
    (mut shots, mut hits, mut duel): (
        MessageReader<ShotFired>,
        MessageReader<TargetHit>,
        MessageReader<DuelCue>,
    ),
    (weapon, player): (Res<Weapon>, Single<&SimState>),
    time: Res<Time>,
    (mut step, mut reloading): (Local<f32>, Local<bool>),
) {
    if round.screen != Screen::Playing {
        if round.screen != Screen::Pause {
            *step = 0.;
            *reloading = false;
        }
        return;
    }
    // フレームが遅れても同じ音を一度に重ねない。
    let mut fired = shots.read().last().is_some();
    let mut hit = hits.read().last().map(|hit| hit.destroyed);
    for cue in duel.read() {
        fired |= cue.fired.contains(&true);
        if cue.hit.contains(&true) {
            hit = Some(hit.unwrap_or(false) || cue.defeated.contains(&true));
        }
    }
    if fired {
        play(&mut commands, &assets, "desktop/pulse.ogg", 0.5);
    }
    if let Some(destroyed) = hit {
        play(
            &mut commands,
            &assets,
            if destroyed {
                "desktop/point.ogg"
            } else {
                "desktop/hit.ogg"
            },
            0.55,
        );
    }
    if round
        .duel()
        .is_some_and(|duel| !duel.game.fighters()[0].alive())
    {
        *step = 0.;
        *reloading = false;
        return;
    }
    let reload = weapon.state.reload_remaining.is_some();
    if !*reloading && reload {
        play(&mut commands, &assets, "desktop/reload.ogg", 0.35);
    }
    *reloading = reload;
    if player.current.on_ground {
        *step += player.current.velocity.xz().length() * time.delta_secs();
        if *step >= 2.1 {
            *step = 0.;
            play(&mut commands, &assets, "desktop/step.ogg", 0.36);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
