//! 一人称の Kite 専用の外装。読み込み時に一度だけ投影し、元のシーン階層は保つ。
mod badge;

use crate::{
    map::{self, ViewModel, surface_material},
    settings::Settings,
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
    enamel: Handle<StandardMaterial>,
    trim: Handle<StandardMaterial>,
    matte: Handle<StandardMaterial>,
}

const MAPS: [&str; 3] = [
    "textures/kite/color.ktx2",
    "textures/kite/normal.ktx2",
    "textures/kite/orm.ktx2",
];

fn prepare(
    mut commands: Commands,
    mut materials: ResMut<Assets<StandardMaterial>>,
    assets: Res<AssetServer>,
    settings: Res<Settings>,
) {
    let shell = surface_material(&assets, settings.graphics.preset, MAPS);
    commands.insert_resource(Finish {
        shell: materials.add(shell),
        enamel: materials.add(StandardMaterial {
            base_color: Color::srgb_u8(255, 138, 48),
            emissive: LinearRgba::rgb(0.86, 0.18, 0.018),
            metallic: 0.28,
            perceptual_roughness: 0.32,
            ..default()
        }),
        trim: materials.add(StandardMaterial {
            metallic: 0.53,
            perceptual_roughness: 0.36,
            ..default()
        }),
        matte: materials.add(StandardMaterial {
            base_color: Color::srgb_u8(41, 57, 72),
            perceptual_roughness: 0.68,
            ..default()
        }),
    });
}

// tools/weapons/kite_finish.py の上半分は側面。下半分には上面と濃色部の帯を収める。
// 後端の見切れる部分だけ縮めて、長い面でも途中から文字を繰り返さない。
fn coords(p: Vec3, n: Vec3, dark: bool) -> [f32; 2] {
    let a = n.abs();
    let span = 0.64;
    let u = 0.54 + p.z.min(0.06) + (p.z - 0.06).max(0.) * 0.14;
    let (u, v) = if a.y >= a.x.max(a.z) {
        let center = if dark { 0.366 } else { 0.48 };
        (u, center + p.x * n.y.signum())
    } else if dark {
        let u = if a.x > a.z { u } else { 0.06 + p.x };
        (u, 0.565 + (0.107 - p.y) * 0.31)
    } else if a.x > a.z {
        (u, 0.116 - p.y)
    } else {
        (0.58 + p.x, 0.116 - p.y)
    };
    [
        (u / span).clamp(0.002, 0.998),
        (v / span).clamp(0.002, 0.998),
    ]
}

fn project(mesh: &mut Mesh, dark: bool) {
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
        uv.extend([a, b, c].map(|p| coords(p, n, dark)));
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
    roots: Query<(), With<ViewModel>>,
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
    if !roots.contains(ready.entity) {
        return;
    }
    for e in children.iter_descendants(ready.entity) {
        let Ok((mesh, name, mut material)) = parts.get_mut(e) else {
            continue;
        };
        material.0 = match name.0.as_str() {
            "alloy" | "dark" => {
                if let Some(mut part) = meshes.get_mut(&mesh.0)
                    && !part.contains_attribute(Mesh::ATTRIBUTE_UV_0)
                {
                    project(&mut part, name.0 == "dark");
                }
                paint.shell.clone()
            }
            "polymer" => paint.matte.clone(),
            "ember" => paint.enamel.clone(),
            _ => continue,
        };
        // カメラだけに属する外装から地面へ影を落とさない。
        commands.entity(e).insert(NotShadowCaster);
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
    fn maps_decode_with_complete_mips_and_correct_color_spaces() {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../assets");
        for (path, format) in MAPS.into_iter().zip([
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
            assert_eq!(descriptor.size.width, 1024);
            assert_eq!(descriptor.size.height, 1024);
            assert_eq!(descriptor.mip_level_count, 11);
        }
    }

    #[test]
    fn face_projection_preserves_the_model_and_separates_atlas_regions() {
        for dark in [true, false] {
            let mut mesh = Mesh::from(Cuboid::new(0.06, 0.06, 0.28));
            let mut original = mesh.clone();
            original.duplicate_vertices();
            let positions = original.attribute(Mesh::ATTRIBUTE_POSITION).unwrap();
            let normals = original.attribute(Mesh::ATTRIBUTE_NORMAL).unwrap();
            project(&mut mesh, dark);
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
                let range = match (dark, n[1].abs() > 0.9) {
                    (false, false) => 0. ..0.5,
                    (false, true) => 0.66..0.84,
                    (true, true) => 0.5..0.66,
                    (true, false) => 0.86..1.,
                };
                assert!(range.contains(&v));
            }
        }
    }
}
