//! 既定値、RON、起動時の引数を合成する。

mod bindings;
pub use bindings::{Bindings, Control};

use std::{
    fs, hint, io,
    io::Write,
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant},
};

use bevy::{
    asset::AssetPlugin,
    camera::RenderTarget,
    light::{CascadeShadowConfigBuilder, DirectionalLightShadowMap},
    prelude::*,
    render::render_resource::{Extent3d, TextureFormat},
    ui::{GlobalZIndex, IsDefaultUiCamera},
    window::{MonitorSelection, PresentMode, PrimaryWindow, WindowMode, WindowResolution},
};
use clap::{Args, Parser, ValueEnum};
use ron::{Options, error::SpannedError, extensions::Extensions};
use serde::{Deserialize, Serialize};

use crate::player::{PlayerCamera, spawn_camera};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AudioSettings {
    pub volume: u8,
}
impl Default for AudioSettings {
    fn default() -> Self {
        Self { volume: 60 }
    }
}

#[derive(Resource)]
pub struct Preferences(pub PathBuf);

impl Preferences {
    fn read(&self) -> io::Result<Choices> {
        match fs::read_to_string(&self.0) {
            Ok(data) => ron::from_str(&data)
                .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Choices::default()),
            Err(error) => Err(error),
        }
    }

    // 起動引数や設定ファイルだけで指定した項目を、画面での変更に混ぜない。
    pub(crate) fn save_changes(&self, before: &Settings, after: &Settings) -> io::Result<()> {
        let mut choices = self.read()?;
        if before.graphics.fov_degrees != after.graphics.fov_degrees {
            choices.fov = Some(after.graphics.fov_degrees);
        }
        if before.graphics.fps_limit != after.graphics.fps_limit {
            choices.fps = Some(after.graphics.fps_limit);
        }
        if before.graphics.vsync != after.graphics.vsync {
            choices.vsync = Some(after.graphics.vsync);
        }
        if before.graphics.fullscreen != after.graphics.fullscreen {
            choices.fullscreen = Some(after.graphics.fullscreen);
        }
        if before.graphics.shadow_quality != after.graphics.shadow_quality {
            choices.shadows = Some(after.graphics.shadow_quality);
        }
        if before.controls.bindings != after.controls.bindings {
            choices.bindings = Some(after.controls.bindings);
        }
        if before.controls.mouse_sensitivity != after.controls.mouse_sensitivity {
            choices.sensitivity = Some(after.controls.mouse_sensitivity);
        }
        if before.controls.invert_y != after.controls.invert_y {
            choices.invert = Some(after.controls.invert_y);
        }
        if before.cpu_level != after.cpu_level {
            choices.cpu_level = Some(after.cpu_level);
        }
        if before.audio.volume != after.audio.volume {
            choices.volume = Some(after.audio.volume);
        }
        self.save(&choices)
    }

    fn save(&self, choices: &Choices) -> io::Result<()> {
        let data = ron::to_string(choices).map_err(io::Error::other)?;
        self.replace(|file| file.write_all(data.as_bytes()))
    }

    fn replace(&self, write: impl FnOnce(&mut fs::File) -> io::Result<()>) -> io::Result<()> {
        let dir = self
            .0
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        // 失敗時は一時ファイルだけが破棄され、以前の設定は残る。
        let mut temp = tempfile::NamedTempFile::new_in(dir)?;
        write(temp.as_file_mut())?;
        temp.as_file().sync_all()?;
        temp.persist(&self.0)?;
        Ok(())
    }
}

#[derive(Default, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
struct Choices {
    pub fov: Option<f32>,
    pub sensitivity: Option<f32>,
    pub volume: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cpu_level: Option<CpuLevel>,
    pub fps: Option<u32>,
    pub invert: Option<bool>,
    pub vsync: Option<bool>,
    pub fullscreen: Option<bool>,
    pub shadows: Option<ShadowQuality>,
    pub bindings: Option<Bindings>,
}

impl Choices {
    fn apply(&self, settings: &mut Settings) {
        let g = &mut settings.graphics;
        g.fov_degrees = self.fov.unwrap_or(g.fov_degrees);
        g.fps_limit = self.fps.unwrap_or(g.fps_limit);
        g.vsync = self.vsync.unwrap_or(g.vsync);
        g.fullscreen = self.fullscreen.unwrap_or(g.fullscreen);
        g.shadow_quality = self.shadows.unwrap_or(g.shadow_quality);
        let c = &mut settings.controls;
        c.bindings = self.bindings.unwrap_or(c.bindings);
        c.mouse_sensitivity = self.sensitivity.unwrap_or(c.mouse_sensitivity);
        c.invert_y = self.invert.unwrap_or(c.invert_y);
        settings.cpu_level = self.cpu_level.unwrap_or(settings.cpu_level);
        settings.audio.volume = self.volume.unwrap_or(settings.audio.volume).min(100);
    }
}

