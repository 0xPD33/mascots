//! Core state and animation logic

mod animation;
mod geometry;
mod state;

pub use animation::{bounce_curve, BlinkState, Easing};
pub use geometry::{Rect, Vec2};
pub use state::{AttachmentTarget, ClaudeState, EyeState, HoverState, MenuItem, MenuState, PlacementMode, Visibility};
