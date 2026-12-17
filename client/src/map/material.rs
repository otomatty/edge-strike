//! 港に使う材質。面の色は sRGB、法線と ORM の係数は線形値で読む。
use std::collections::HashMap;

use bevy::{
    asset::RenderAssetUsages,
    image::{ImageAddressMode, ImageLoaderSettings, ImageSampler, ImageSamplerDescriptor},
    light::Skybox,
    prelude::*,
    render::camera::MipBias,
};
use edge_shared::duel::basin::Surface;

use crate::settings::{QualityPreset, Settings};

#[derive(Resource)]
pub(crate) struct HarborMaterials {
    pub surfaces: HashMap<Surface, Handle<StandardMaterial>>,
    pub props: HashMap<&'static str, (Handle<StandardMaterial>, f32)>,
    pub marks: Handle<StandardMaterial>,
    pub chalk: Handle<StandardMaterial>,
    pub glass: Handle<StandardMaterial>,
    pub contact: Handle<StandardMaterial>,
    pub canvas: Option<Handle<Image>>,
    pub distant: Handle<StandardMaterial>,
    sky: Skybox,
    environment: EnvironmentMapLight,
    mip_bias: MipBias,
}

fn tile(assets: &AssetServer, path: &'static str, srgb: bool, samples: u16) -> Handle<Image> {
    assets
        .load_builder()
        .with_settings(move |settings: &mut ImageLoaderSettings| {
            let mut sampler = ImageSamplerDescriptor::linear();
            sampler
                .set_address_mode(ImageAddressMode::Repeat)
                .set_anisotropic_filter(samples);
            settings.sampler = ImageSampler::Descriptor(sampler);
            settings.is_srgb = srgb;
            settings.asset_usage = RenderAssetUsages::RENDER_WORLD;
        })
        .load(path)
}

fn color_samples(preset: QualityPreset) -> u16 {
    match preset {
        QualityPreset::Low => 1,
        QualityPreset::Medium => 2,
        QualityPreset::High => 4,
    }
}

