//! 選択した武器の三人称用モデルを右手に取り付け、両手の位置に合わせて肘を解く。
//! ここで決める向きと位置は描画用。射線や移動の計算には渡さない。
use super::{motion::Sample, rig::*};
use bevy::{camera::visibility::RenderLayers, prelude::*, world_serialization::WorldInstanceReady};
use edge_shared::movement::{CollisionWorld, STEP_HEIGHT};

// すべての銃の原点は握り。左手は前方の grip_support を下から包む。
// 手首から指までを同じ座標系で作り、体格が変わっても持ち方を一定にする。
pub(super) const SUPPORT: Vec3 = Vec3::new(-0.066, -0.068, -0.244);
pub(super) const GRIP: Vec3 = Vec3::new(0.048, -0.081, 0.112);
pub(super) fn support(kind: edge_shared::weapon::WeaponKind) -> Vec3 {
    use edge_shared::weapon::WeaponKind;
    match kind {
        WeaponKind::Kite => SUPPORT,
        WeaponKind::Moth => Vec3::new(-0.055, -0.085, -0.147),
        WeaponKind::Wren => Vec3::new(-0.047, -0.096, 0.046),
    }
}

const STOCK: Vec3 = Vec3::new(0., 0., 0.312);
#[cfg(test)]
pub(super) const MUZZLE: Vec3 = Vec3::new(0., 0.034, -0.528);

pub(super) fn equip(
    commands: &mut Commands,
    joints: &[Entity; COUNT],
    player: usize,
    model: Handle<WorldAsset>,
) {
    let hand = joints[SIDES[1].wrist];
    commands.entity(hand).insert(Visibility::Inherited);
    // 子のメッシュに描画層は継承されない。読み込み完了時に全パーツへ設定し、
    // 両画面に映ってしまう初期状態のまま描画されないようにする。
    commands
        .spawn((
            WorldAssetRoot(model),
            crate::weapon::armory::Equipped::remote(player),
            Transform::from_translation(-GRIP),
            RenderLayers::layer(player + 1),
            Visibility::Hidden,
            ChildOf(hand),
        ))
        .observe(show_rifle);
}

fn show_rifle(
    event: On<WorldInstanceReady>,
    roots: Query<&RenderLayers, With<WorldAssetRoot>>,
    children: Query<&Children>,
    parts: Query<(), With<Mesh3d>>,
    mut commands: Commands,
) {
    let Ok(layer) = roots.get(event.entity) else {
        return;
    };
    for id in children.iter_descendants(event.entity) {
        if parts.contains(id) {
            commands.entity(id).insert(layer.clone());
        }
    }
    commands.entity(event.entity).insert(Visibility::Inherited);
}

pub(super) struct Carry {
    pub fold: f32,
    pub aim: f32,
    pub sway: f32,
    pub run: f32,
    pub airborne: f32,
    pub breath: f32,
}