#[derive(Resource, Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Settings {
    pub graphics: GraphicsSettings,
    pub controls: ControlSettings,
    #[serde(default)]
    pub audio: AudioSettings,
    #[serde(default)]
    pub cpu_level: CpuLevel,
    #[serde(default)]
    pub debug: DebugSettings,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct DebugSettings {
    pub show_collision: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, ValueEnum, Serialize, Deserialize)]
pub enum CpuLevel {
    Easy,
    #[default]
    Normal,
    Hard,
}

impl CpuLevel {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Easy => "EASY",
            Self::Normal => "NORMAL",
            Self::Hard => "HARD",
        }
    }

    pub(crate) fn next(self) -> Self {
        match self {
            Self::Easy => Self::Normal,
            Self::Normal => Self::Hard,
            Self::Hard => Self::Easy,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, ValueEnum, Serialize, Deserialize)]
pub enum QualityPreset {
    Low,
    #[default]
    Medium,
    High,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum, Serialize, Deserialize)]
pub enum ShadowQuality {
    Off,
    Low,
    High,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GraphicsSettings {
    pub preset: QualityPreset,
    pub resolution_scale: f32,
    pub shadow_quality: ShadowQuality,
    pub view_distance: f32,
    /// 0 は無制限。
    pub fps_limit: u32,
    pub vsync: bool,
    pub fov_degrees: f32,
    pub window_width: u32,
    pub window_height: u32,
    pub fullscreen: bool,
}

impl GraphicsSettings {
    pub fn from_preset(preset: QualityPreset) -> Self {
        let (resolution_scale, shadow_quality, view_distance, fps_limit) = match preset {
            QualityPreset::Low => (0.6, ShadowQuality::Off, 60.0, 60),
            QualityPreset::Medium => (0.85, ShadowQuality::Low, 100.0, 120),
            QualityPreset::High => (1.0, ShadowQuality::High, 160.0, 0),
        };
        Self {
            preset,
            resolution_scale,
            shadow_quality,
            view_distance,
            fps_limit,
            vsync: true,
            fov_degrees: 80.0,
            window_width: 1280,
            window_height: 720,
            fullscreen: false,
        }
    }

    fn present_mode(&self) -> PresentMode {
        if self.vsync {
            PresentMode::AutoVsync
        } else {
            PresentMode::AutoNoVsync
        }
    }

    fn window_mode(&self) -> WindowMode {
        if self.fullscreen {
            WindowMode::BorderlessFullscreen(MonitorSelection::Current)
        } else {
            WindowMode::Windowed
        }
    }

