//! Central application state

use super::animation::{BlinkController, Easing};
use super::geometry::Vec2;
use crate::config::Config;
use crate::input::Mood;

/// Eye expression state
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum EyeState {
    #[default]
    Normal,
    Surprised,
    Relaxed,
}

/// What the Claude icon is currently hovering over
#[derive(Debug, Clone, Default)]
pub enum HoverState {
    #[default]
    None,
    Terminal {
        window_id: u64,
        app_id: String,
        title: String,
    },
    Other {
        window_id: u64,
        app_id: String,
    },
}

impl HoverState {
    pub fn is_terminal(&self) -> bool {
        matches!(self, HoverState::Terminal { .. })
    }
}

/// Visibility state for fade transitions
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum Visibility {
    #[default]
    Visible,
    FadingOut,
    Hidden,
    FadingIn,
}

/// Menu item identifiers
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum MenuItem {
    #[default]
    None,
    Chat,
    Settings,
    Close,
}

/// Menu/chat interaction state
#[derive(Debug, Clone, Default)]
pub struct MenuState {
    /// Whether menu is open
    pub open: bool,
    /// Menu open animation time
    pub open_time: f32,
    /// Currently hovered menu item
    pub hovered: MenuItem,
    /// Whether in chat input mode
    pub chat_active: bool,
    /// Current chat input text
    pub input_text: String,
    /// Whether waiting for AI response
    pub waiting: bool,
    /// Cursor blink time for input
    pub cursor_time: f32,
}

/// Mascot placement mode
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PlacementMode {
    /// Placed at a fixed position
    Placed,
    /// Waiting for window selection (crosshair picker active)
    AwaitingWindowSelection,
    /// Being picked up (squash then stretch)
    DragPickingUp {
        phase_time: f32,
    },
    /// Being held and dragged
    DragHolding {
        hold_time: f32,
    },
    /// Being placed down (bounce and settle)
    DragSettling {
        phase_time: f32,
        target_rotation: f32,
    },
}

impl Default for PlacementMode {
    fn default() -> Self {
        Self::Placed
    }
}

/// Target window for mascot attachment
#[derive(Debug, Clone)]
pub struct AttachmentTarget {
    pub window_id: u64,
    pub resource_name: String,
    pub position: Vec2,
}

/// Central state structure, updated each frame
#[derive(Debug)]
pub struct ClaudeState {
    /// Current rendered position (smoothed)
    pub position: Vec2,

    /// Raw cursor position (target)
    pub target_position: Vec2,

    /// Previous position for velocity calculation
    previous_position: Vec2,

    /// Movement velocity for squash/stretch
    pub velocity: Vec2,

    /// Monotonic time for shader
    pub animation_time: f32,

    /// What we're currently hovering over
    pub hover_state: HoverState,

    /// 0.0 = not hovering, 1.0 = fully hovering (animated)
    pub hover_transition: f32,

    /// Blink animation controller
    pub blink: BlinkController,

    /// Time since last "poke" interaction
    pub poke_time: Option<f32>,

    /// Current visibility state
    pub visibility: Visibility,

    /// Visibility alpha (0.0 = hidden, 1.0 = visible)
    pub visibility_alpha: f32,

    /// Placement mode (dragging or placed)
    pub placement_mode: PlacementMode,

    /// Position where mascot is placed (when not dragging)
    pub placed_position: Vec2,

    /// Window ID where mascot is attached (if any)
    pub attached_window: Option<u64>,

    /// Target window for attachment (while animating to it)
    pub attachment_target: Option<AttachmentTarget>,

    /// 0.0 = no outline, 1.0 = full outline (animated when hovering)
    pub outline_transition: f32,

    /// 0.0 = opaque, 1.0 = translucent (animated when dragging+shift)
    pub translucent_transition: f32,

    /// Current rotation angle in radians (for drag tilt)
    pub current_rotation: f32,

    /// Target rotation angle (smoothly interpolated to)
    target_rotation: f32,

    /// Whether the settling blink has been triggered
    settling_blink_triggered: bool,

