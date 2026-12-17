//! 対戦の描画準備と、同時プレイ用の左右の視点。
use super::{Opponent, avatar};
use crate::{
    ClientSet,
    map::{HarborMaterials, ViewModel, harbor},
    player::PlayerCamera,
    round::{Round, Screen},
    settings::{QualityPreset, Settings},
};
use bevy::{
    anti_alias::fxaa::Fxaa,
    camera::{CameraUpdateSystems, visibility::RenderLayers},
    core_pipeline::prepass::DepthPrepass,
    prelude::*,
    render::{ExtractSchedule, MainWorld, RenderApp, render_resource::PipelineCache},
};

/// シェーダーを準備している間に、練習や試合の残り時間が減るのを防ぐ。
#[derive(Resource, Default)]
pub(crate) struct ReadyFrames {
    submitted: bool,
    stable: u8,
}

impl ReadyFrames {
    pub(crate) fn ready(&self) -> bool {
        self.stable >= 6
    }

    fn observe(&mut self, screen: Screen, waiting: bool) {
        match screen {
            // ポーズ中は 3D カメラを止めるため、準備状況もそのまま保つ。
            Screen::Pause => {}
            Screen::Playing if !self.submitted => self.submitted = true,
            Screen::Playing if !self.ready() => {
                self.stable = if waiting { 0 } else { self.stable + 1 };
            }
            Screen::Playing => {}
            _ => *self = Self::default(),
        }
    }
}

fn check_pipelines(mut world: ResMut<MainWorld>, pipelines: Res<PipelineCache>) {
    let screen = world
        .get_resource::<Round>()
        .map_or(Screen::Home, |r| r.screen);
    let Some(mut frames) = world.get_resource_mut::<ReadyFrames>() else {
        return;
    };
    frames.observe(screen, pipelines.waiting_pipelines().next().is_some());
}

pub(crate) struct DuelViewPlugin;

impl Plugin for DuelViewPlugin {
    fn build(&self, app: &mut App) {
        if let Some(render) = app.get_sub_app_mut(RenderApp) {
            render.add_systems(ExtractSchedule, check_pipelines);
            app.init_resource::<ReadyFrames>();
        }
        app.add_systems(PostStartup, (spawn_cameras, avatar::spawn).after(harbor))
            .add_systems(
                PostUpdate,
                (
                    (split_view, lower_view, zoom)
                        .chain()
                        .after(crate::player::present_camera)
                        .before(CameraUpdateSystems),
                    avatar::prepare,
                    avatar::present,
                )
                    .in_set(ClientSet::Present),
            );
    }
}

#[derive(Component)]
struct SecondCamera;

fn spawn_cameras(
    mut commands: Commands,
    paint: Res<HarborMaterials>,
    settings: Res<Settings>,
    primary: Single<(Entity, &Projection), With<PlayerCamera>>,
    mut images: ResMut<Assets<Image>>,
) {
    let (main, projection) = primary.into_inner();
    let target = crate::settings::scene_target(&mut commands, &mut images, UVec2::ONE);
    commands
        .entity(main)
        .insert(RenderLayers::from_layers(&[0, 2]));
    let second = commands
        .spawn((
            SecondCamera,
            Camera3d::default(),
            Camera {
                order: -1,
                is_active: false,
                ..default()
            },
            target,
            projection.clone(),
            paint.atmosphere(),
            RenderLayers::from_layers(&[0, 1]),
        ))
        .id();
    configure_views(&mut commands, [main, second], settings.graphics.preset);
}

fn configure_views(commands: &mut Commands, cameras: [Entity; 2], preset: QualityPreset) {
    for camera in cameras {
        let mut view = commands.entity(camera);
        view.insert((Msaa::Off, Fxaa::default()));
        // 先に奥行きを決め、壁や荷物の裏に隠れる画素で材質を評価しないようにする。
        // Low は色だけの軽い材質を使うため、頂点の再処理と深度のコピーを省く。
        if preset != QualityPreset::Low {
            view.insert(DepthPrepass);
        }
    }
}

type SecondaryView = (With<SecondCamera>, Without<PlayerCamera>);

fn split_view(
    round: Res<Round>,
    frames: Option<Res<ReadyFrames>>,
    time: Res<Time<Fixed>>,
    mut left: Single<&mut Camera, With<PlayerCamera>>,
    second: Single<(&mut Camera, &mut Transform), SecondaryView>,
    mut model: Single<&mut Visibility, With<ViewModel>>,
) {
    let (mut right, mut eye) = second.into_inner();
    // メニューは不透明な全画面画像。裏で 3D と影を描き続ける必要はない。
    // 初回の 3D パイプラインを作る前に、開始操作を受けたことを画面で伝える。
    let playing = round.screen == Screen::Playing && frames.is_none_or(|f| f.submitted);
    if left.is_active != playing {
        left.is_active = playing;
    }
    let Some(session) = round
        .duel()
        .filter(|s| playing && s.opponent == Opponent::Local)
    else {
        if right.is_active {
            right.is_active = false;
        }
        let down = round.duel().is_some_and(|s| !s.game.fighters()[0].alive());
        model.set_if_neq(if down {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        });
        return;
    };
    model.set_if_neq(Visibility::Hidden);
    if !right.is_active {
        right.is_active = true;
    }
    let rival = &session.game.fighters()[1];
    let previous = &session.previous[1];
    let previous_eye = previous.position + Vec3::Y * previous.eye_height;
    eye.translation = previous_eye.lerp(rival.eye(), time.overstep_fraction());
    eye.rotation = Quat::from_euler(
        EulerRot::YXZ,
        rival.yaw + rival.recoil.yaw,
        rival.pitch + rival.recoil.pitch,
        0.,
    );
}

