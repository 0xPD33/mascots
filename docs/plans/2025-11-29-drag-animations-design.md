# Drag State Animations Design

**Date:** 2025-11-29
**Status:** Approved
**Complexity:** Moderate (hybrid shader + state machine)

## Overview

Enhance the mascot's drag interactions with richer animations and emotional expressions. Focus on pickup/drag/putdown lifecycle with gentle physics and clear personality.

## Goals

- Make drag interactions feel alive and responsive
- Add emotional expressions (surprise when picked up, relief when placed)
- Implement gentle physics (subtle rotation, bounce, squash/stretch)
- Keep implementation balanced between shader effects and state management

## Out of Scope (For Now)

- Idle animations and variety
- Particle effects or complex VFX
- Heavy/realistic physics simulation

## Design Principles

- **Gentle/subtle physics**: Light momentum, small overshoots, minimal exaggeration
- **Clear state progression**: Explicit phases for pickup → hold → settle
- **Hybrid implementation**: State machine for timing, shader for visual polish
- **Personality through expressions**: Eyes convey emotion at each stage

## State Machine Architecture

### PlacementMode Expansion

Replace simple binary `Dragging`/`Placed` with phase-based states:

```rust
pub enum PlacementMode {
    Placed,
    AwaitingWindowSelection,

    DragPickingUp {
        phase_time: f32,       // 0.0 to PICKUP_DURATION (0.15s)
    },
    DragHolding {
        hold_time: f32,        // Elapsed time in holding state
    },
    DragSettling {
        phase_time: f32,       // 0.0 to SETTLE_DURATION (0.35s)
        target_rotation: f32,  // Rotation to return to (usually 0.0)
    },
}
```

### State Transitions

```
Placed
  ↓ (mouse down on mascot)
DragPickingUp
  ↓ (phase_time >= 0.15s)
DragHolding
  ↓ (mouse up)
DragSettling
  ↓ (phase_time >= 0.35s)
Placed
```

### Timing Constants

```rust
const PICKUP_DURATION: f32 = 0.15;   // Quick, responsive
const SETTLE_DURATION: f32 = 0.35;   // Satisfying bounce
```

## Visual Effects Per State

### 1. Picking Up Phase (0.15s)

**Squash/Stretch:**
- `t < 0.3` (0-0.045s): Compress to 0.85x scale (squish down)
- `t >= 0.3` (0.045-0.15s): Stretch to 1.15x scale (lift up)

**Eyes:**
- Pupils dilate to 1.3x size immediately
- Eyelids raise (simulate with blink_amount = 1.2x)
- Wide-eyed "surprised" expression
- Transition happens over first 0.05s

**Rotation:** None (stays upright during pickup)

**Implementation:**
```rust
let t = phase_time / PICKUP_DURATION;
eye_scale_override = lerp(1.0, 1.3, t);
let squash = if t < 0.3 {
    lerp(1.0, 0.85, t / 0.3)
} else {
    lerp(0.85, 1.15, (t - 0.3) / 0.7)
};
squash_stretch = Vec2::new(1.0, squash);
```

### 2. Holding Phase

**Position:**
- Gentle lag behind cursor using lower smoothing factor (8.0 vs 12.0)
- Creates subtle trailing effect

**Rotation:**
- Tilt in direction of movement based on velocity
- Max rotation: ±5 degrees (±0.087 radians)
- `rotation = atan2(velocity.y, velocity.x).clamp(-0.087, 0.087)`

**Squash/Stretch:**
- Continue velocity-based deformation
- Amplify by 1.5x compared to placed mode
- Makes movement feel more reactive

**Eyes:**
- Maintain surprised expression (1.3x size)
- Increased pupil tracking range (1.5x movement)
- Pupils follow actual cursor more actively

### 3. Settling Phase (0.35s)

