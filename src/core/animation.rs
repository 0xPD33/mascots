//! Animation timing, easing, and state transitions

use rand::Rng;

/// Blink animation state machine
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum BlinkState {
    Open,
    Closing,
    Closed,
    Opening,
}

impl Default for BlinkState {
    fn default() -> Self {
        Self::Open
    }
}

/// Blink animation controller
#[derive(Debug)]
pub struct BlinkController {
    pub state: BlinkState,
    pub timer: f32,
    pub blink_amount: f32, // 0.0 = closed, 1.0 = open
}

impl Default for BlinkController {
    fn default() -> Self {
        Self::new()
    }
}

impl BlinkController {
    const BLINK_DURATION: f32 = 0.15; // 150ms total blink
    const MIN_BLINK_INTERVAL: f32 = 3.0;
    const MAX_BLINK_INTERVAL: f32 = 6.0;

    pub fn new() -> Self {
        Self {
            state: BlinkState::Open,
            timer: Self::random_blink_interval(),
            blink_amount: 1.0,
        }
    }

    fn random_blink_interval() -> f32 {
        rand::thread_rng().gen_range(Self::MIN_BLINK_INTERVAL..Self::MAX_BLINK_INTERVAL)
    }

    pub fn update(&mut self, dt: f32) {
        self.timer -= dt;

        match self.state {
            BlinkState::Open => {
                self.blink_amount = 1.0;
                if self.timer <= 0.0 {
                    self.state = BlinkState::Closing;
                    self.timer = Self::BLINK_DURATION / 4.0;
                }
            }
            BlinkState::Closing => {
                self.blink_amount = self.timer / (Self::BLINK_DURATION / 4.0);
                if self.timer <= 0.0 {
                    self.state = BlinkState::Closed;
                    self.timer = Self::BLINK_DURATION / 4.0;
                }
            }
            BlinkState::Closed => {
                self.blink_amount = 0.0;
                if self.timer <= 0.0 {
                    self.state = BlinkState::Opening;
                    self.timer = Self::BLINK_DURATION / 2.0;
                }
            }
            BlinkState::Opening => {
                self.blink_amount = 1.0 - (self.timer / (Self::BLINK_DURATION / 2.0));
                if self.timer <= 0.0 {
                    self.state = BlinkState::Open;
                    self.timer = Self::random_blink_interval();
                }
            }
        }

        self.blink_amount = self.blink_amount.clamp(0.0, 1.0);
    }

    /// Trigger an immediate blink (used for settling animation)
    pub fn trigger_immediate_blink(&mut self) {
        self.state = BlinkState::Closing;
        self.timer = Self::BLINK_DURATION / 4.0;
    }
}

/// Easing functions for smooth animations
pub struct Easing;

impl Easing {
    /// Smooth exponential interpolation for cursor following
    pub fn smooth_damp(current: f32, target: f32, factor: f32, dt: f32) -> f32 {
        current + (target - current) * (1.0 - (-factor * dt).exp())
    }

    /// Ease-out cubic for hover transitions
    pub fn ease_out_cubic(t: f32) -> f32 {
        1.0 - (1.0 - t).powi(3)
    }

    /// Ease-in-out for poke reactions
    pub fn ease_in_out_cubic(t: f32) -> f32 {
        if t < 0.5 {
            4.0 * t * t * t
        } else {
            1.0 - (-2.0 * t + 2.0).powi(3) / 2.0
        }
    }

    /// Ease-out with back/overshoot for settle animations
    pub fn ease_out_back(t: f32) -> f32 {
        const C1: f32 = 1.70158;
        const C3: f32 = C1 + 1.0;
        1.0 + C3 * (t - 1.0).powi(3) + C1 * (t - 1.0).powi(2)
    }
}

/// Bounce curve for settling animation
pub fn bounce_curve(t: f32) -> f32 {
    const fn lerp(a: f32, b: f32, t: f32) -> f32 {
        a + (b - a) * t
    }

    if t < 0.28 {
        // Impact squash (0.0-0.1s actual)
        lerp(1.0, 0.9, t / 0.28)
    } else if t < 0.57 {
        // Overshoot (0.1-0.2s actual)
        lerp(0.9, 1.05, (t - 0.28) / 0.29)
    } else {
        // Settle (0.2-0.35s actual)
        lerp(1.05, 1.0, (t - 0.57) / 0.43)
    }
}