    pub fn window(&self) -> Window {
        Window {
            title: "edge-strike".into(),
            resolution: WindowResolution::new(self.window_width, self.window_height),
            present_mode: self.present_mode(),
            mode: self.window_mode(),
            ..default()
        }
    }
}

impl Default for GraphicsSettings {
    fn default() -> Self {
        Self::from_preset(QualityPreset::default())
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ControlSettings {
    /// 1 ピクセルあたりの回転角（rad）。
    pub mouse_sensitivity: f32,
    pub invert_y: bool,
    pub pitch_limit: f32,
    #[serde(default)]
    pub bindings: Bindings,
}

impl Default for ControlSettings {
    fn default() -> Self {
        Self {
            mouse_sensitivity: 0.0022,
            invert_y: false,
            pitch_limit: 89.0_f32.to_radians(),
            bindings: default(),
        }
    }
}

/// 部屋名を指定せずに起動したときは参加画面の初期値にだけ使う。
#[derive(Resource, Default)]
pub struct PreferredRelay(pub edge_realtime::Endpoint);

#[derive(Parser, Debug)]
#[command(name = "edge-strike")]
pub struct Cli {
    /// 対戦地区を選ぶ。練習・交代戦は練習場を使用
    #[arg(long, default_value = "basin", value_name = "basin|market|grove|plant")]
    pub arena: crate::map::SelectedArena,
    /// 1人目の銃
    #[arg(long, default_value="kite", value_parser=crate::weapon::armory::parse, value_name="kite|moth|wren")]
    pub weapon: crate::weapon::WeaponKind,
    /// 分割・交代戦の2人目と CPU の銃
    #[arg(long, default_value="kite", value_parser=crate::weapon::armory::parse, value_name="kite|moth|wren")]
    pub weapon_p2: crate::weapon::WeaponKind,
    /// この部屋で通信対戦を開始する
    #[arg(long, value_name = "NAME")]
    realtime_room: Option<crate::duel::Room>,
    /// 通信対戦を2対2で始める
    #[arg(long, requires = "realtime_room")]
    teams: bool,
    /// 信頼する中継のルート（既定は ws://127.0.0.1:8790、外部は wss のみ）
    #[arg(long, value_name = "URL")]
    relay_url: Option<edge_realtime::Endpoint>,
    #[arg(long, default_value = "edge-strike.ron", value_name = "PATH")]
    config: PathBuf,
    #[arg(long, value_name = "DIR")]
    assets: Option<PathBuf>,
    #[command(flatten)]
    graphics: GraphicsOverrides,
    #[arg(long, allow_negative_numbers = true)]
    sensitivity: Option<f32>,
    #[arg(long, num_args = 0..=1, require_equals = true, default_missing_value = "true")]
    invert_y: Option<bool>,
    /// ローカル対戦の CPU の強さ
    #[arg(long, value_enum)]
    cpu_level: Option<CpuLevel>,
    #[arg(long)]
    debug_collision: bool,
}

#[derive(Args, Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct GraphicsOverrides {
    #[arg(long, value_enum)]
    preset: Option<QualityPreset>,
    #[arg(long, allow_negative_numbers = true)]
    resolution_scale: Option<f32>,
    #[arg(long = "shadows", value_enum)]
    shadow_quality: Option<ShadowQuality>,
    #[arg(long, allow_negative_numbers = true)]
    view_distance: Option<f32>,
    #[arg(long)]
    fps_limit: Option<u32>,
    #[arg(long, action = clap::ArgAction::Set)]
    vsync: Option<bool>,
    #[arg(long = "fov", allow_negative_numbers = true)]
    fov_degrees: Option<f32>,
    #[arg(long = "width")]
    window_width: Option<u32>,
    #[arg(long = "height")]
    window_height: Option<u32>,
    #[arg(long, num_args = 0..=1, require_equals = true, default_missing_value = "true")]
    fullscreen: Option<bool>,
}

impl GraphicsOverrides {
    fn apply(&self, graphics: &mut GraphicsSettings) {
        if let Some(preset) = self.preset {
            // プリセットを切り替えても、ウィンドウと視点の設定は引き継ぐ。
            *graphics = GraphicsSettings {
                vsync: graphics.vsync,
                fov_degrees: graphics.fov_degrees,
                window_width: graphics.window_width,
                window_height: graphics.window_height,
                fullscreen: graphics.fullscreen,
                ..GraphicsSettings::from_preset(preset)
            };
        }
        graphics.resolution_scale = self.resolution_scale.unwrap_or(graphics.resolution_scale);
        graphics.shadow_quality = self.shadow_quality.unwrap_or(graphics.shadow_quality);
        graphics.view_distance = self.view_distance.unwrap_or(graphics.view_distance);
        graphics.fps_limit = self.fps_limit.unwrap_or(graphics.fps_limit);
        graphics.vsync = self.vsync.unwrap_or(graphics.vsync);
        graphics.fov_degrees = self.fov_degrees.unwrap_or(graphics.fov_degrees);
        graphics.window_width = self.window_width.unwrap_or(graphics.window_width);
        graphics.window_height = self.window_height.unwrap_or(graphics.window_height);
        graphics.fullscreen = self.fullscreen.unwrap_or(graphics.fullscreen);
    }
}

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct ControlOverrides {
    mouse_sensitivity: Option<f32>,
    invert_y: Option<bool>,
    pitch_limit: Option<f32>,
    bindings: Option<Bindings>,
}

impl ControlOverrides {
    fn apply(&self, controls: &mut ControlSettings) {
        controls.mouse_sensitivity = self.mouse_sensitivity.unwrap_or(controls.mouse_sensitivity);
        controls.invert_y = self.invert_y.unwrap_or(controls.invert_y);
        controls.pitch_limit = self.pitch_limit.unwrap_or(controls.pitch_limit);
        controls.bindings = self.bindings.unwrap_or(controls.bindings);
    }
}

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct FileSettings {
    cpu_level: CpuLevel,
    graphics: GraphicsOverrides,
    controls: ControlOverrides,
}

impl Cli {
    pub fn preferred_relay(&self) -> PreferredRelay {
        PreferredRelay(self.relay_url.clone().unwrap_or_default())
    }

    pub fn realtime_room(&self) -> Option<crate::duel::Room> {
        self.realtime_room.clone().map(|room| {
            room.with_relay(self.preferred_relay().0)
                .with_teams(self.teams)
        })
    }

    pub fn preferences(&self) -> Preferences {
        Preferences(self.config.with_extension("local.ron"))
    }

    pub fn load_settings(&self) -> Settings {
        let file = match fs::read_to_string(&self.config) {
            Ok(contents) => match parse_file(&contents) {
                Ok(file) => Some(file),
                Err(error) => {
                    eprintln!("Warning: {}: {error}", self.config.display());
                    None
                }
            },
            Err(error) if error.kind() == io::ErrorKind::NotFound => None,
            Err(error) => {
                eprintln!("Warning: {}: {error}", self.config.display());
                None
            }
        }
        .unwrap_or_default();
        let path = self.preferences();
        let choices = path.read().unwrap_or_else(|error| {
            eprintln!("Warning: {}: {error}", path.0.display());
            Choices::default()
        });
        merge_settings(file, choices, self)
    }

    pub fn asset_plugin(&self) -> io::Result<AssetPlugin> {
        // 読み込みの基準ディレクトリを絶対パスで指定する。
        // Bevy の範囲制限は、ここで指定したルートからの読み込みに掛かる。
        let path = match &self.assets {
            Some(path) => std::path::absolute(path)?,
            None if std::env::current_exe()?
                .with_file_name("assets/desktop/port.png")
                .is_file() =>
            {
                std::env::current_exe()?.with_file_name("assets")
            }
            None => PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../assets"),
        };
        let file_path = path.into_os_string().into_string().map_err(|_| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                "Asset path must be valid UTF-8",
            )
        })?;
        Ok(AssetPlugin {
            file_path,
            ..default()
        })
    }
}

