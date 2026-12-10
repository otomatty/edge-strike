//! クライアント予測と試合サーバーが共用する移動計算。

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct MoveInput {
    pub forward: f32,
    pub right: f32,
    pub jump: bool,
    pub sprint: bool,
    pub yaw: f32,
    pub pitch: f32,
}
