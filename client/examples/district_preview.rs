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

fn capture(
    mut commands: Commands,
    mut frames: Local<u32>,
    area: Res<SelectedArena>,
    mut camera: Single<(&Camera, &mut Transform, &bevy::camera::RenderTarget), With<PlayerCamera>>,
    mut foreground: Query<&mut Visibility, (With<WorldAssetRoot>, With<ChildOf>)>,
) {
    if !camera.0.is_active {
        return;
    }
    let (from, look) = match area.0 {
        Arena::Market => ([18.4, 9.84, 31.86], [2.47, 3.4, 20.61]),
        Arena::Grove => ([16., 8.83, 26.], [9.27, 4.36, 3.34]),
        Arena::Plant => ([23., 8.5, 7.42], [4., 4., 2.4]),
        Arena::Basin => ([-18.83, 8.39, -15.25], [-9.72, 3.3, -1.9]),
    };
    *camera.1 = Transform::from_translation(Vec3::from_array(from))
        .looking_at(Vec3::from_array(look), Vec3::Y);
    for mut layer in &mut foreground {
        layer.set_if_neq(Visibility::Hidden);
    }
    *frames += 1;
    if *frames == 60 {
        let bevy::camera::RenderTarget::Image(output) = camera.2 else {
            panic!("ゲーム画面の出力先が見つかりません");
        };
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../assets")
            .join(area.artwork());
        commands
            .spawn(Screenshot::image(output.handle.clone()))
            .observe(save_to_disk(path))
            .observe(
                |_: On<ScreenshotCaptured>, mut exit: MessageWriter<AppExit>| {
                    exit.write(AppExit::Success);
                },
            );
    }
}
