//! `wui`: a GPU UI kit for round HarmonyOS watches (Huawei Watch 5, 466 × 466 px, 233 vp).
//!
//! The look is typed data ([`theme`]) that components read; input, layout and drawing are separate layers.
//! Everything is in logical pixels (vp); the renderer scales to device pixels.

pub mod geom;
pub mod round;
pub mod theme;
pub mod text;
pub mod render;
pub mod scene;
pub mod input;
pub mod components;
pub mod ui;
pub mod gallery;
#[cfg(target_env = "ohos")]
pub mod ohos;
