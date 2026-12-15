//! 1対1の港湾作業ロボットと、同時プレイ用の左右の視点。
use super::{Opponent, Status};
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
        app.add_systems(PostStartup, (spawn_cameras.after(harbor), spawn_robots))
            .add_systems(
                PostUpdate,
                (
                    split_view.before(CameraUpdateSystems),
                    position_robots,
                    color_robots,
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
    main: Single<(&mut Camera, Ref<Projection>), With<PlayerCamera>>,
    second: Single<(&mut Camera, &mut Projection, &mut Transform), SecondaryView>,
    mut model: Single<&mut Visibility, With<ViewModel>>,
) {
    let (mut left, projection) = main.into_inner();
    let (mut right, mut right_projection, mut eye) = second.into_inner();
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
    if !right.is_active || projection.is_changed() {
        *right_projection = (*projection).clone();
    }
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

#[derive(Component)]
struct Robot(usize);

#[derive(Component)]
struct Panel(usize);

#[derive(Resource)]
struct Paint {
    sides: [Handle<StandardMaterial>; 2],
    flash: Handle<StandardMaterial>,
    shield: Handle<StandardMaterial>,
    pulse: Handle<StandardMaterial>,
}

fn spawn_robots(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let cube = meshes.add(Cuboid::default());
    let joint = materials.add(Color::srgb(0.08, 0.15, 0.19));
    let mut paint = |r, g, b| {
        materials.add(StandardMaterial {
            base_color: Color::srgb(r, g, b),
            emissive: LinearRgba::rgb(r * 0.4, g * 0.4, b * 0.4),
            perceptual_roughness: 0.5,
            ..default()
        })
    };
    let visor = paint(0.24, 0.98, 1.);
    let colors = Paint {
        sides: [paint(0.03, 0.55, 0.99), paint(0.98, 0.24, 0.04)],
        flash: paint(1., 1., 1.),
        shield: paint(0.20, 0.99, 0.65),
        pulse: paint(1., 0.85, 0.13),
    };
    for (side, shell) in colors.sides.iter().enumerate() {
        let layer = RenderLayers::layer(side + 1);
        commands
            .spawn((Robot(side), Transform::default(), Visibility::Hidden))
            .with_children(|root| {
                // 港湾用の小型運搬機。上部のバイザーを正面に向ける。
                let mut part =
                    |position: [f32; 3], size: [f32; 3], material: &Handle<StandardMaterial>| {
                        let mut child = root.spawn((
                            Mesh3d(cube.clone()),
                            MeshMaterial3d(material.clone()),
                            layer.clone(),
                            Transform::from_translation(position.into()).with_scale(size.into()),
                        ));
                        if material == shell {
                            child.insert(Panel(side));
                        }
                    };
                part([0., 1.07, 0.], [0.48, 0.54, 0.42], shell);
                part([0., 1.36, 0.], [0.26, 0.12, 0.26], &joint);
                part([0., 1.60, 0.], [0.58, 0.39, 0.50], shell);
                part([0., 1.59, -0.254], [0.51, 0.20, 0.03], &joint);
                part([0., 1.60, -0.271], [0.40, 0.07, 0.02], &visor);
                part([0., 0.74, 0.], [0.45, 0.15, 0.38], &joint);
                for sign in [-1., 1.] {
                    part([0.29 * sign, 1.12, 0.], [0.12, 0.33, 0.37], &joint);
                    part([0.29 * sign, 0.92, -0.12], [0.13, 0.24, 0.4], shell);
                    part([0.14 * sign, 0.48, 0.], [0.17, 0.43, 0.20], &joint);
                    part([0.14 * sign, 0.23, 0.], [0.23, 0.28, 0.27], shell);
                    part([0.14 * sign, 0.065, -0.05], [0.23, 0.13, 0.40], &joint);
                }
            });
    }
    commands.insert_resource(colors);
}

fn position_robots(
    round: Res<Round>,
    time: Res<Time<Fixed>>,
    mut robots: Query<(&Robot, &mut Transform, &mut Visibility)>,
) {
    for (&Robot(i), mut transform, mut visibility) in &mut robots {
        let Some(session) = round.duel().filter(|s| {
            s.game.fighters()[i].alive()
                && !matches!(
                    s.network_status(),
                    Some(Status::Connecting | Status::Preparing | Status::Waiting)
                )
        }) else {
            visibility.set_if_neq(Visibility::Hidden);
            continue;
        };
        let fighter = &session.game.fighters()[i];
        visibility.set_if_neq(Visibility::Inherited);
        transform.translation = session.previous[i]
            .position
            .lerp(fighter.body.position, time.overstep_fraction());
        transform.rotation = Quat::from_rotation_y(fighter.yaw);
        transform.scale.y = if fighter.body.crouching { 2. / 3. } else { 1. };
    }
}

fn color_robots(
    round: Res<Round>,
    paint: Res<Paint>,
    mut panels: Query<(&Panel, &mut MeshMaterial3d<StandardMaterial>)>,
) {
    let Some(session) = round.duel() else { return };
    for (&Panel(i), mut material) in &mut panels {
        let color = if session.game.fighters()[i].shield_ticks > 0 {
            &paint.shield
        } else if session.hit_ticks[i] > 0 {
            &paint.flash
        } else if session.firing_ticks[i] > 0 {
            &paint.pulse
        } else {
            &paint.sides[i]
        };
        if material.0 != *color {
            material.0 = color.clone();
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