/// ファイルの内容と引数から、入出力を伴わずに設定を作る。
pub fn compose_settings(contents: Option<&str>, cli: &Cli) -> Result<Settings, SpannedError> {
    let file = contents.map(parse_file).transpose()?.unwrap_or_default();
    Ok(merge_settings(file, Choices::default(), cli))
}

fn parse_file(contents: &str) -> Result<FileSettings, SpannedError> {
    Options::default()
        .with_default_extension(Extensions::IMPLICIT_SOME)
        .from_str(contents)
}

fn merge_settings(file: FileSettings, choices: Choices, cli: &Cli) -> Settings {
    let mut settings = Settings {
        cpu_level: file.cpu_level,
        ..default()
    };
    file.graphics.apply(&mut settings.graphics);
    file.controls.apply(&mut settings.controls);
    choices.apply(&mut settings);
    settings.cpu_level = cli.cpu_level.unwrap_or(settings.cpu_level);
    cli.graphics.apply(&mut settings.graphics);
    ControlOverrides {
        mouse_sensitivity: cli.sensitivity,
        invert_y: cli.invert_y,
        ..default()
    }
    .apply(&mut settings.controls);
    settings.debug.show_collision = cli.debug_collision;
    settings.sanitize();
    settings
}

impl Settings {
    pub fn sanitize(&mut self) {
        let graphics = &mut self.graphics;
        let defaults = GraphicsSettings::from_preset(graphics.preset);
        graphics.resolution_scale = bounded(
            graphics.resolution_scale,
            0.5,
            1.0,
            defaults.resolution_scale,
        );
        graphics.view_distance =
            bounded(graphics.view_distance, 10.0, 1000.0, defaults.view_distance);
        graphics.fps_limit = graphics.fps_limit.min(1000);
        graphics.fov_degrees = bounded(graphics.fov_degrees, 30.0, 120.0, defaults.fov_degrees);
        graphics.window_width = graphics.window_width.clamp(320, 7680);
        graphics.window_height = graphics.window_height.clamp(240, 4320);

        let controls = &mut self.controls;
        let defaults = ControlSettings::default();
        controls.mouse_sensitivity = bounded(
            controls.mouse_sensitivity,
            0.00001,
            0.1,
            defaults.mouse_sensitivity,
        );
        controls.pitch_limit = bounded(
            controls.pitch_limit,
            0.0,
            defaults.pitch_limit,
            defaults.pitch_limit,
        );
    }
}

fn bounded(value: f32, min: f32, max: f32, fallback: f32) -> f32 {
    if value.is_nan() {
        fallback
    } else {
        value.clamp(min, max)
    }
}

pub struct SettingsPlugin;

impl Plugin for SettingsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Settings>();
    }
}

/// 描画設定を適用する。ライトのベイクと動的解像度は将来ここに追加する。
pub struct GraphicsApplyPlugin;

impl Plugin for GraphicsApplyPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, apply_camera_graphics.after(spawn_camera))
            .add_systems(
                PostUpdate,
                resize_scene_images
                    .after(crate::ClientSet::Present)
                    .before(bevy::camera::CameraUpdateSystems),
            )
            .add_systems(
                Update,
                (apply_window, apply_shadows).run_if(resource_changed::<Settings>),
            )
            .add_systems(Last, limit_frame_rate);
    }
}

fn apply_window(settings: Res<Settings>, mut window: Single<&mut Window, With<PrimaryWindow>>) {
    let graphics = &settings.graphics;
    if window.present_mode != graphics.present_mode() {
        window.present_mode = graphics.present_mode();
    }
    if window.mode != graphics.window_mode() {
        window.mode = graphics.window_mode();
    }
}

fn apply_shadows(
    mut commands: Commands,
    settings: Res<Settings>,
    sun: Single<(Entity, &mut DirectionalLight)>,
    mut previous: Local<Option<(ShadowQuality, f32)>>,
) {
    let graphics = &settings.graphics;
    let current = (graphics.shadow_quality, graphics.view_distance);
    if *previous == Some(current) {
        return;
    }
    *previous = Some(current);
    let (entity, mut light) = sun.into_inner();
    let (size, num_cascades, max_distance) = match graphics.shadow_quality {
        ShadowQuality::Off => (0, 0, 0.0),
        ShadowQuality::Low => (1024, 1, 24.0),
        ShadowQuality::High => (2048, 4, 72.0),
    };
    let maximum_distance = graphics.view_distance.min(max_distance);
    light.shadow_maps_enabled = num_cascades > 0;
    if light.shadow_maps_enabled {
        commands.insert_resource(DirectionalLightShadowMap { size });
        commands.entity(entity).insert(
            CascadeShadowConfigBuilder {
                num_cascades,
                maximum_distance,
                first_cascade_far_bound: maximum_distance.min(32.0) * 0.25,
                ..default()
            }
            .build(),
        );
    }
    info!(
        "Graphics: preset={:?}, shadows={:?} (size={size}, cascades={num_cascades}, distance={maximum_distance} m), view_distance={} m, resolution_scale={}, fps_limit={}, vsync={}, fov={} deg, window={}x{}, fullscreen={}",
        graphics.preset,
        graphics.shadow_quality,
        graphics.view_distance,
        graphics.resolution_scale,
        graphics.fps_limit,
        graphics.vsync,
        graphics.fov_degrees,
        graphics.window_width,
        graphics.window_height,
        graphics.fullscreen,
    );
}

