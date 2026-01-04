//! Shader uniform definitions

use crate::core::{ClaudeState, MenuItem};
use crate::input::Mood;

/// Shader uniforms passed to the GPU
/// Layout must match WGSL struct alignment (vec2 requires 8-byte alignment)
#[repr(C)]
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Uniforms {
    /// Surface dimensions
    pub resolution: [f32; 2],       // offset 0, size 8

    /// Where to render Claude (screen coordinates)
    pub cursor_pos: [f32; 2],       // offset 8, size 8

    /// Animation time (monotonic)
    pub time: f32,                  // offset 16, size 4

    /// Padding for velocity alignment (vec2 needs 8-byte alignment)
    pub _pad0: f32,                 // offset 20, size 4

    /// Raw mouse cursor position (for eye tracking)
    pub mouse_pos: [f32; 2],        // offset 24, size 8

    /// Movement velocity (for squash/stretch)
    pub velocity: [f32; 2],         // offset 32, size 8

    /// Excitement level (0.0-1.0)
    pub hover_amount: f32,          // offset 40, size 4

    /// Eye openness (0.0-1.0)
    pub blink_amount: f32,          // offset 44, size 4

    /// Time since poke (for reaction), -1.0 if no poke
    pub poke_time: f32,             // offset 48, size 4

    /// Overall visibility alpha
    pub alpha: f32,                 // offset 52, size 4

    /// Scale multiplier for mascot size
    pub scale: f32,                 // offset 56, size 4

    /// Outline transition amount (0.0 to 1.0, animated)
    pub outline_amount: f32,        // offset 60, size 4

    /// Translucent transition amount (0.0 to 1.0, animated)
    pub translucent_amount: f32,    // offset 64, size 4

    /// Pickup phase (0.0-1.0 during pickup, -1.0 otherwise)
    pub pickup_phase: f32,          // offset 68, size 4

    /// Settling phase (0.0-1.0 during settling, -1.0 otherwise)
    pub settling_phase: f32,        // offset 72, size 4

    /// Mascot rotation in radians
    pub rotation: f32,              // offset 76, size 4

    /// Eye size multiplier (1.0=normal, 1.3=surprised)
    pub eye_scale_override: f32,    // offset 80, size 4

    /// Current mood (0=Neutral, 1=Happy, 2=Curious, 3=Concerned, 4=Excited)
    pub mood: f32,                  // offset 84, size 4

    /// XY scale for state-based squash/stretch
    pub squash_stretch: [f32; 2],   // offset 88, size 8

    /// Speech bubble visibility (0.0 = hidden, 1.0 = visible)
    pub bubble_visible: f32,        // offset 96, size 4

    /// Speech bubble animation time (for fade in/out)
    pub bubble_time: f32,           // offset 100, size 4

    /// Menu open state (0.0 = closed, 1.0 = open)
    pub menu_open: f32,             // offset 104, size 4

    /// Menu open animation time
    pub menu_time: f32,             // offset 108, size 4

    /// Hovered menu item (0=none, 1=chat, 2=settings, 3=close)
    pub menu_hovered: f32,          // offset 112, size 4

    /// Chat input active (0.0 = no, 1.0 = yes)
    pub chat_active: f32,           // offset 116, size 4

    /// Chat input text length (for visual indicator)
    pub input_length: f32,          // offset 120, size 4

    /// Waiting for AI response (0.0 = no, 1.0 = yes)
    pub chat_waiting: f32,          // offset 124, size 4

    /// Cursor blink time for input field
    pub cursor_time: f32,           // offset 128, size 4

    /// Padding to reach 16-byte boundary for vec4
    pub _pad_align: [f32; 3],       // offset 132, size 12 -> reaches 144

    /// Final padding (vec4 in WGSL, 16-byte aligned)
    pub _pad3: [f32; 4],            // offset 144, size 16 -> total 160
}

impl Mood {
    /// Convert mood to shader float value
    pub fn to_shader_value(&self) -> f32 {
        match self {
            Mood::Neutral => 0.0,
            Mood::Happy => 1.0,
            Mood::Curious => 2.0,
            Mood::Concerned => 3.0,
            Mood::Excited => 4.0,
        }
    }
}

impl Uniforms {
    /// Create uniforms from current state
    pub fn from_state(
        state: &ClaudeState,
        resolution: (u32, u32),
        scale: f32,
        mouse_pos: (f32, f32),
    ) -> Self {
        let (pickup_phase, settling_phase, rotation, eye_scale, squash_stretch) =
            state.get_drag_uniforms();

        Self {
            resolution: [resolution.0 as f32, resolution.1 as f32],
            cursor_pos: [state.position.x, state.position.y],
            time: state.animation_time,
            _pad0: 0.0,
            mouse_pos: [mouse_pos.0, mouse_pos.1],
            velocity: [state.velocity.x, state.velocity.y],
            hover_amount: state.hover_transition,
            blink_amount: state.blink.blink_amount,
            poke_time: state.poke_time.unwrap_or(-1.0),
            alpha: state.visibility_alpha,
            scale,
            outline_amount: state.outline_transition,
            translucent_amount: state.translucent_transition,
            pickup_phase,
            settling_phase,
            rotation,
            eye_scale_override: eye_scale,
            mood: state.mood.to_shader_value(),
            squash_stretch: [squash_stretch.x, squash_stretch.y],
            bubble_visible: if state.current_comment.is_some() { 1.0 } else { 0.0 },
            bubble_time: state.bubble_time,
            menu_open: if state.menu.open { 1.0 } else { 0.0 },
            menu_time: state.menu.open_time,
            menu_hovered: match state.menu.hovered {
                MenuItem::None => 0.0,
                MenuItem::Chat => 1.0,
                MenuItem::Settings => 2.0,
                MenuItem::Close => 3.0,
            },
            chat_active: if state.menu.chat_active { 1.0 } else { 0.0 },
            input_length: state.menu.input_text.len() as f32,
            chat_waiting: if state.menu.waiting { 1.0 } else { 0.0 },
            cursor_time: state.menu.cursor_time,
            _pad_align: [0.0, 0.0, 0.0],
            _pad3: [0.0, 0.0, 0.0, 0.0],
        }
    }
}
