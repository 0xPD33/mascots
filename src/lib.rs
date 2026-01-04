//! Mascots - Animated desktop companion library
//!
//! This crate provides the core functionality for creating animated desktop
//! companion overlays. It handles rendering, input, platform abstraction,
//! and can be extended with custom providers for different behaviors.

pub mod ai;
pub mod app;
pub mod config;
pub mod core;
pub mod input;
pub mod platform;
pub mod renderer;

// Re-export key types for consumers
pub use app::run;
pub use config::Config;
pub use platform::PlatformType;
