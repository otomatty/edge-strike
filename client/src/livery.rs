//! 一人称と対戦相手の Kite の外装。読み込み時に一度だけ投影し、元のシーン階層は保つ。
mod badge;

use crate::{
    map::{self, ViewModel, surface_material},
    settings::{QualityPreset, Settings},
};
use bevy::{
    gltf::GltfMaterialName, light::NotShadowCaster, mesh::VertexAttributeValues, prelude::*,
    world_serialization::WorldInstanceReady,
};

pub(super) struct LiveryPlugin;

impl Plugin for LiveryPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(PreStartup, prepare)
            .add_systems(PostStartup, badge::attach.after(map::harbor))
            .add_observer(finish);
    }
}

#[derive(Resource)]
struct Finish {
    shell: Handle<StandardMaterial>,
    trim: Handle<StandardMaterial>,
    enamel: Handle<StandardMaterial>,
}

const MAPS: [&str; 3] = [
    "textures/kite/color.ktx2",
    "textures/kite/normal.ktx2",
    "textures/kite/orm.ktx2",
];

const HIGH_MAPS: [&str; 3] = [
    "textures/kite/color_high.ktx2",
    "textures/kite/normal_high.ktx2",
    "textures/kite/orm_high.ktx2",
];

fn paint(assets: &AssetServer, preset: QualityPreset) -> StandardMaterial {
    let high = preset == QualityPreset::High;
    let mut material = surface_material(assets, preset, if high { HIGH_MAPS } else { MAPS });
    // 同じ色の画像を弱い補助光としても使い、日陰でも銘板を読めるようにする。
    material.emissive_texture = material.base_color_texture.clone();
    material.emissive = LinearRgba::rgb(0.118, 0.146, 0.162);
    // 車体塗装のような二重のハイライトは高画質でだけ計算する。
    if high {
        material.clearcoat = 0.33;
        material.clearcoat_perceptual_roughness = 0.24;
    }
    material
}

fn prepare(
    mut commands: Commands,
    mut materials: ResMut<Assets<StandardMaterial>>,
    assets: Res<AssetServer>,
    settings: Res<Settings>,
) {
    let shell = paint(&assets, settings.graphics.preset);
    // 紋章の色は頂点属性で指定する。共用の白い研磨面が発光しないようにする。
    let trim = StandardMaterial {
        emissive_texture: None,
        emissive: LinearRgba::BLACK,
        clearcoat: 0.,
        ..shell.clone()
    };
    commands.insert_resource(Finish {
        trim: materials.add(trim),
        shell: materials.add(shell),
        enamel: materials.add(StandardMaterial {
            base_color: Color::srgb_u8(255, 138, 48),
            emissive: LinearRgba::rgb(0.86, 0.18, 0.018),
            metallic: 0.28,
            perceptual_roughness: 0.32,
            ..default()
        }),
    });
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Panel {
    Body,
    Trim,
    Weave,
}

// tools/weapons/kite_finish.py の上半分は側面と布地。下半分には上面と濃色部の帯を収める。
// 後端の見切れる部分だけ縮めて、長い面でも途中から文字を繰り返さない。
fn coords(p: Vec3, n: Vec3, panel: Panel) -> [f32; 2] {
    let a = n.abs();
    let span = 0.64;
    let u = 0.54 + p.z.min(0.06) + (p.z - 0.06).max(0.) * 0.14;
    let (u, v) = if panel == Panel::Weave {
        let (s, t) = if a.y >= a.x.max(a.z) {
            (u, p.x)
        } else if a.x > a.z {
            (u, p.y)
        } else {
            (0.36 + p.x, p.y)
        };
        (s, (0.24 - t * 0.29).clamp(0.188, 0.292))
    } else if a.y >= a.x.max(a.z) {
        let center = if panel == Panel::Trim { 0.366 } else { 0.48 };
        (u, center + p.x * n.y.signum())
    } else if panel == Panel::Trim {
        let u = if a.x > a.z { u } else { 0.06 + p.x };
        (u, 0.565 + (0.107 - p.y) * 0.31)
    } else if a.x > a.z {
        // 右側面では画面の右が -Z。銘板の中心を保ったまま文字を正立させ、
        // 外装の長い先端だけ縮めてアトラスの端に収める。
        let u = if n.x > 0. {
            2. * 0.403 - u + (p.z + 0.23).min(0.) * 0.6
        } else {
            u
        };
        (u, (0.116 - p.y).min(0.177))
    } else {
        (0.58 + p.x, (0.116 - p.y).min(0.177))
    };
    [
        (u / span).clamp(0.002, 0.998),
        (v / span).clamp(0.002, 0.998),
    ]
}

fn project(mesh: &mut Mesh, panel: Panel) {
    // 隣接面で UV の投影軸が違っても、元の面取りの法線を保つ。
    mesh.duplicate_vertices();
    let Some(VertexAttributeValues::Float32x3(points)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION)
    else {
        return;
    };
    let mut uv = Vec::with_capacity(points.len());
    for &face in points.as_chunks::<3>().0 {
        let [a, b, c] = face.map(Vec3::from_array);
        let n = (b - a).cross(c - a);
        uv.extend([a, b, c].map(|p| coords(p, n, panel)));
    }
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uv);
    if let Err(error) = mesh.generate_tangents() {
        warn!("Kite の外装の接線を生成できませんでした: {error}");
    }
    // 投影面ごとの UV と接線を確定してから、属性が同じ頂点だけを再び共有する。
    if let Err(error) = mesh.merge_duplicate_vertices() {
        warn!("Kite の外装の頂点をまとめられませんでした: {error}");
    }
}

