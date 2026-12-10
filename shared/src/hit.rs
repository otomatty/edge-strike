//! クライアントと試合サーバーで共用する当たり判定。

use glam::Vec3;

pub struct Ray {
    pub origin: Vec3,
    pub dir: Vec3,
}