    /// Current eye expression state
    pub eye_state: EyeState,

    /// Current mood from tmux session analysis
    pub mood: Mood,

    /// Animated mood value (for smooth transitions)
    pub mood_transition: f32,

    /// Current AI comment to display in speech bubble
    pub current_comment: Option<String>,

    /// Speech bubble animation time
    pub bubble_time: f32,

    /// Right-click menu state
    pub menu: MenuState,

    // Configuration values
    smoothing_factor: f32,
    hover_transition_speed: f32,
}

impl ClaudeState {
    pub fn new(config: &Config) -> Self {
        Self {
            position: Vec2::ZERO,
            target_position: Vec2::ZERO,
            previous_position: Vec2::ZERO,
            velocity: Vec2::ZERO,
            animation_time: 0.0,
            hover_state: HoverState::None,
            hover_transition: 0.0,
            blink: BlinkController::new(),
            poke_time: None,
            visibility: Visibility::Visible,
            visibility_alpha: 1.0,
            placement_mode: PlacementMode::Placed,
            placed_position: Vec2::new(100.0, 100.0),  // Start at a visible position
            attached_window: None,
            attachment_target: None,
            outline_transition: 0.0,
            translucent_transition: 0.0,
            current_rotation: 0.0,
            target_rotation: 0.0,
            settling_blink_triggered: false,
            eye_state: EyeState::Normal,
            mood: Mood::Neutral,
            mood_transition: 0.0,
            current_comment: None,
            bubble_time: 0.0,
            menu: MenuState::default(),
            smoothing_factor: config.behavior.smoothing,
            hover_transition_speed: config.behavior.hover_transition_speed,
        }
    }

    /// Set the current mood (from tmux analysis)
    pub fn set_mood(&mut self, mood: Mood) {
        self.mood = mood;
    }

    /// Set the current AI comment (for speech bubble)
    pub fn set_comment(&mut self, comment: Option<String>) {
        let had_comment = self.current_comment.is_some();
        let has_comment = comment.is_some();

        self.current_comment = comment;

        // Reset bubble time when comment appears
        if !had_comment && has_comment {
            self.bubble_time = 0.0;
        }
    }

    /// Update bubble animation time
    pub fn update_bubble(&mut self, dt: f32) {
        if self.current_comment.is_some() {
            self.bubble_time += dt;
        }
    }

    /// Toggle menu open/closed
    pub fn toggle_menu(&mut self) {
        self.menu.open = !self.menu.open;
        if self.menu.open {
            self.menu.open_time = 0.0;
            self.menu.hovered = MenuItem::None;
            self.menu.chat_active = false;
        }
    }

    /// Close the menu
    pub fn close_menu(&mut self) {
        self.menu.open = false;
        self.menu.chat_active = false;
        self.menu.input_text.clear();
        self.menu.waiting = false;
    }

    /// Update menu animations
    pub fn update_menu(&mut self, dt: f32) {
        if self.menu.open {
            self.menu.open_time += dt;
        }
        if self.menu.chat_active {
            self.menu.cursor_time += dt;
        }
    }

    /// Set hovered menu item based on mouse position relative to mascot
    pub fn update_menu_hover(&mut self, rel_x: f32, rel_y: f32) {
        if !self.menu.open || self.menu.chat_active {
            self.menu.hovered = MenuItem::None;
            return;
        }

        // Menu: glass panel with two pills
        // menu_base = (0.075, 0), spacing = 0.032
        // Chat at (0.059, 0), Close at (0.091, 0)
        // Pill radius ~0.0125

        // Chat button (left)
        let chat_dist = ((rel_x - 0.059).powi(2) + rel_y.powi(2)).sqrt();
        // Close button (right)
        let close_dist = ((rel_x - 0.091).powi(2) + rel_y.powi(2)).sqrt();

        if chat_dist < 0.017 {
            self.menu.hovered = MenuItem::Chat;
        } else if close_dist < 0.017 {
            self.menu.hovered = MenuItem::Close;
        } else {
            self.menu.hovered = MenuItem::None;
        }
    }