**Bounce Curve:**
```rust
fn bounce_curve(t: f32) -> f32 {
    if t < 0.28 {          // Impact (0.0-0.1s actual)
        lerp(1.0, 0.9, t / 0.28)
    } else if t < 0.57 {   // Overshoot (0.1-0.2s actual)
        lerp(0.9, 1.05, (t - 0.28) / 0.29)
    } else {               // Settle (0.2-0.35s actual)
        lerp(1.05, 1.0, (t - 0.57) / 0.43)
    }
}
```

**Timeline:**
- `0.00-0.10s`: Squash to 0.9x (impact compression)
- `0.10-0.20s`: Bounce to 1.05x (overshoot)
- `0.20-0.35s`: Settle to 1.0x (rest)

**Rotation:**
- Smooth return from holding tilt to 0° upright
- Use ease-out-cubic for natural deceleration
- `rotation = lerp(holding_rotation, 0.0, ease_out_cubic(t))`

**Eyes:**
- `t < 0.2s`: Transition from surprised (1.3x) to normal (1.0x)
- `t = 0.15s`: Trigger satisfied blink
- End state: Relaxed expression (slightly droopy lids)

**Expression:**
```rust
// At t = 0.15s mark
if !settling_blink_triggered && phase_time >= 0.15 {
    blink.trigger_blink();
    settling_blink_triggered = true;
    eye_state = EyeState::Relaxed;
}
```

### 4. Placed State (Idle)

**All neutral:**
- `rotation = 0.0`
- `eye_scale_override = 1.0`
- `squash_stretch = Vec2::new(1.0, 1.0)`
- Normal breathing and blinking
- Gentle velocity-based squash/stretch at 1.0x strength

## Shader Integration

### New Uniforms

```wgsl
struct Uniforms {
    // ... existing ...
    pickup_phase: f32,         // 0.0-1.0 during pickup, -1.0 otherwise
    settling_phase: f32,       // 0.0-1.0 during settling, -1.0 otherwise
    rotation: f32,             // Mascot rotation in radians
    eye_scale_override: f32,   // Eye size multiplier (1.0=normal, 1.3=surprised)
    squash_stretch: vec2<f32>, // XY scale for state-based deformation
}
```

### Shader Application Order

```wgsl
// In fragment shader, transform coordinate space 'p':

// 1. Center on mascot
let center = (u.cursor_pos - 0.5 * u.resolution) / min_res;
var p = (uv - center) * (2.0 / u.scale);

// 2. Apply rotation
p = rot(u.rotation) * p;

// 3. Apply state-based squash/stretch
p.x /= u.squash_stretch.x;
p.y /= u.squash_stretch.y;

// 4. Apply velocity squash/stretch (existing)
// ... existing velocity code ...

// 5. Apply breathing (existing)
// ... existing breathing code ...

// 6. Render SDFs as normal
```

### Eye Rendering Updates

```wgsl
// Adjust eye radius by override
let this_eye_radius = eye_radius * u.eye_scale_override;
let this_pupil_radius = pupil_radius * u.eye_scale_override;

// Pupil tracking range scales with surprise
let max_pupil_move = if u.eye_scale_override > 1.1 {
    0.007 * (1.5)  // Increased tracking when surprised
} else {
    0.007
};
```

## Rust Implementation

### ClaudeState Changes

```rust
pub struct ClaudeState {
    // ... existing fields ...

    // Drag state tracking
    current_rotation: f32,
    settling_blink_triggered: bool,
    eye_state: EyeState,
}

pub enum EyeState {
    Normal,
    Surprised,
    Relaxed,
}
```

### Key Methods