fn apply_camera_graphics(
    mut commands: Commands,
    settings: Res<Settings>,
    window: Single<&Window, With<PrimaryWindow>>,
    camera: Single<(Entity, &mut Camera, &mut Projection), With<PlayerCamera>>,
    mut images: ResMut<Assets<Image>>,
) {
    let (entity, mut camera, mut projection) = camera.into_inner();
    let graphics = &settings.graphics;
    if let Projection::Perspective(perspective) = &mut *projection {
        perspective.far = graphics.view_distance;
    }
    camera.order = -2;
    let size = scene_image_size(&window, graphics.resolution_scale);
    let target = scene_target(&mut commands, &mut images, size);
    commands.entity(entity).insert(target);
    // このカメラは描画済みの画面と UI の合成だけに使う。
    commands.spawn((Camera2d, IsDefaultUiCamera, Msaa::Off));
}

#[derive(Component)]
struct ScenePanel(Entity);

/// 視点ごとに独立した画像を持ち、輪郭処理や空の描画もその範囲だけで完結させる。
pub(crate) fn scene_target(
    commands: &mut Commands,
    images: &mut Assets<Image>,
    size: UVec2,
) -> impl Bundle + use<> {
    let mut image = Image::new_target_texture(size.x, size.y, TextureFormat::Rgba8UnormSrgb, None);
    image.copy_on_resize = false;
    let image = images.add(image);
    let panel = commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                display: Display::None,
                height: percent(100),
                ..default()
            },
            ImageNode::new(image.clone()),
            GlobalZIndex(-1),
        ))
        .id();
    (RenderTarget::Image(image.into()), ScenePanel(panel))
}

fn scene_image_size(window: &Window, scale: f32) -> UVec2 {
    (window.resolution.physical_size().as_vec2() * scale)
        .round()
        .as_uvec2()
        .max(UVec2::ONE)
}