    /// Handle menu item click, returns true if handled
    pub fn click_menu_item(&mut self) -> Option<MenuItem> {
        if !self.menu.open {
            return None;
        }

        let clicked = self.menu.hovered;
        match clicked {
            MenuItem::Chat => {
                self.menu.chat_active = true;
                self.menu.cursor_time = 0.0;
                self.menu.input_text.clear();
                Some(MenuItem::Chat)
            }
            MenuItem::Close => {
                self.close_menu();
                Some(MenuItem::Close)
            }
            _ => None,
        }
    }

    /// Add character to chat input
    pub fn chat_input_char(&mut self, c: char) {
        if self.menu.chat_active && !self.menu.waiting {
            if self.menu.input_text.len() < 100 {
                self.menu.input_text.push(c);
            }
        }
    }

    /// Handle backspace in chat input
    pub fn chat_input_backspace(&mut self) {
        if self.menu.chat_active && !self.menu.waiting {
            self.menu.input_text.pop();
        }
    }

    /// Submit chat input, returns the text if any
    pub fn chat_submit(&mut self) -> Option<String> {
        if self.menu.chat_active && !self.menu.waiting && !self.menu.input_text.is_empty() {
            self.menu.waiting = true;
            Some(self.menu.input_text.clone())
        } else {
            None
        }
    }

    /// Set chat response received
    pub fn chat_response_received(&mut self) {
        self.menu.waiting = false;
        self.menu.input_text.clear();
        self.menu.chat_active = false;
        self.menu.open = false;
        self.menu.open_time = 0.0;
    }

    const PICKUP_DURATION: f32 = 0.15;
    const SETTLE_DURATION: f32 = 0.35;
    const ROTATION_SMOOTH_SPEED: f32 = 8.0;
    const ROTATION_SPEED_THRESHOLD: f32 = 100.0; // pixels/second minimum for rotation
    const ROTATION_SPEED_SCALE: f32 = 800.0; // pixels/second for full rotation

    /// Update state for a new frame
    pub fn update(&mut self, dt: f32) {
        // Advance animation time
        self.animation_time += dt;

        // Determine target based on placement mode
        let actual_target = match self.placement_mode {
            PlacementMode::DragPickingUp { .. } | PlacementMode::DragHolding { .. } => {
                self.target_position
            }
            PlacementMode::Placed
            | PlacementMode::AwaitingWindowSelection
            | PlacementMode::DragSettling { .. } => self.placed_position,
        };

        // Smooth position following
        let _smooth_factor = self.smoothing_factor * dt;
        self.position = Vec2::new(
            Easing::smooth_damp(self.position.x, actual_target.x, self.smoothing_factor, dt),
            Easing::smooth_damp(self.position.y, actual_target.y, self.smoothing_factor, dt),
        );

        // Calculate velocity
        self.velocity = (self.position - self.previous_position) * (1.0 / dt);
        self.previous_position = self.position;

        // Update hover transition
        let target_hover = if self.hover_state.is_terminal() {
            1.0
        } else {
            0.0
        };
        self.hover_transition = Easing::smooth_damp(
            self.hover_transition,
            target_hover,
            self.hover_transition_speed,
            dt,
        );

        // Update blink animation
        self.blink.update(dt);

        // Update poke timer
        if let Some(ref mut time) = self.poke_time {
            *time += dt;
            if *time > 1.0 {
                self.poke_time = None;
            }
        }

        // Advance drag state machine and auto-transition
        self.advance_drag_state(dt);

        // Smooth rotation interpolation
        self.current_rotation = Easing::smooth_damp(
            self.current_rotation,
            self.target_rotation,
            Self::ROTATION_SMOOTH_SPEED,
            dt,
        );

        // Update visibility
        self.update_visibility(dt);

        // Update outline transition (smooth fade when hovering changes)
        // Outline appears when we're not being hovered but the shader can show it
        // This is controlled externally by is_hovering
        // We'll update this based on external input in a separate method
    }