type PlayCameras = Or<(With<PlayerCamera>, With<SecondCamera>)>;

// 復活待ちの視点だけを下げる。上階では高架の床より下へ潜らない。
fn lower_view(
    round: Res<Round>,
    fixed: Res<Time<Fixed>>,
    mut cameras: Query<(&mut Transform, Has<SecondCamera>), PlayCameras>,
) {
    let Some(duel) = round.duel() else {
        return;
    };
    for (mut camera, second) in &mut cameras {
        if second && duel.opponent != Opponent::Local {
            continue;
        }
        let fighter = &duel.game.fighters()[usize::from(second)];
        if fighter.alive() {
            continue;
        }
        let age = edge_shared::duel::RESPAWN_TICKS.saturating_sub(fighter.respawn_ticks) as f32
            + fixed.overstep_fraction();
        let t = (age / 42.).min(1.);
        let sink = t * t * (3. - 2. * t);
        let floor = fighter.body.position.y + 0.29;
        camera.translation.y = camera.translation.y.lerp(floor, sink);
        camera.rotation *= Quat::from_rotation_z(0.21 * sink);
    }
}

// 分割時の両画面は照準と縦横比を独立に保つ。
fn zoom(
    settings: Res<Settings>,
    sights: Res<crate::weapon::Sights>,
    mut cameras: Query<(&mut Projection, Has<SecondCamera>), PlayCameras>,
) {
    for (mut projection, second) in &mut cameras {
        let fov = sights.fov(
            settings.graphics.fov_degrees.to_radians(),
            usize::from(second),
        );
        if matches!(&*projection, Projection::Perspective(p) if p.fov != fov)
            && let Projection::Perspective(p) = &mut *projection
        {
            p.fov = fov;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_views_use_the_same_passes_and_low_avoids_the_depth_copy() {
        for preset in [
            QualityPreset::Low,
            QualityPreset::Medium,
            QualityPreset::High,
        ] {
            let mut world = World::new();
            let cameras = [
                world.spawn(Camera3d::default()).id(),
                world.spawn(Camera3d::default()).id(),
            ];
            configure_views(&mut world.commands(), cameras, preset);
            world.flush();
            for entity in cameras {
                let view = world.entity(entity);
                assert_eq!(
                    view.contains::<DepthPrepass>(),
                    preset != QualityPreset::Low
                );
                assert_eq!(view.get::<Msaa>(), Some(&Msaa::Off));
                assert!(view.get::<Fxaa>().unwrap().enabled);
            }
        }
    }

    #[test]
    fn startup_waits_for_rendering_once_and_preserves_readiness_on_pause() {
        let mut frames = ReadyFrames::default();
        let mut round = Round::default();
        round.screen = Screen::Playing;
        assert!(round.loading(Some(&frames)));
        assert!(!round.loading(None)); // 描画のないテストやサーバーを待たせない。
        frames.observe(Screen::Playing, false);
        assert!(frames.submitted);
        for _ in 0..4 {
            frames.observe(Screen::Playing, false);
        }
        frames.observe(Screen::Playing, true);
        for _ in 0..5 {
            frames.observe(Screen::Playing, false);
        }
        assert!(round.loading(Some(&frames)));
        frames.observe(Screen::Playing, false);
        assert!(!round.loading(Some(&frames)));
        // 一度開始した後に別の材質が読み込まれても、試合を止めない。
        frames.observe(Screen::Playing, true);
        frames.observe(Screen::Pause, true);
        assert!(frames.ready());
        frames.observe(Screen::Home, false);
        assert!(!frames.submitted && !frames.ready());
    }

    #[test]
    fn menus_stop_both_views_and_resume_restores_the_playing_view() {
        let mut app = App::new();
        app.init_resource::<Round>()
            .init_resource::<Time<Fixed>>()
            .add_systems(Update, split_view);
        let left = app
            .world_mut()
            .spawn((PlayerCamera, Camera3d::default()))
            .id();
        let right = app
            .world_mut()
            .spawn((SecondCamera, Camera3d::default()))
            .id();
        app.world_mut().spawn((ViewModel, Visibility::default()));
        for screen in [
            Screen::Home,
            Screen::Options,
            Screen::Playing,
            Screen::Pause,
            Screen::Playing,
            Screen::Results,
            Screen::Handoff,
        ] {
            app.world_mut().resource_mut::<Round>().screen = screen;
            app.update();
            let camera = |entity| app.world().get::<Camera>(entity).unwrap();
            assert_eq!(camera(left).is_active, screen == Screen::Playing);
            assert!(!camera(right).is_active);
        }
    }
}