impl Carry {
    pub fn hold(self, sample: Sample, pose: &mut Pose) {
        let fit = FIT[sample.side];
        let chest = pose[CHEST];
        let shoulders = SIDES.map(|side| {
            let offset = REST[side.upper] - REST[CHEST];
            chest.transform_point(offset.with_x(offset.x * fit.shoulder))
        });
        let center = (shoulders[0] + shoulders[1]) * 0.5;
        let Self {
            fold,
            aim,
            sway,
            run,
            airborne,
            breath,
        } = self;
        // 移動中は胸の前で斜めに持ち、射撃時だけ肩に引き寄せて視線に追従。
        let sprint = run * (1. - sample.crouch);
        let low = 1. - aim;
        let angle = (0.78 + 0.23 * sprint + 0.055 * sway + 0.04 * fit.stance) * low;
        let pitch = (sample.pitch * (0.24 + 0.76 * aim)).clamp(-0.61, 0.65)
            - low * (0.37 - 0.26 * sample.crouch + 0.075 * sway + 0.04 * breath - 0.27 * airborne)
            + 0.13 * sample.flinch;
        let roll = -0.12 * low + 0.075 * sway - 0.21 * airborne - 0.18 * sample.flinch;
        let mut rotation = Quat::from_euler(EulerRot::YXZ, angle, pitch, roll);
        let carry = Vec3::new(
            0.296,
            -0.063 + 0.022 * sway + 0.04 * airborne + 0.071 * sample.crouch,
            -0.184,
        );
        // 下を向いたら後端を肩の外側にずらし、利き手と胸の無線機の間を空ける。
        let down = (-pitch).max(0.);
        let raised = Vec3::new(0.151 + 0.051 * down, 0.083, -0.008 - 0.132 * down);
        let mut stock = center + carry.lerp(raised, aim);
        if fold > 0. {
            // 壁際では横から見えてしまう銃口を引き寄せ、顔の脇に向ける。
            stock = stock.lerp(Vec3::new(0.292, center.y - 0.32, -0.298), fold);
            rotation = Quat::from_euler(
                EulerRot::YXZ,
                angle.lerp(std::f32::consts::FRAC_PI_2, fold),
                pitch.lerp(1.027, fold),
                roll.lerp(1.1, fold),
            );
        }
        let handhold = support(sample.loadout);
        let mut grip = stock - rotation * STOCK;
        if sample.loadout == edge_shared::weapon::WeaponKind::Wren {
            grip += Vec3::new(-0.062, 0., -0.155) * aim * (1. - fold);
        }
        // 上下を見る時や足が地面を離れた時にも、腕を伸ばし切る手前で全体を引き戻す。
        let [left, right] = SIDES;
        let reach = REST[left.upper].y - REST[left.wrist].y - 0.005;
        for (shoulder, hand) in [(shoulders[1], GRIP), (shoulders[0], handhold)] {
            let offset = grip + rotation * hand - shoulder;
            grip += offset.clamp_length_max(reach) - offset;
        }
        let pole = 0.64 + 0.19 * sprint + 0.18 * airborne + 0.57 * sample.crouch;
        for (i, side, hand, direction) in [
            (
                0,
                left,
                handhold,
                Vec3::new(-pole - 0.81 * fold, -1. + 0.39 * fold, 0.24 - 0.32 * fold),
            ),
            (
                1,
                right,
                GRIP,
                Vec3::new(pole + 0.24 + 0.24 * aim + 0.46 * fold, -0.92, 0.67),
            ),
        ] {
            let wrist = Transform::from_translation(grip + rotation * hand).with_rotation(rotation);
            solve_limb(
                pose,
                [side.upper, side.elbow, side.wrist],
                shoulders[i],
                wrist,
                direction,
                Quat::IDENTITY,
            );
        }
    }
}

/// 銃口が正面から左肩の脇へ通る範囲を、体の前に置いた球で近似する。
/// 移動できる段差は無視し、後方の壁には反応しないようにする。
pub(super) fn near_cover(sample: Sample, world: &CollisionWorld) -> f32 {
    const RANGE: f32 = 0.9;
    let facing = Quat::from_rotation_y(sample.yaw);
    let forward = facing * Vec3::NEG_Z;
    let height = 1.26 - 0.5 * sample.crouch + 0.40 * sample.pitch.clamp(-0.6, 0.6);
    let probe = sample.position + facing * Vec3::new(-0.16, height.max(0.76), -0.29);
    let mut nearest = RANGE * RANGE;
    for wall in &world.boxes {
        if wall.max.y <= sample.position.y + STEP_HEIGHT {
            continue;
        }
        let delta = probe.clamp(wall.min, wall.max) - probe;
        let behind = delta.dot(forward).min(0.);
        let d = delta.length_squared() + 4. * behind * behind;
        nearest = nearest.min(d);
    }
    let t = ((RANGE - nearest.sqrt()) / 0.6).clamp(0., 1.);
    t * t * (3. - 2. * t)
}