    /// Update outline transition (should be called from platform code)
    pub fn update_outline_transition(&mut self, is_hovering: bool, dt: f32) {
        const OUTLINE_TRANSITION_SPEED: f32 = 8.0;
        let target = if is_hovering { 1.0 } else { 0.0 };
        self.outline_transition = Easing::smooth_damp(
            self.outline_transition,
            target,
            OUTLINE_TRANSITION_SPEED,
            dt,
        );
    }

    /// Update translucent transition (should be called from platform code)
    pub fn update_translucent_transition(&mut self, should_be_translucent: bool, dt: f32) {
        const TRANSLUCENT_TRANSITION_SPEED: f32 = 10.0;
        let target = if should_be_translucent { 1.0 } else { 0.0 };
        self.translucent_transition = Easing::smooth_damp(
            self.translucent_transition,
            target,
            TRANSLUCENT_TRANSITION_SPEED,
            dt,
        );
    }

    fn update_visibility(&mut self, dt: f32) {
        const FADE_SPEED: f32 = 4.0;

        match self.visibility {
            Visibility::Visible => {
                self.visibility_alpha = 1.0;
            }
            Visibility::Hidden => {
                self.visibility_alpha = 0.0;
            }
            Visibility::FadingIn => {
                self.visibility_alpha += FADE_SPEED * dt;
                if self.visibility_alpha >= 1.0 {
                    self.visibility_alpha = 1.0;
                    self.visibility = Visibility::Visible;
                }
            }
            Visibility::FadingOut => {
                self.visibility_alpha -= FADE_SPEED * dt;
                if self.visibility_alpha <= 0.0 {
                    self.visibility_alpha = 0.0;
                    self.visibility = Visibility::Hidden;
                }
            }
        }
    }

    fn advance_drag_state(&mut self, dt: f32) {
        self.placement_mode = match self.placement_mode {
            PlacementMode::DragPickingUp { phase_time } => {
                let new_time = phase_time + dt;
                if new_time >= Self::PICKUP_DURATION {
                    self.eye_state = EyeState::Surprised;
                    PlacementMode::DragHolding { hold_time: 0.0 }
                } else {
                    PlacementMode::DragPickingUp {
                        phase_time: new_time,
                    }
                }
            }
            PlacementMode::DragHolding { hold_time } => {
                // Update target rotation based on velocity magnitude and direction
                let speed = self.velocity.length();

                if speed > Self::ROTATION_SPEED_THRESHOLD {
                    // Calculate rotation amount based on speed
                    let speed_above_threshold = speed - Self::ROTATION_SPEED_THRESHOLD;
                    let rotation_factor = (speed_above_threshold / Self::ROTATION_SPEED_SCALE).min(1.0);

                    // Apply rotation in velocity direction, scaled by speed
                    let vel_angle = self.velocity.y.atan2(self.velocity.x);
                    let max_rotation = 0.087; // ±5 degrees
                    self.target_rotation = vel_angle.clamp(-max_rotation, max_rotation) * rotation_factor;
                } else {
                    // Speed too low, return to upright
                    self.target_rotation = 0.0;
                }

                PlacementMode::DragHolding {
                    hold_time: hold_time + dt,
                }
            }
            PlacementMode::DragSettling {
                phase_time,
                target_rotation,
            } => {
                let new_time = phase_time + dt;

                // Target rotation is always 0 during settling (return to upright)
                self.target_rotation = 0.0;

                // Trigger settling blink at 0.15s
                if !self.settling_blink_triggered && new_time >= 0.15 {
                    self.blink.trigger_immediate_blink();
                    self.settling_blink_triggered = true;
                    self.eye_state = EyeState::Relaxed;
                }

                if new_time >= Self::SETTLE_DURATION {
                    self.current_rotation = 0.0;
                    self.target_rotation = 0.0;
                    self.eye_state = EyeState::Normal;
                    PlacementMode::Placed
                } else {
                    PlacementMode::DragSettling {
                        phase_time: new_time,
                        target_rotation,
                    }
                }
            }
            PlacementMode::Placed | PlacementMode::AwaitingWindowSelection => {
                // Keep rotation at 0 when not dragging
                self.target_rotation = 0.0;
                self.placement_mode
            }
        };
    }