fn resize_scene_images(
    settings: Res<Settings>,
    window: Single<&Window, With<PrimaryWindow>>,
    mut views: Query<(&ScenePanel, &Camera, &mut Projection, Has<PlayerCamera>)>,
    mut panels: Query<(&mut Node, &ImageNode)>,
    mut images: ResMut<Assets<Image>>,
) {
    let full = scene_image_size(&window, settings.graphics.resolution_scale);
    let split = views
        .iter()
        .any(|(_, camera, _, main)| !main && camera.is_active);
    let playing = views
        .iter()
        .any(|(_, camera, _, main)| main && camera.is_active);
    let sizes = if split {
        // 奇数幅の残りの1ピクセルを右側へ。最小化の途中でも幅 0 は作らない。
        [
            full.with_x((full.x / 2).max(1)),
            full.with_x(full.x.div_ceil(2)),
        ]
    } else {
        // 1人用に戻ったら、2人目の使わない大きな画像を解放する。
        [full, UVec2::ONE]
    };
    for (panel, camera, mut projection, main) in &mut views {
        let Ok((mut node, target)) = panels.get_mut(panel.0) else {
            continue;
        };
        let display = if camera.is_active {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != display {
            node.display = display;
        }
        if !playing || window.physical_width() == 0 || window.physical_height() == 0 {
            continue;
        }
        let left = if main { percent(0) } else { percent(50) };
        let width = if split { percent(50) } else { percent(100) };
        if node.width != width || node.left != left {
            node.width = width;
            node.left = left;
        }
        let size = sizes[usize::from(!main)];
        if images
            .get(&target.image)
            .is_some_and(|image| image.size() != size)
            && let Some(mut image) = images.get_mut(&target.image)
        {
            image.resize(Extent3d {
                width: size.x,
                height: size.y,
                depth_or_array_layers: 1,
            });
            // 画像の変更イベントを待たず、同じフレームで射影も更新する。
            projection.set_changed();
        }
    }
}

fn frame_wait(fps_limit: u32, elapsed: Duration) -> Duration {
    if fps_limit == 0 {
        return Duration::ZERO;
    }
    Duration::from_secs_f64(1.0 / f64::from(fps_limit)).saturating_sub(elapsed)
}

fn limit_frame_rate(settings: Res<Settings>, mut previous: Local<Option<Instant>>) {
    let fps_limit = settings.graphics.fps_limit;
    if fps_limit == 0 {
        return;
    }

    const SPIN_TIME: Duration = Duration::from_millis(1);
    let now = Instant::now();
    if let Some(previous) = *previous {
        let wait = frame_wait(fps_limit, now.duration_since(previous));
        let deadline = now + wait;
        if wait > SPIN_TIME {
            thread::sleep(wait - SPIN_TIME);
        }
        while Instant::now() < deadline {
            hint::spin_loop();
        }
    }
    *previous = Some(Instant::now());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cpu_level_survives_restart_and_respects_temporary_overrides() {
        let dir = tempfile::tempdir().unwrap();
        let config = dir.path().join("range.ron");
        let path = config.to_str().unwrap();
        let cli = Cli::parse_from(["game", "--config", path]);
        let prefs = cli.preferences();
        assert_eq!(cli.load_settings().cpu_level, CpuLevel::Normal);
        fs::write(&config, "(cpu_level: Hard)").unwrap();
        let before = cli.load_settings();
        assert_eq!(before.cpu_level, CpuLevel::Hard);
        let mut after = before.clone();
        after.cpu_level = before.cpu_level.next();
        prefs.save_changes(&before, &after).unwrap();
        assert_eq!(cli.load_settings().cpu_level, CpuLevel::Easy);
        let temporary = Cli::parse_from(["game", "--config", path, "--cpu-level", "normal"]);
        let before = temporary.load_settings();
        assert_eq!(before.cpu_level, CpuLevel::Normal);
        let mut after = before.clone();
        after.audio.volume = 10;
        prefs.save_changes(&before, &after).unwrap();
        assert_eq!(cli.load_settings().cpu_level, CpuLevel::Easy);
        assert_eq!(cli.load_settings().audio.volume, 10);
    }

    #[test]
    fn volume_change_keeps_saved_choices_and_does_not_persist_cli_overrides() {
        let dir = tempfile::tempdir().unwrap();
        let config = dir.path().join("range.ron");
        fs::write(&config, "(graphics: (fov_degrees: 85.0, fps_limit: 90))").unwrap();
        let path = config.to_str().unwrap();
        let normal = Cli::parse_from(["game", "--config", path]);
        let prefs = normal.preferences();
        prefs
            .save(&Choices {
                fov: Some(95.0),
                ..default()
            })
            .unwrap();
        let temporary = Cli::parse_from([
            "game",
            "--config",
            path,
            "--fov",
            "110",
            "--preset",
            "low",
            "--sensitivity",
            "0.006",
            "--invert-y",
        ]);
        let before = temporary.load_settings();
        assert_eq!(before.graphics.fov_degrees, 110.0);
        assert_eq!(before.graphics.fps_limit, 60);
        assert!(before.controls.invert_y);
        let mut after = before.clone();
        after.audio.volume = 30;
        prefs.save_changes(&before, &after).unwrap();
        let next = normal.load_settings();
        assert_eq!(next.graphics.fov_degrees, 95.0);
        assert_eq!(next.graphics.fps_limit, 90);
        assert_eq!(next.audio.volume, 30);
        assert_eq!(next.controls, ControlSettings::default());
        fs::write(&config, "(graphics: (fps_limit: 75))").unwrap();
        assert_eq!(normal.load_settings().graphics.fps_limit, 75);
    }

    #[test]
    fn video_and_binding_changes_survive_restart_but_cli_still_wins() {
        let dir = tempfile::tempdir().unwrap();
        let config = dir.path().join("desktop.ron");
        let path = config.to_str().unwrap();
        fs::write(&config, r#"(controls: (bindings: {Jump: "F"}))"#).unwrap();
        let normal = Cli::parse_from(["game", "--config", path]);
        let prefs = normal.preferences();
        let before = normal.load_settings();
        assert_eq!(before.controls.bindings.key(Control::Jump), KeyCode::KeyF);
        let mut after = before.clone();
        after.graphics.vsync = false;
        after.graphics.fullscreen = true;
        after.graphics.shadow_quality = ShadowQuality::High;
        after.controls.bindings.assign(Control::Jump, KeyCode::KeyR);
        prefs.save_changes(&before, &after).unwrap();
        assert_eq!(normal.load_settings(), after);
        let cli = Cli::parse_from([
            "game",
            "--config",
            path,
            "--vsync",
            "true",
            "--fullscreen=false",
            "--preset",
            "low",
        ]);
        let current = cli.load_settings();
        assert!(current.graphics.vsync);
        assert!(!current.graphics.fullscreen);
        assert_eq!(current.graphics.shadow_quality, ShadowQuality::Off);
        let mut next = current.clone();
        next.audio.volume = 10;
        prefs.save_changes(&current, &next).unwrap();
        after.audio.volume = 10;
        assert_eq!(normal.load_settings(), after);
    }

    #[test]
    fn changing_display_options_updates_the_window_and_light() {
        let mut app = App::new();
        app.init_resource::<Settings>()
            .add_systems(Update, (apply_window, apply_shadows));
        let screen = app
            .world_mut()
            .spawn((Window::default(), PrimaryWindow))
            .id();
        let sun = app.world_mut().spawn(DirectionalLight::default()).id();
        app.update();
        let mut settings = app.world_mut().resource_mut::<Settings>();
        settings.graphics.vsync = false;
        settings.graphics.fullscreen = true;
        settings.graphics.shadow_quality = ShadowQuality::Off;
        app.update();
        let window = app.world().get::<Window>(screen).unwrap();
        assert_eq!(window.present_mode, PresentMode::AutoNoVsync);
        assert!(matches!(window.mode, WindowMode::BorderlessFullscreen(_)));
        assert!(
            !app.world()
                .get::<DirectionalLight>(sun)
                .unwrap()
                .shadow_maps_enabled
        );
        app.world_mut()
            .resource_mut::<Settings>()
            .graphics
            .shadow_quality = ShadowQuality::High;
        app.update();
        assert!(
            app.world()
                .get::<DirectionalLight>(sun)
                .unwrap()
                .shadow_maps_enabled
        );
        assert_eq!(
            app.world().resource::<DirectionalLightShadowMap>().size,
            2048
        );
    }

    #[test]
    fn a_save_does_not_overwrite_an_unreadable_or_newer_preferences_file() {
        let dir = tempfile::tempdir().unwrap();
        let prefs = Preferences(dir.path().join("range.local.ron"));
        let before = Settings::default();
        let mut after = before.clone();
        after.controls.invert_y = true;
        for invalid in ["(", "(future_option: true)"] {
            fs::write(&prefs.0, invalid).unwrap();
            assert!(prefs.save_changes(&before, &after).is_err());
            assert_eq!(fs::read_to_string(&prefs.0).unwrap(), invalid);
        }
    }

    #[test]
    fn interrupted_save_preserves_previous_file_and_cleans_up() {
        let dir = tempfile::tempdir().unwrap();
        let prefs = Preferences(dir.path().join("game.local.ron"));
        let mut choices = Choices {
            volume: Some(80),
            ..default()
        };
        prefs.save(&choices).unwrap();
        let previous = fs::read(&prefs.0).unwrap();
        let result = prefs.replace(|file| {
            file.write_all(b"(volume:")?;
            Err(io::Error::other("書き込み中断"))
        });
        assert!(result.is_err());
        assert_eq!(fs::read(&prefs.0).unwrap(), previous);
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
        choices.volume = Some(0);
        prefs.save(&choices).unwrap();
        let saved: Choices = ron::from_str(&fs::read_to_string(&prefs.0).unwrap()).unwrap();
        assert_eq!(saved.volume, Some(0));
    }

    #[test]
    fn failed_replace_removes_temporary_file() {
        let dir = tempfile::tempdir().unwrap();
        let prefs = Preferences(dir.path().join("occupied"));
        fs::create_dir(&prefs.0).unwrap();
        assert!(prefs.save(&Choices::default()).is_err());
        assert!(prefs.0.is_dir());
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn fullscreen_hud_keeps_a_separate_scene_target_even_at_native_resolution() {
        for scale in [0.6, 1.0] {
            let mut settings = Settings::default();
            settings.graphics.resolution_scale = scale;
            let window = Window::default();
            let size = scene_image_size(&window, scale);
            let mut app = App::new();
            app.insert_resource(settings)
                .init_resource::<Assets<Image>>()
                .add_systems(Startup, (spawn_camera, apply_camera_graphics).chain());
            app.world_mut().spawn((window, PrimaryWindow));
            app.update();
            let world = app.world_mut();
            let mut targets = world.query_filtered::<&RenderTarget, With<PlayerCamera>>();
            let RenderTarget::Image(scene) = targets.single(world).unwrap() else {
                panic!("HUD と対戦カメラの描画先が重なっている");
            };
            assert_eq!(
                world
                    .resource::<Assets<Image>>()
                    .get(&scene.handle)
                    .unwrap()
                    .size(),
                size
            );
            assert!(matches!(
                world
                    .query_filtered::<&RenderTarget, With<IsDefaultUiCamera>>()
                    .single(world)
                    .unwrap(),
                RenderTarget::Window(_)
            ));
        }
    }

    #[test]
    fn split_views_are_independent_and_fit_odd_sized_windows() {
        let mut app = App::new();
        let mut settings = Settings::default();
        settings.graphics.resolution_scale = 1.;
        app.insert_resource(settings)
            .init_resource::<Assets<Image>>()
            .add_systems(Startup, (spawn_camera, apply_camera_graphics).chain())
            .add_systems(
                PostStartup,
                |mut commands: Commands, mut images: ResMut<Assets<Image>>| {
                    let target = scene_target(&mut commands, &mut images, UVec2::ONE);
                    commands.spawn((Camera3d::default(), target));
                },
            )
            .add_systems(Update, resize_scene_images);
        let window = Window {
            resolution: WindowResolution::new(961, 540),
            ..default()
        };
        app.world_mut().spawn((window, PrimaryWindow));
        app.update();
        let world = app.world_mut();
        let second = world
            .query_filtered::<Entity, (With<ScenePanel>, Without<PlayerCamera>)>()
            .single(world)
            .unwrap();
        for split in [true, false, true] {
            app.world_mut().get_mut::<Camera>(second).unwrap().is_active = split;
            app.update();
            let world = app.world_mut();
            let mut views = world.query::<(&ScenePanel, &RenderTarget, Has<PlayerCamera>)>();
            let images = world.resource::<Assets<Image>>();
            let mut seen = Vec::new();
            for (panel, target, main) in views.iter(world) {
                let RenderTarget::Image(target) = target else {
                    panic!()
                };
                assert_eq!(
                    world.get::<ImageNode>(panel.0).unwrap().image,
                    target.handle
                );
                let expected = match (main, split) {
                    (true, false) => UVec2::new(961, 540),
                    (true, true) => UVec2::new(480, 540),
                    (false, true) => UVec2::new(481, 540),
                    (false, false) => UVec2::ONE,
                };
                assert_eq!(images.get(&target.handle).unwrap().size(), expected);
                let panel = world.get::<Node>(panel.0).unwrap();
                assert_eq!(panel.display != Display::None, main || split);
                assert_eq!(panel.left, if main { percent(0) } else { percent(50) });
                assert_eq!(panel.width, if split { percent(50) } else { percent(100) });
                seen.push(target.handle.id());
            }
            assert_eq!(seen.len(), 2);
            assert_ne!(seen[0], seen[1]);
        }
    }

    #[test]
    fn calculates_wait_from_frame_interval() {
        let ms = Duration::from_millis;
        assert_eq!(frame_wait(0, ms(1)), Duration::ZERO);
        assert_eq!(frame_wait(100, ms(3)), ms(7));
        assert_eq!(frame_wait(100, ms(10)), Duration::ZERO);
        assert_eq!(frame_wait(100, ms(20)), Duration::ZERO);
        assert_eq!(
            frame_wait(60, Duration::ZERO),
            Duration::from_nanos(16_666_667)
        );
    }

    #[test]
    fn readme_ron_example_loads() {
        let (_, example) = include_str!("../README.md").split_once("```ron").unwrap();
        let (example, _) = example.split_once("```").unwrap();
        let cli = Cli::parse_from(["edge-strike"]);
        let settings = compose_settings(Some(example), &cli).unwrap();
        assert_eq!(settings.graphics.preset, QualityPreset::Medium);
        assert_eq!(settings.graphics.fps_limit, 90);
        assert!(!settings.graphics.vsync);
        assert_eq!(settings.controls.mouse_sensitivity, 0.003);
        assert!(!settings.debug.show_collision);

        let cli = Cli::parse_from(["edge-strike", "--debug-collision"]);
        assert!(
            compose_settings(Some(example), &cli)
                .unwrap()
                .debug
                .show_collision
        );
    }

    #[test]
    fn combines_file_and_cli_over_defaults() {
        let contents = "(graphics: (preset: Low, fov_degrees: 95.0, vsync: false), \
                         controls: (mouse_sensitivity: 0.005))";
        let cli = Cli::parse_from(["edge-strike"]);
        assert_eq!(compose_settings(None, &cli).unwrap(), Settings::default());

        let settings = compose_settings(Some(contents), &cli).unwrap();
        assert_eq!(settings.graphics.resolution_scale, 0.6);
        assert_eq!(settings.graphics.fps_limit, 60);
        assert_eq!(settings.graphics.fov_degrees, 95.0);
        assert!(!settings.graphics.vsync);

        let cli = Cli::parse_from([
            "edge-strike",
            "--preset",
            "high",
            "--resolution-scale",
            "0.9",
            "--fov",
            "90",
            "--vsync",
            "true",
            "--invert-y",
            "--fullscreen",
        ]);
        let settings = compose_settings(Some(contents), &cli).unwrap();
        assert_eq!(settings.graphics.preset, QualityPreset::High);
        assert_eq!(settings.graphics.shadow_quality, ShadowQuality::High);
        assert_eq!(settings.graphics.fps_limit, 0);
        assert_eq!(settings.graphics.resolution_scale, 0.9);
        assert_eq!(settings.graphics.fov_degrees, 90.0);
        assert!(settings.graphics.vsync);
        assert!(settings.graphics.fullscreen);
        assert_eq!(settings.controls.mouse_sensitivity, 0.005);
        assert!(settings.controls.invert_y);
    }

    #[test]
    fn clamps_values_and_recovers_from_nan() {
        let contents = "(graphics: (resolution_scale: 0.1, fov_degrees: 190.0, window_width: 0), \
              controls: (mouse_sensitivity: NaN, pitch_limit: 10.0))";
        let cli = Cli::parse_from(["edge-strike", "--fps-limit", "2000"]);
        let settings = compose_settings(Some(contents), &cli).unwrap();
        assert_eq!(settings.graphics.resolution_scale, 0.5);
        assert_eq!(settings.graphics.fov_degrees, 120.0);
        assert_eq!(settings.graphics.window_width, 320);
        assert_eq!(settings.graphics.fps_limit, 1000);
        assert_eq!(settings.controls, ControlSettings::default());
        assert!(compose_settings(Some("("), &cli).is_err());
    }
}
