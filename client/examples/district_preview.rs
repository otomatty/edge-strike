//! tools/maps/previews.sh から呼ぶ。競技用のカメラを移動し、背景用の PNG をゲーム内で撮影する。
use bevy::{
    prelude::*,
    render::{
        RenderPlugin,
        view::screenshot::{Screenshot, ScreenshotCaptured, save_to_disk},
    },
    transform::TransformSystems,
};
use clap::Parser;
use edge_client::{
    ClientPlugins, ClientSet, duel::Opponent, map::SelectedArena, player::PlayerCamera,
    round::Start, settings::Cli,
};
use edge_shared::duel::Arena;
use std::path::Path;

fn main() -> std::io::Result<()> {
    let cli = Cli::parse();
    assert!(
        cli.arena.0 != Arena::Basin,
        "撮影する新地区を --arena で指定してください"
    );
    let settings = cli.load_settings();
    let window = settings.graphics.window();
    App::new()
        .insert_resource(cli.arena)
        .insert_resource(cli.preferences())
        .insert_resource(settings)
        .add_plugins(
            DefaultPlugins
                .set(RenderPlugin {
                    synchronous_pipeline_compilation: true,
                    ..default()
                })
                .set(WindowPlugin {
                    primary_window: Some(window),
                    ..default()
                })
                .set(cli.asset_plugin()?),
        )
        .add_plugins(ClientPlugins)
        .add_systems(
            PostStartup,
            |mut clock: ResMut<Time<Virtual>>, mut start: MessageWriter<Start>| {
                clock.pause();
                start.write(Start::Duel(Opponent::Cpu));
            },
        )
        .add_systems(
            PostUpdate,
            capture
                .after(ClientSet::Present)
                .before(TransformSystems::Propagate),
        )
        .run();
    Ok(())
}

type Foreground = Or<(
    (With<Node>, Without<ImageNode>),
    (With<WorldAssetRoot>, With<ChildOf>),
)>;

fn capture(
    mut commands: Commands,
    mut frames: Local<u32>,
    area: Res<SelectedArena>,
    mut camera: Single<(&Camera, &mut Transform), With<PlayerCamera>>,
    mut overlays: Query<&mut Visibility, Foreground>,
) {
    if !camera.0.is_active {
        return;
    }
    let (from, look) = match area.0 {
        Arena::Market => ([12., 8.3, 13.], [-6., 3.2, 5.6]),
        Arena::Grove => ([-13.8, 11.8, 23.], [-8., 7.1, -5.2]),
        Arena::Plant => ([15.7, 10.4, 12.7], [-2.7, 5.2, 0.]),
        Arena::Basin => unreachable!(),
    };
    *camera.1 = Transform::from_translation(Vec3::from_array(from))
        .looking_at(Vec3::from_array(look), Vec3::Y);
    for mut layer in &mut overlays {
        layer.set_if_neq(Visibility::Hidden);
    }
    *frames += 1;
    if *frames == 60 {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../assets/desktop")
            .join(format!("{}.png", area.0.room_key()));
        commands
            .spawn(Screenshot::primary_window())
            .observe(save_to_disk(path))
            .observe(
                |_: On<ScreenshotCaptured>, mut exit: MessageWriter<AppExit>| {
                    exit.write(AppExit::Success);
                },
            );
    }
}