    /// Set the cursor target position
    pub fn set_cursor(&mut self, x: f32, y: f32) {
        self.target_position = Vec2::new(x, y);
    }

    /// Set the hover state
    pub fn set_hover(&mut self, state: HoverState) {
        self.hover_state = state;
    }

    /// Trigger a poke animation
    pub fn poke(&mut self) {
        self.poke_time = Some(0.0);
    }

    /// Show the overlay (with fade in)
    pub fn show(&mut self) {
        if self.visibility == Visibility::Hidden || self.visibility == Visibility::FadingOut {
            self.visibility = Visibility::FadingIn;
        }
    }

    /// Hide the overlay (with fade out)
    pub fn hide(&mut self) {
        if self.visibility == Visibility::Visible || self.visibility == Visibility::FadingIn {
            self.visibility = Visibility::FadingOut;
        }
    }

    /// Check if overlay should be rendered
    pub fn is_visible(&self) -> bool {
        self.visibility_alpha > 0.0
    }

    /// Toggle between dragging and placed mode
    pub fn toggle_placement(&mut self) {
        match self.placement_mode {
            PlacementMode::DragPickingUp { .. }
            | PlacementMode::DragHolding { .. }
            | PlacementMode::DragSettling { .. } => self.stop_drag(),
            PlacementMode::Placed => self.start_drag(),
            PlacementMode::AwaitingWindowSelection => {
                // Cancel window selection and return to placed mode
                self.cancel_window_selection();
            }
        }
    }

    /// Start dragging (pick up the mascot)
    pub fn start_drag(&mut self) {
        if !self.is_dragging() {
            self.placement_mode = PlacementMode::DragPickingUp { phase_time: 0.0 };
            self.attached_window = None;
            self.settling_blink_triggered = false;
            self.target_rotation = 0.0; // Start upright
            tracing::info!("Mascot picked up - following cursor");
        }
    }

    /// Stop dragging (place the mascot) - also detaches from any window
    pub fn stop_drag(&mut self) {
        if self.is_dragging() {
            self.placed_position = self.position;
            self.placement_mode = PlacementMode::DragSettling {
                phase_time: 0.0,
                target_rotation: 0.0,
            };
            // Clear attachment when placing freely
            self.attached_window = None;
            self.attachment_target = None;
            self.mood = Mood::Neutral;
            self.current_comment = None;
            self.bubble_time = 0.0;
            tracing::info!("Mascot placed at ({}, {}) - detached", self.position.x, self.position.y);
        }
    }

    /// Check if mascot is currently being dragged
    pub fn is_dragging(&self) -> bool {
        matches!(
            self.placement_mode,
            PlacementMode::DragPickingUp { .. }
                | PlacementMode::DragHolding { .. }
                | PlacementMode::DragSettling { .. }
        )
    }

    /// Attach to a window
    pub fn attach_to_window(&mut self, window_id: u64) {
        self.attached_window = Some(window_id);
        tracing::info!("Mascot attached to window {}", window_id);
    }

    /// Set attachment target (mascot will animate to this position)
    pub fn set_attachment_target(&mut self, target: AttachmentTarget) {
        self.placed_position = target.position;
        self.attached_window = Some(target.window_id);
        self.attachment_target = Some(target);
        self.placement_mode = PlacementMode::Placed;
        tracing::info!(
            "Mascot targeting window {} at ({}, {})",
            self.attached_window.unwrap(),
            self.placed_position.x,
            self.placed_position.y
        );
    }

    /// Start awaiting window selection (crosshair picker)
    pub fn await_window_selection(&mut self) {
        self.placed_position = self.position;  // Stay at current position
        self.placement_mode = PlacementMode::AwaitingWindowSelection;
        tracing::info!("Awaiting window selection...");
    }

