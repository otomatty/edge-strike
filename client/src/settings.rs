//! 既定値、RON、起動時の引数を合成する。

use std::{fs, io, path::PathBuf};

use bevy::{
    asset::AssetPlugin,
    prelude::*,
    window::{MonitorSelection, PresentMode, WindowMode, WindowResolution},
};
use clap::{Args, Parser, ValueEnum};
use ron::{Options, error::SpannedError, extensions::Extensions};
use serde::{Deserialize, Serialize};

#[derive(Resource, Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Settings {
    pub graphics: GraphicsSettings,
    pub controls: ControlSettings,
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

    pub fn window(&self) -> Window {
        Window {
            title: "edge-strike".into(),
            resolution: WindowResolution::new(self.window_width, self.window_height),
            present_mode: if self.vsync {
                PresentMode::AutoVsync
            } else {
                PresentMode::AutoNoVsync
            },
            mode: if self.fullscreen {
                WindowMode::BorderlessFullscreen(MonitorSelection::Current)
            } else {
                WindowMode::Windowed
            },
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
}

impl Default for ControlSettings {
    fn default() -> Self {
        Self {
            mouse_sensitivity: 0.0022,
            invert_y: false,
            pitch_limit: 89.0_f32.to_radians(),
        }
    }
}

#[derive(Parser, Debug)]
#[command(name = "edge-strike")]
pub struct Cli {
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
}

impl ControlOverrides {
    fn apply(&self, controls: &mut ControlSettings) {
        controls.mouse_sensitivity = self.mouse_sensitivity.unwrap_or(controls.mouse_sensitivity);
        controls.invert_y = self.invert_y.unwrap_or(controls.invert_y);
        controls.pitch_limit = self.pitch_limit.unwrap_or(controls.pitch_limit);
    }
}

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct FileSettings {
    graphics: GraphicsOverrides,
    controls: ControlOverrides,
}

impl Cli {
    pub fn load_settings(&self) -> Settings {
        match fs::read_to_string(&self.config) {
            Ok(contents) => match compose_settings(Some(&contents), self) {
                Ok(settings) => return settings,
                Err(error) => eprintln!("Warning: {}: {error}", self.config.display()),
            },
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => eprintln!("Warning: {}: {error}", self.config.display()),
        }
        merge_settings(FileSettings::default(), self)
    }

    pub fn asset_plugin(&self) -> io::Result<AssetPlugin> {
        // 読み込みの基準ディレクトリを絶対パスで指定する。
        // Bevy の範囲制限は、ここで指定したルートからの読み込みに掛かる。
        let path = match &self.assets {
            Some(path) => std::path::absolute(path)?,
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
    let file = match contents {
        Some(contents) => Options::default()
            .with_default_extension(Extensions::IMPLICIT_SOME)
            .from_str(contents)?,
        None => FileSettings::default(),
    };
    Ok(merge_settings(file, cli))
}

fn merge_settings(file: FileSettings, cli: &Cli) -> Settings {
    let mut settings = Settings::default();
    file.graphics.apply(&mut settings.graphics);
    file.controls.apply(&mut settings.controls);
    cli.graphics.apply(&mut settings.graphics);
    ControlOverrides {
        mouse_sensitivity: cli.sensitivity,
        invert_y: cli.invert_y,
        ..default()
    }
    .apply(&mut settings.controls);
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

/// 解像度倍率、影、描画距離、フレームレート上限を描画側に反映する場所。
pub struct GraphicsApplyPlugin;

impl Plugin for GraphicsApplyPlugin {
    fn build(&self, _app: &mut App) {}
}

#[cfg(test)]
mod tests {
    use super::*;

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