fn finish(
    ready: On<WorldInstanceReady>,
    roots: Query<(&WorldAssetRoot, Has<ViewModel>)>,
    children: Query<&Children>,
    mut parts: Query<(
        &Mesh3d,
        &GltfMaterialName,
        &mut MeshMaterial3d<StandardMaterial>,
    )>,
    mut meshes: ResMut<Assets<Mesh>>,
    paint: Res<Finish>,
    mut commands: Commands,
) {
    let Ok((root, view)) = roots.get(ready.entity) else {
        return;
    };
    // 小物にも同じ名前の材質があり得るため、三人称側は Kite のモデルだけを対象にする。
    if !view
        && !root
            .0
            .path()
            .is_some_and(|p| p.path() == std::path::Path::new("weapons/ar_kite_lod1.glb"))
    {
        return;
    }
    for e in children.iter_descendants(ready.entity) {
        let Ok((mesh, name, mut material)) = parts.get_mut(e) else {
            continue;
        };
        material.0 = match name.0.as_str() {
            "alloy" | "dark" | "polymer" => {
                if let Some(mut part) = meshes.get_mut(&mesh.0)
                    && !part.contains_attribute(Mesh::ATTRIBUTE_UV_0)
                {
                    let panel = match name.0.as_str() {
                        "dark" => Panel::Trim,
                        "polymer" => Panel::Weave,
                        _ => Panel::Body,
                    };
                    project(&mut part, panel);
                }
                paint.shell.clone()
            }
            "ember" => paint.enamel.clone(),
            _ => continue,
        };
        // 一人称の外装だけ影を消す。相手の銃は手袋や地面に影を落とす。
        if view {
            commands.entity(e).insert(NotShadowCaster);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::{
        asset::RenderAssetUsages,
        image::{CompressedImageFormats, ImageSampler, ImageType},
        render::render_resource::TextureFormat,
    };
    use std::{fs, path::Path};

    #[test]
    fn only_high_loads_the_large_maps_and_adds_clearcoat() {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default()))
            .init_asset::<Image>();
        let assets = app.world().resource::<AssetServer>();
        for preset in [
            QualityPreset::Low,
            QualityPreset::Medium,
            QualityPreset::High,
        ] {
            let high = preset == QualityPreset::High;
            let maps = if high { HIGH_MAPS } else { MAPS };
            let mat = paint(assets, preset);
            assert_eq!(mat.clearcoat > 0., high);
            assert_eq!(mat.emissive_texture, mat.base_color_texture);
            assert_eq!(mat.metallic_roughness_texture, mat.occlusion_texture);
            let images = [
                mat.base_color_texture,
                mat.normal_map_texture,
                mat.occlusion_texture,
            ];
            for (i, path) in maps.iter().enumerate() {
                if i > 0 && preset == QualityPreset::Low {
                    assert!(images[i].is_none());
                } else {
                    assert_eq!(
                        images[i].as_ref().unwrap().path().unwrap().path(),
                        Path::new(path)
                    );
                }
            }
        }
    }

    #[test]
    fn maps_decode_with_complete_mips_and_correct_color_spaces() {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../assets");
        for (maps, size) in [(MAPS, 1024), (HIGH_MAPS, 2048)] {
            for (path, format) in maps.into_iter().zip([
                TextureFormat::Rgba8UnormSrgb,
                TextureFormat::Rg8Unorm,
                TextureFormat::Rgba8Unorm,
            ]) {
                let image = Image::from_buffer(
                    &fs::read(assets.join(path)).unwrap(),
                    ImageType::Extension("ktx2"),
                    CompressedImageFormats::NONE,
                    format.is_srgb(),
                    ImageSampler::linear(),
                    RenderAssetUsages::default(),
                )
                .unwrap();
                let descriptor = &image.texture_descriptor;
                assert_eq!(descriptor.format, format);
                assert_eq!(descriptor.size.width, size);
                assert_eq!(descriptor.size.height, size);
                assert_eq!(descriptor.mip_level_count, size.ilog2() + 1);
            }
        }
    }

    #[test]
    fn face_projection_preserves_the_model_and_separates_atlas_regions() {
        for panel in [Panel::Weave, Panel::Trim, Panel::Body] {
            let mut mesh = Mesh::from(Cuboid::new(0.06, 0.06, 0.28));
            let mut original = mesh.clone();
            original.duplicate_vertices();
            let positions = original.attribute(Mesh::ATTRIBUTE_POSITION).unwrap();
            let normals = original.attribute(Mesh::ATTRIBUTE_NORMAL).unwrap();
            project(&mut mesh, panel);
            assert_eq!(mesh.indices().unwrap().len(), original.count_vertices());
            assert!(mesh.count_vertices() < original.count_vertices());
            mesh.duplicate_vertices();
            assert_eq!(
                positions.as_float3(),
                mesh.attribute(Mesh::ATTRIBUTE_POSITION)
                    .unwrap()
                    .as_float3()
            );
            assert_eq!(
                normals.as_float3(),
                mesh.attribute(Mesh::ATTRIBUTE_NORMAL).unwrap().as_float3()
            );
            let Some(VertexAttributeValues::Float32x4(tangents)) =
                mesh.attribute(Mesh::ATTRIBUTE_TANGENT)
            else {
                panic!()
            };
            assert!(tangents.iter().all(|t| Vec4::from_array(*t).is_finite()));
            let Some(VertexAttributeValues::Float32x2(uv)) = mesh.attribute(Mesh::ATTRIBUTE_UV_0)
            else {
                panic!()
            };
            for (n, &[u, v]) in normals.as_float3().unwrap().iter().zip(uv) {
                assert!((0. ..1.).contains(&u));
                let range = match (panel, n[1].abs() > 0.9) {
                    (Panel::Weave, _) => 0.29..0.46,
                    (Panel::Body, false) => 0. ..0.28,
                    (Panel::Body, true) => 0.66..0.84,
                    (Panel::Trim, true) => 0.5..0.66,
                    (Panel::Trim, false) => 0.86..1.,
                };
                assert!(range.contains(&v));
            }
        }
    }

    #[test]
    fn nameplate_reads_left_to_right_on_both_sides() {
        for outward in [Vec3::X, Vec3::NEG_X] {
            let right = Vec3::Y.cross(outward);
            let center = Vec3::new(0., 0.048, -0.137);
            let at = |p| coords(p, outward, Panel::Body)[0];
            assert!(at(center - right * 0.04) < at(center + right * 0.04));
            assert!((at(center) * 0.64 - 0.403).abs() < 0.0001);
            for z in [-0.528, 0.312] {
                assert!((0.003..0.997).contains(&at(center.with_z(z))));
            }
        }
    }

    #[test]
    fn finish_keeps_rival_shadows_and_ignores_unrelated_scenes() {
        use bevy::world_serialization::WorldInstanceSpawner;
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default()))
            .init_asset::<WorldAsset>()
            .init_resource::<Assets<Mesh>>()
            .add_observer(finish);
        let mut materials = Assets::<StandardMaterial>::default();
        let shell = materials.add(StandardMaterial::default());
        app.insert_resource(Finish {
            shell: shell.clone(),
            trim: Handle::default(),
            enamel: Handle::default(),
        });
        let w = app.world_mut();
        for (path, first_person, painted) in [
            ("weapons/ar_kite_lod0.glb", true, true),
            ("weapons/ar_kite_lod1.glb", false, true),
            ("props/crate_wood_lod1.glb", false, false),
        ] {
            let scene = w
                .resource::<AssetServer>()
                .load(GltfAssetLabel::Scene(0).from_asset(path));
            let root = w.spawn(WorldAssetRoot(scene)).id();
            if first_person {
                w.entity_mut(root).insert(ViewModel);
            }
            let part = w
                .spawn((
                    Mesh3d::default(),
                    GltfMaterialName("alloy".into()),
                    MeshMaterial3d::<StandardMaterial>::default(),
                    ChildOf(root),
                ))
                .id();
            let instance_id =
                WorldInstanceSpawner::default().spawn(Handle::<WorldAsset>::default());
            w.trigger(WorldInstanceReady {
                entity: root,
                instance_id,
            });
            w.flush();
            assert_eq!(
                w.get::<MeshMaterial3d<StandardMaterial>>(part).unwrap().0 == shell,
                painted
            );
            assert_eq!(w.get::<NotShadowCaster>(part).is_some(), first_person);
        }
    }
}