```rust
impl ClaudeState {
    pub fn start_drag(&mut self) {
        self.placement_mode = PlacementMode::DragPickingUp {
            phase_time: 0.0
        };
        self.attached_window = None;
        self.settling_blink_triggered = false;
    }

    pub fn stop_drag(&mut self) {
        self.placement_mode = PlacementMode::DragSettling {
            phase_time: 0.0,
            target_rotation: 0.0,
        };
        self.placed_position = self.position;
    }

    pub fn update(&mut self, dt: f32) {
        // ... existing update logic ...

        // Advance phase timers and auto-transition
        self.placement_mode = match self.placement_mode {
            PlacementMode::DragPickingUp { phase_time } => {
                let new_time = phase_time + dt;
                if new_time >= Self::PICKUP_DURATION {
                    PlacementMode::DragHolding { hold_time: 0.0 }
                } else {
                    PlacementMode::DragPickingUp { phase_time: new_time }
                }
            }
            PlacementMode::DragHolding { hold_time } => {
                PlacementMode::DragHolding {
                    hold_time: hold_time + dt
                }
            }
            PlacementMode::DragSettling { phase_time, target_rotation } => {
                let new_time = phase_time + dt;
                if new_time >= Self::SETTLE_DURATION {
                    self.current_rotation = 0.0;
                    PlacementMode::Placed
                } else {
                    PlacementMode::DragSettling {
                        phase_time: new_time,
                        target_rotation
                    }
                }
            }
            other => other,
        };

        // Update uniform values based on current state
        self.update_drag_uniforms(dt);
    }

    fn update_drag_uniforms(&mut self, dt: f32) {
        match self.placement_mode {
            PlacementMode::DragPickingUp { phase_time } => {
                // ... implementation from Section 3 ...
            }
            PlacementMode::DragHolding { .. } => {
                // ... implementation from Section 3 ...
            }
            PlacementMode::DragSettling { phase_time, .. } => {
                // ... implementation from Section 3 ...

                // Trigger blink at 0.15s
                if !self.settling_blink_triggered && phase_time >= 0.15 {
                    self.blink.trigger_immediate_blink();
                    self.settling_blink_triggered = true;
                    self.eye_state = EyeState::Relaxed;
                }
            }
            _ => {
                // Neutral state
            }
        }
    }
}
```

### New Easing Functions

```rust
impl Easing {
    pub fn ease_out_back(t: f32) -> f32 {
        const C1: f32 = 1.70158;
        const C3: f32 = C1 + 1.0;
        1.0 + C3 * (t - 1.0).powi(3) + C1 * (t - 1.0).powi(2)
    }
}

fn bounce_curve(t: f32) -> f32 {
    if t < 0.28 {
        lerp(1.0, 0.9, t / 0.28)
    } else if t < 0.57 {
        lerp(0.9, 1.05, (t - 0.28) / 0.29)
    } else {
        lerp(1.05, 1.0, (t - 0.57) / 0.43)
    }
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}
```

### BlinkController Extension

```rust
impl BlinkController {
    pub fn trigger_immediate_blink(&mut self) {
        self.state = BlinkState::Closing;
        self.timer = Self::BLINK_DURATION / 4.0;
    }
}
```

## Testing Strategy

1. **Visual validation**: Pickup/drag/drop cycle feels smooth and natural
2. **Timing check**: Animations complete in expected durations
3. **State integrity**: No stuck states or missed transitions
4. **Expression timing**: Blink triggers at correct moment during settle
5. **Edge cases**:
   - Rapid pickup/drop cycles
   - Dragging at high velocity
   - Window selection cancellation during drag

## Success Criteria

- [ ] Pickup feels responsive (squash/stretch visible, eyes widen)
- [ ] Holding shows subtle tilt and trailing
- [ ] Putdown has satisfying bounce with single overshoot
- [ ] Eyes transition naturally through expressions
- [ ] No visual glitches or state machine bugs
- [ ] Physics feel gentle and controlled (not chaotic)

## Future Enhancements (Out of Scope)

- Particle effects on pickup/putdown
- Multiple bounce cycles for bigger drops
- Rotation momentum that continues briefly after release
- Different expressions based on hold duration
- Idle animation variety when placed