pub(crate) fn material(
    assets: &AssetServer,
    preset: QualityPreset,
    paths: [&'static str; 3],
) -> StandardMaterial {
    let [color, normal, orm] = paths;
    let mut material = StandardMaterial {
        base_color_texture: Some(tile(assets, color, true, color_samples(preset))),
        perceptual_roughness: 0.72,
        ..default()
    };
    // Low では色のテクスチャだけを要求し、読み込みと GPU メモリも節約する。
    if preset != QualityPreset::Low {
        let packed = tile(assets, orm, false, 1);
        material.normal_map_texture = Some(tile(assets, normal, false, 1));
        material.occlusion_texture = Some(packed.clone());
        material.metallic_roughness_texture = Some(packed);
        material.metallic = 1.;
        material.perceptual_roughness = 1.;
    }
    material
}

pub(super) fn prepare(
    mut commands: Commands,
    settings: Res<Settings>,
    assets: Res<AssetServer>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    use Surface::*;
    let load = |paths| material(&assets, settings.graphics.preset, paths);
    let floor = load([
        "textures/harbor/quay_color.ktx2",
        "textures/harbor/quay_normal.ktx2",
        "textures/harbor/quay_orm.ktx2",
    ]);
    let wall = load([
        "textures/harbor/wall_color.ktx2",
        "textures/harbor/wall_normal.ktx2",
        "textures/harbor/wall_orm.ktx2",
    ]);
    let steel = load([
        "textures/harbor/steel_color.ktx2",
        "textures/harbor/steel_normal.ktx2",
        "textures/harbor/steel_orm.ktx2",
    ]);
    let freight = load([
        "textures/harbor/freight_color.ktx2",
        "textures/harbor/freight_normal.ktx2",
        "textures/harbor/freight_orm.ktx2",
    ]);
    let timber = load([
        "textures/harbor/timber_color.ktx2",
        "textures/harbor/timber_normal.ktx2",
        "textures/harbor/timber_orm.ktx2",
    ]);
    let canvas = load([
        "textures/harbor/canvas_color.ktx2",
        "textures/harbor/canvas_normal.ktx2",
        "textures/harbor/canvas_orm.ktx2",
    ]);
    let mut painted = |texture: &StandardMaterial, [r, g, b]: [u8; 3]| {
        materials.add(StandardMaterial {
            base_color: Color::srgb_u8(r, g, b),
            ..texture.clone()
        })
    };
    let mut surfaces = HashMap::from([
        (Floor, painted(&floor, [199, 218, 232])),
        (Seawall, painted(&wall, [213, 230, 240])),
        (Deck, painted(&steel, [60, 134, 131])),
        (Frame, painted(&steel, [65, 98, 110])),
        (Crane, painted(&steel, [255, 177, 37])),
        (Blue, painted(&steel, [43, 139, 247])),
        (Orange, painted(&steel, [255, 88, 39])),
        (Stripe, painted(&steel, [255, 210, 82])),
    ]);
    let chalk = painted(&steel, [205, 214, 201]);
    // glTF の材質名と、1タイルに対応する実寸（m）。
    let props = HashMap::from([
        ("concrete", (painted(&wall, [255, 241, 218]), 3.2)),
        ("concrete_dark", (painted(&wall, [182, 183, 180]), 3.2)),
        ("container_red", (painted(&freight, [204, 77, 45]), 2.6)),
        ("metal_dark", (painted(&steel, [84, 94, 99]), 1.2)),
        ("metal_teal", (painted(&steel, [68, 157, 153]), 1.2)),
        ("wood_panel", (painted(&timber, [255, 254, 249]), 1.0)),
        ("wood_frame", (painted(&timber, [195, 182, 169]), 1.0)),
        ("burlap", (painted(&canvas, [255, 253, 241]), 0.4)),
    ]);
    surfaces.insert(
        Light,
        materials.add(StandardMaterial {
            base_color: Color::srgb(0.57, 1., 0.97),
            emissive: LinearRgba::rgb(0.42, 1.26, 1.27),
            ..default()
        }),
    );
    let glass = materials.add(StandardMaterial {
        base_color: Color::srgb_u8(85, 127, 138),
        metallic: 0.38,
        perceptual_roughness: 0.26,
        ..default()
    });
    // 反射の最大解像度には、ぼかす前の同じ空が入っている。Low では空にも兼用する。
    let reflection = tile(&assets, "textures/harbor/reflection.ktx2", false, 1);
    let sky = Skybox {
        image: Some(if settings.graphics.preset == QualityPreset::Low {
            reflection.clone()
        } else {
            tile(&assets, "textures/harbor/sky.ktx2", true, 1)
        }),
        brightness: 1030.,
        ..default()
    };
    let environment = EnvironmentMapLight {
        diffuse_map: tile(&assets, "textures/harbor/irradiance.ktx2", false, 1),
        specular_map: reflection,
        intensity: 580.,
        ..default()
    };
    let marks = materials.add(StandardMaterial {
        base_color_texture: Some(tile(
            &assets,
            "textures/harbor/marks.ktx2",
            true,
            color_samples(settings.graphics.preset),
        )),
        // 縮小で半透明になるステンシルの細い線も残す。
        alpha_mode: AlphaMode::Mask(0.36),
        perceptual_roughness: 0.74,
        depth_bias: 2.0,
        ..default()
    });
    let contact = materials.add(StandardMaterial {
        unlit: true,
        alpha_mode: AlphaMode::Blend,
        depth_bias: 1.,
        ..default()
    });
    let distant = materials.add(StandardMaterial {
        unlit: true,
        base_color_texture: steel.base_color_texture,
        ..default()
    });
    commands.insert_resource(HarborMaterials {
        // 縮小時の輪郭処理で細い塗装がぼける分だけ補う。遠景のちらつきを避けるため上限を設ける。
        mip_bias: MipBias(settings.graphics.resolution_scale.log2().clamp(-0.38, 0.)),
        contact,
        canvas: canvas.base_color_texture,
        distant,
        surfaces,
        props,
        chalk,
        glass,
        sky,
        environment,
        marks,
    });
}

impl HarborMaterials {
    pub(crate) const HAZE: Color = Color::srgb_u8(166, 189, 198);

    pub(crate) fn atmosphere(&self) -> impl Bundle {
        let fog = DistanceFog {
            color: Self::HAZE,
            falloff: FogFalloff::Linear {
                start: 22.,
                end: 88.,
            },
            ..default()
        };
        (
            fog,
            self.sky.clone(),
            self.environment.clone(),
            self.mip_bias.clone(),
        )
    }
}

/// どの画質でも地区ごとの霧は同じ。画面分割の視点も含め、対戦と練習の間で描画距離を戻す。
pub(super) fn adjust_views(
    round: Option<Res<crate::round::Round>>,
    settings: Res<Settings>,
    mut previous: Local<Option<(super::Layout, f32)>>,
    mut cameras: Query<(&mut DistanceFog, &mut Projection)>,
    mut sun: Query<&mut DirectionalLight>,
) {
    use super::{Arena, Layout};
    let layout = Layout::active(round.as_deref());
    let far = layout.view_distance(settings.graphics.view_distance);
    let updated = previous.replace((layout, far)) != Some((layout, far));
    // 光源の方向と空の太陽は常に一致させ、沿岸の時間帯は光の色で分ける。
    let (haze, daylight, start, end) = match layout {
        Layout::Duel(Arena::Market) => ([213, 201, 177], [255, 221, 182], 34., 129.),
        Layout::Duel(Arena::Grove) => ([178, 206, 202], [255, 248, 218], 39., 150.),
        Layout::Duel(Arena::Plant) => ([151, 184, 202], [239, 244, 255], 45., 182.),
        _ => ([166, 189, 198], [255, 238, 212], 22., 88.),
    };
    if updated {
        let [r, g, b] = daylight;
        for mut light in &mut sun {
            light.color = Color::srgb_u8(r, g, b);
        }
    }
    for (mut fog, mut projection) in &mut cameras {
        if updated || fog.is_added() {
            let [r, g, b] = haze;
            fog.color = Color::srgb_u8(r, g, b);
            if let Projection::Perspective(view) = &mut *projection {
                view.far = far;
            }
            fog.falloff = FogFalloff::Linear { start, end };
        }
    }
}

#[cfg(test)]
mod tests {
    use std::{fs, path::Path};

    use super::*;
    use bevy::image::{CompressedImageFormats, ImageType};

    #[test]
    fn low_skips_data_maps_and_higher_presets_share_one_packed_map() {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default()))
            .init_asset::<Image>();
        let server = app.world().resource::<AssetServer>();
        let paths = [
            "textures/harbor/steel_color.ktx2",
            "textures/harbor/steel_normal.ktx2",
            "textures/harbor/steel_orm.ktx2",
        ];
        let low = material(server, QualityPreset::Low, paths);
        assert!(low.base_color_texture.is_some());
        assert!(low.normal_map_texture.is_none());
        assert!(low.occlusion_texture.is_none());
        assert!(low.metallic_roughness_texture.is_none());
        for preset in [QualityPreset::Medium, QualityPreset::High] {
            let pbr = material(server, preset, paths);
            assert!(pbr.normal_map_texture.is_some());
            assert!(pbr.occlusion_texture.is_some());
            assert_eq!(pbr.occlusion_texture, pbr.metallic_roughness_texture);
            assert_ne!(pbr.normal_map_texture, pbr.metallic_roughness_texture);
        }
    }

    #[test]
    fn maps_decode_in_bevy_with_complete_mip_chains() {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../assets/textures/harbor");
        let mut sizes = HashMap::new();
        let mut full_bytes = 0;
        let mut low_bytes = 0;
        for entry in fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_none_or(|ext| ext != "ktx2") {
                continue;
            }
            let stem = path.file_stem().unwrap().to_str().unwrap();
            let srgb = matches!(stem, "sky" | "marks") || stem.ends_with("_color");
            let image = Image::from_buffer(
                &fs::read(&path).unwrap(),
                ImageType::Extension("ktx2"),
                CompressedImageFormats::NONE,
                srgb,
                ImageSampler::linear(),
                RenderAssetUsages::default(),
            )
            .unwrap_or_else(|error| panic!("{stem}: {error}"));
            let descriptor = &image.texture_descriptor;
            let faces = if matches!(stem, "sky" | "irradiance" | "reflection") {
                6
            } else {
                1
            };
            let size = descriptor.size.width;
            sizes.insert(stem.to_owned(), size);
            assert!(size.is_power_of_two());
            assert_eq!(descriptor.size.height, size);
            assert_eq!(descriptor.size.depth_or_array_layers, faces);
            assert_eq!(descriptor.format.is_srgb(), srgb);
            assert_eq!(descriptor.mip_level_count, size.ilog2() + 1);
            use bevy::render::render_resource::TextureFormat;
            let xy = stem.ends_with("_normal");
            let stride = if xy {
                assert_eq!(descriptor.format, TextureFormat::Rg8Unorm, "{stem}");
                2
            } else {
                let format = if srgb {
                    TextureFormat::Rgba8UnormSrgb
                } else {
                    TextureFormat::Rgba8Unorm
                };
                assert_eq!(descriptor.format, format, "{stem}");
                4
            };
            let bytes: u32 = (0..descriptor.mip_level_count)
                .map(|i| (size >> i).pow(2) * faces * stride)
                .sum();
            let pixels = image.data.as_ref().unwrap();
            assert_eq!(pixels.len(), bytes as usize, "{stem}");
            full_bytes += bytes;
            if stem.ends_with("_color") || matches!(stem, "marks" | "reflection" | "irradiance") {
                low_bytes += bytes;
            }
            // Bevy は RG なら粗さと金属度、RGBA なら遮蔽・粗さ・金属度の並びで読む。
            if matches!(stem, "quay_orm" | "wall_orm" | "canvas_orm") {
                let (orm, remainder) = pixels.as_chunks::<4>();
                assert!(remainder.is_empty());
                assert!(orm.iter().all(|p| p[2] == 0 && p[3] == 255), "{stem}");
                assert!(orm.iter().any(|p| p[0] != p[1]), "{stem}");
            }
            if xy {
                // シェーダーで復元する法線の Z が全ミップ段で実数になること。
                assert!(
                    pixels.as_chunks::<2>().0.iter().all(|p| {
                        let x = i32::from(p[0]) * 2 - 255;
                        let y = i32::from(p[1]) * 2 - 255;
                        x * x + y * y <= 255 * 255
                    }),
                    "{stem}"
                );
            }
        }
        for surface in ["quay", "wall", "steel", "freight", "timber", "canvas"] {
            let color = sizes[&format!("{surface}_color")];
            assert_eq!(sizes[&format!("{surface}_normal")], color);
            assert_eq!(sizes[&format!("{surface}_orm")], color);
        }
        for name in ["sky", "irradiance", "reflection", "marks", "leaf_color"] {
            assert!(sizes.contains_key(name));
        }
        // ドライバー固有のアラインメントを除く、全ミップ段の画素データ量。
        assert!(full_bytes < 53 * 1024 * 1024);
        assert!(low_bytes < 23 * 1024 * 1024);
    }
}