    /// Cancel window selection and return to placed mode
    pub fn cancel_window_selection(&mut self) {
        if self.placement_mode == PlacementMode::AwaitingWindowSelection {
            self.placement_mode = PlacementMode::Placed;
            tracing::info!("Window selection cancelled");
        }
    }

    /// Check if a screen coordinate is within the mascot's clickable area
    pub fn contains_point(&self, x: f32, y: f32, screen_size: (u32, u32)) -> bool {
        let (_, _, radius) = self.get_bounds(screen_size);
        let dx = x - self.position.x;
        let dy = y - self.position.y;
        let distance = (dx * dx + dy * dy).sqrt();
        distance <= radius
    }

    /// Get mascot bounding box as (center_x, center_y, radius) in pixels
    pub fn get_bounds(&self, screen_size: (u32, u32)) -> (f32, f32, f32) {
        // Mascot radius in normalized shader coordinates (p-space) is about 0.17
        // (core radius 0.048 + max spoke length 0.12)
        // In uv-space this is 0.085 (divided by the 2.0 scale factor)
        // Convert to pixels by multiplying by min(width, height)
        let min_res = screen_size.0.min(screen_size.1) as f32;
        let mascot_radius_pixels = 0.085 * min_res;

        // Add padding for glow and easier clicking
        let padded_radius = mascot_radius_pixels * 2.0;

        // When dragging, expand hit area to prevent losing grab during fast movements
        let final_radius = if self.is_dragging() {
            padded_radius * 3.0
        } else {
            padded_radius
        };

        (self.position.x, self.position.y, final_radius)
    }

    /// Get mascot bounding box as (x, y, width, height) for input region
    pub fn get_input_region(&self, screen_size: (u32, u32)) -> (i32, i32, i32, i32) {
        let (cx, cy, radius) = self.get_bounds(screen_size);
        let x = (cx - radius).max(0.0) as i32;
        let y = (cy - radius).max(0.0) as i32;
        let size = (radius * 2.0) as i32;
        (x, y, size, size)
    }

    /// Get drag animation uniform values: (pickup_phase, settling_phase, rotation, eye_scale, squash_stretch)
    pub fn get_drag_uniforms(&self) -> (f32, f32, f32, f32, Vec2) {
        use super::animation::{bounce_curve, Easing};

        match self.placement_mode {
            PlacementMode::DragPickingUp { phase_time } => {
                let t = phase_time / Self::PICKUP_DURATION;
                let eye_scale = 1.0 + t * 0.3; // lerp from 1.0 to 1.3

                // Squash then stretch curve
                let squash_y = if t < 0.3 {
                    1.0 + (0.85 - 1.0) * (t / 0.3) // lerp 1.0 -> 0.85
                } else {
                    0.85 + (1.15 - 0.85) * ((t - 0.3) / 0.7) // lerp 0.85 -> 1.15
                };

                (t, -1.0, 0.0, eye_scale, Vec2::new(1.0, squash_y))
            }
            PlacementMode::DragHolding { .. } => {
                // Maintain surprised expression, show rotation
                (-1.0, -1.0, self.current_rotation, 1.3, Vec2::new(1.0, 1.0))
            }
            PlacementMode::DragSettling {
                phase_time,
                target_rotation: _,
            } => {
                let t = phase_time / Self::SETTLE_DURATION;

                // Bounce curve for squash/stretch
                let bounce = bounce_curve(t);

                // Rotation is smoothly interpolated via update(), just use current value
                let rotation = self.current_rotation;

                // Eye scale transitions from surprised back to normal
                let eye_scale = 1.3 - (0.3 * (t * 2.0).min(1.0)); // lerp 1.3 -> 1.0 in first half

                (-1.0, t, rotation, eye_scale, Vec2::new(1.0, bounce))
            }
            _ => {
                // Placed or other states - neutral
                (-1.0, -1.0, 0.0, 1.0, Vec2::new(1.0, 1.0))
            }
        }
    }
}
