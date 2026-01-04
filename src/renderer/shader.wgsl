// Claude asterisk shader - cute animated mascot
// Matches the HTML/WebGL reference implementation

struct Uniforms {
    resolution: vec2<f32>,       // offset 0
    cursor_pos: vec2<f32>,       // offset 8 (mascot position)
    time: f32,                   // offset 16
    _pad0: f32,                  // offset 20 (alignment padding)
    mouse_pos: vec2<f32>,        // offset 24 (actual cursor position for eye tracking)
    velocity: vec2<f32>,         // offset 32
    hover_amount: f32,           // offset 40
    blink_amount: f32,           // offset 44
    poke_time: f32,              // offset 48
    alpha: f32,                  // offset 52
    scale: f32,                  // offset 56
    outline_amount: f32,         // offset 60 (0.0 to 1.0, animated)
    translucent_amount: f32,     // offset 64 (0.0 to 1.0, animated)
    pickup_phase: f32,           // offset 68 (0.0-1.0 during pickup, -1.0 otherwise)
    settling_phase: f32,         // offset 72 (0.0-1.0 during settling, -1.0 otherwise)
    rotation: f32,               // offset 76 (mascot rotation in radians)
    eye_scale_override: f32,     // offset 80 (eye size multiplier)
    mood: f32,                   // offset 84 (0=Neutral, 1=Happy, 2=Curious, 3=Concerned, 4=Excited)
    squash_stretch: vec2<f32>,   // offset 88 (XY scale for deformation)
    bubble_visible: f32,         // offset 96 (speech bubble visibility)
    bubble_time: f32,            // offset 100 (speech bubble animation time)
    menu_open: f32,              // offset 104 (menu visibility)
    menu_time: f32,              // offset 108 (menu animation time)
    menu_hovered: f32,           // offset 112 (hovered item: 0=none,1=chat,2=settings,3=close)
    chat_active: f32,            // offset 116 (chat input mode)
    input_length: f32,           // offset 120 (text length indicator)
    chat_waiting: f32,           // offset 124 (waiting for response)
    cursor_time: f32,            // offset 128 (cursor blink time)
    _pad3: vec4<f32>,            // offset 144 (aligned), size 16 -> total 160
}

// Mood constants
const MOOD_NEUTRAL: f32 = 0.0;
const MOOD_HAPPY: f32 = 1.0;
const MOOD_CURIOUS: f32 = 2.0;
const MOOD_CONCERNED: f32 = 3.0;
const MOOD_EXCITED: f32 = 4.0;

@group(0) @binding(0)
var<uniform> u: Uniforms;

struct VertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
}

const PI: f32 = 3.14159265359;
const NUM_SPOKES: i32 = 20;

// Rotation matrix
fn rot(a: f32) -> mat2x2<f32> {
    let c = cos(a);
    let s = sin(a);
    return mat2x2<f32>(c, -s, s, c);
}

// Spoke SDF
fn sd_spoke(p: vec2<f32>, len: f32, width1: f32, width2: f32) -> f32 {
    let t = clamp(p.y / len, 0.0, 1.0);
    let w = mix(width1, width2, t);
    var q = p;
    q.y -= clamp(p.y, 0.0, len);
    return length(q) - w;
}

// Circle SDF
fn sd_circle(p: vec2<f32>, r: f32) -> f32 {
    return length(p) - r;
}

// Smooth minimum
fn smin(a: f32, b: f32, k: f32) -> f32 {
    let h = clamp(0.5 + 0.5 * (b - a) / k, 0.0, 1.0);
    return mix(b, a, h) - k * h * (1.0 - h);
}

@vertex
fn vs_main(@builtin(vertex_index) vertex_index: u32) -> VertexOutput {
    var positions = array<vec2<f32>, 6>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>( 1.0, -1.0),
        vec2<f32>( 1.0,  1.0),
        vec2<f32>(-1.0, -1.0),
        vec2<f32>( 1.0,  1.0),
        vec2<f32>(-1.0,  1.0),
    );

    var out: VertexOutput;
    out.position = vec4<f32>(positions[vertex_index], 0.0, 1.0);
    out.uv = positions[vertex_index] * 0.5 + 0.5;
    out.uv.y = 1.0 - out.uv.y;
    return out;
}

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    let min_res = min(u.resolution.x, u.resolution.y);
    let uv = (in.uv * u.resolution - 0.5 * u.resolution) / min_res;

    let t = u.time;
    let hover_excitement = u.hover_amount;

    // Determine mood influence (needed early for animations)
    let is_concerned = step(2.5, u.mood) * step(u.mood, 3.5);  // mood == 3
    let is_happy = step(0.5, u.mood) * step(u.mood, 1.5);      // mood == 1
    let is_curious = step(1.5, u.mood) * step(u.mood, 2.5);    // mood == 2
    let is_excited = step(3.5, u.mood);                         // mood >= 4

    // Center follows cursor
    let center = (u.cursor_pos - 0.5 * u.resolution) / min_res;
    var p = (uv - center) * (2.0 / u.scale);  // Apply user-configurable scale

    // 1. Apply state-based rotation (drag tilt)
    p = rot(u.rotation) * p;

    // 2. Apply state-based squash/stretch (pickup/settle animations)
    p.x /= u.squash_stretch.x;
    p.y /= u.squash_stretch.y;

    // 3. Squash and stretch based on velocity (subtle, existing)
    let speed = length(u.velocity) * 0.0003;
    var vel_dir = u.velocity + vec2<f32>(0.001, 0.0);
    vel_dir = normalize(vel_dir);
    let stretch = 1.0 + speed * 0.1;
    let squash = 1.0 / sqrt(stretch);

    // Apply velocity squash/stretch in velocity direction
    let vel_angle = atan2(vel_dir.y, vel_dir.x);
    p = rot(-vel_angle) * p;
    p.x /= stretch;
    p.y /= squash;
    p = rot(vel_angle) * p;

    // Breathing - more pronounced when hovering or excited
    let breathe_speed = 1.5 + hover_excitement * 1.5 + is_excited * 2.0;
    let breathe_amt = 0.02 + hover_excitement * 0.015 + is_excited * 0.02;
    let breathe = 1.0 + sin(t * breathe_speed) * breathe_amt;
    p /= breathe;

    // Mood-based movement (gentle but visible)
    // Concerned: slight nervous tremor
    if (is_concerned > 0.0) {
        let shake_x = sin(t * 10.0) * 0.002 * is_concerned;
        let shake_y = cos(t * 8.0) * 0.0015 * is_concerned;
        p += vec2<f32>(shake_x, shake_y);
    }
    // Excited: gentle bounce
    if (is_excited > 0.0) {
        let bounce = abs(sin(t * 4.0)) * 0.004 * is_excited;
        p.y += bounce;
    }
    // Happy: subtle sway
    if (is_happy > 0.0) {
        let sway = sin(t * 2.0) * 0.003 * is_happy;
        p.x += sway;
    }

    // Eye look direction (toward actual mouse cursor)
    let mouse_center = (u.mouse_pos - 0.5 * u.resolution) / min_res;
    let look_dir_world = mouse_center - center;
    let look_distance = length(look_dir_world);

    // Normalize or use zero vector if too close
    var look_dir: vec2<f32>;
    if (look_distance > 0.01) {
        look_dir = normalize(look_dir_world);
    } else {
        look_dir = vec2<f32>(0.0, 0.0);
    }

    // === ASTERISK SPOKES ===
    var d: f32 = 1000.0;

    let spoke_width = 0.016;
    let core_radius = 0.048;
    let wiggle_amt = 0.025 + hover_excitement * 0.02;

    for (var i: i32 = 0; i < NUM_SPOKES; i++) {
        let fi = f32(i);
        var angle = fi * 2.0 * PI / f32(NUM_SPOKES);

        // Varying lengths
        let length_mod = 0.65 + 0.35 * sin(fi * 2.3 + 0.7);
        var spoke_len = 0.12 * length_mod;

        // Wobble
        let wobble_speed = 1.5 + hover_excitement * 0.8;
        let wobble = sin(t * wobble_speed + fi * 0.7) * (0.008 + hover_excitement * 0.006);
        spoke_len += wobble;

        let angle_wobble = sin(t * 1.2 + fi * 1.4) * wiggle_amt;
        angle += angle_wobble;

        var sp = rot(-angle) * p;
        sp.y -= core_radius;

        let base_w = spoke_width * (1.0 + sin(t * 0.9 + fi) * 0.12);
        let tip_w = base_w * 0.35;

        let spoke = sd_spoke(sp, spoke_len, base_w, tip_w);
        d = smin(d, spoke, 0.014);
    }

    // Core
    let core = sd_circle(p, core_radius);
    d = smin(d, core, 0.022);

    // === COLORS ===
    let claude_orange = vec3<f32>(0.851, 0.467, 0.341);
    let claude_orange_light = vec3<f32>(0.95, 0.6, 0.5);

    // Mood-based color tints (more visible)
    let concerned_tint = vec3<f32>(0.95, 0.4, 0.5);   // Pinkish worried
    let happy_tint = vec3<f32>(1.0, 0.65, 0.3);       // Warm golden
    let curious_tint = vec3<f32>(0.75, 0.5, 0.7);     // Purple curious
    let excited_tint = vec3<f32>(1.0, 0.5, 0.3);      // Bright warm

    // Blend base color based on mood (stronger)
    var base_color = claude_orange;
    base_color = mix(base_color, concerned_tint, is_concerned * 0.35);
    base_color = mix(base_color, happy_tint, is_happy * 0.3);
    base_color = mix(base_color, curious_tint, is_curious * 0.25);
    base_color = mix(base_color, excited_tint, is_excited * 0.35);

    var col = vec3<f32>(0.0);
    var alpha: f32 = 0.0;

    // Outer glow (subtle, enhanced by mood)
    let mood_glow_boost = is_happy * 0.1 + is_excited * 0.15 + is_concerned * 0.05;
    var glow = exp(-d * 10.0) * (0.3 + mood_glow_boost);
    glow += exp(-d * 25.0) * 0.2;
    col += base_color * glow;
    alpha += glow * 0.5;

    // Excited/happy extra glow
    let excitement_factor = hover_excitement + is_excited * 0.4 + is_happy * 0.2;
    if (excitement_factor > 0.0) {
        let excited_glow = exp(-d * 6.0) * 0.12 * excitement_factor;
        col += claude_orange_light * excited_glow;
        alpha += excited_glow * 0.25;
    }

    // Concerned subtle pulse (gentle worry indicator)
    if (is_concerned > 0.0) {
        let worry_pulse = sin(t * 1.5) * 0.5 + 0.5;
        let worry_glow = exp(-d * 12.0) * 0.06 * worry_pulse * is_concerned;
        col += concerned_tint * worry_glow;
    }

    // Main shape
    let shape = 1.0 - smoothstep(-0.002, 0.003, d);
    col = mix(col, base_color, shape);
    alpha = mix(alpha, 1.0, shape);

    // Inner gradient for depth
    let inner_grad = smoothstep(0.15, 0.0, length(p));
    col = mix(col, claude_orange_light, inner_grad * 0.15 * shape);

    // === CUTE EYES ===
    let eye_spacing = 0.024;
    let eye_y = 0.007;
    let eye_radius = 0.020;
    let pupil_radius = 0.011;

    // Eye positions with mood-based offset
    let concerned_droop = is_concerned * 0.004;
    let excited_bounce = is_excited * sin(t * 5.0) * 0.002;
    let curious_lift = is_curious * 0.002;
    let left_eye_pos = vec2<f32>(-eye_spacing + is_concerned * 0.002, eye_y - concerned_droop + excited_bounce + curious_lift);
    let right_eye_pos = vec2<f32>(eye_spacing - is_concerned * 0.002, eye_y - concerned_droop + excited_bounce + curious_lift);

    // Pupils follow cursor
    let max_pupil_move = 0.007;
    let pupil_offset = look_dir * max_pupil_move;

    // Mood-based eye adjustments
    var mood_eye_scale = 1.0;
    mood_eye_scale += is_curious * 0.2;    // 20% bigger when curious
    mood_eye_scale += is_excited * 0.25;   // 25% bigger when excited
    mood_eye_scale -= is_concerned * 0.15; // 15% smaller when concerned

    // Eye scale combines excitement, mood, and state override
    let excitement_scale = 1.0 + hover_excitement * 0.15;
    let combined_scale = excitement_scale * u.eye_scale_override * mood_eye_scale;
    let this_eye_radius = eye_radius * combined_scale;
    let this_pupil_radius = pupil_radius * combined_scale;

    // Blink (use uniform or compute)
    var blink = u.blink_amount;

    // Happy squint - eyes narrow slightly
    let happy_squint = is_happy * 0.3;
    blink *= (1.0 - happy_squint);

    // Curious eyes stay a bit wider
    if (is_curious > 0.0) {
        blink *= 1.0 + is_curious * 0.15;
    }

    // Concerned: slight asymmetry (worried look)
    var left_blink = blink;
    var right_blink = blink;
    if (is_concerned > 0.0) {
        left_blink *= 1.0 - is_concerned * 0.2;
        right_blink *= 1.0 - is_concerned * 0.1;
    }

    // Happy squint when hovering (existing behavior)
    if (hover_excitement > 0.0) {
        let hover_squint = hover_excitement * (0.5 + 0.5 * sin(t * 3.0)) * 0.3;
        left_blink *= (1.0 - hover_squint);
        right_blink *= (1.0 - hover_squint);
    }

    // Eye whites (using per-eye blink for mood asymmetry)
    var left_eye_p = p - left_eye_pos;
    var right_eye_p = p - right_eye_pos;
    left_eye_p.y /= max(left_blink, 0.08);
    right_eye_p.y /= max(right_blink, 0.08);

    let left_eye_d = sd_circle(left_eye_p, this_eye_radius);
    let right_eye_d = sd_circle(right_eye_p, this_eye_radius);

    let eye_white_l = (1.0 - smoothstep(-0.002, 0.003, left_eye_d)) * shape;
    let eye_white_r = (1.0 - smoothstep(-0.002, 0.003, right_eye_d)) * shape;

    col = mix(col, vec3<f32>(1.0), eye_white_l);
    col = mix(col, vec3<f32>(1.0), eye_white_r);

    // Pupils (using per-eye blink for mood asymmetry)
    var left_pupil_p = p - left_eye_pos - pupil_offset;
    var right_pupil_p = p - right_eye_pos - pupil_offset;
    left_pupil_p.y /= max(left_blink, 0.08);
    right_pupil_p.y /= max(right_blink, 0.08);

    let left_pupil_d = sd_circle(left_pupil_p, this_pupil_radius);
    let right_pupil_d = sd_circle(right_pupil_p, this_pupil_radius);

    let pupil_l = (1.0 - smoothstep(-0.002, 0.003, left_pupil_d)) * eye_white_l;
    let pupil_r = (1.0 - smoothstep(-0.002, 0.003, right_pupil_d)) * eye_white_r;

    let pupil_color = vec3<f32>(0.15, 0.1, 0.18);
    col = mix(col, pupil_color, pupil_l);
    col = mix(col, pupil_color, pupil_r);

    // Highlights - two per eye for extra cuteness
    let hl_off1 = vec2<f32>(-0.005, 0.006);
    let hl_off2 = vec2<f32>(0.003, -0.003);

    let hl_l1 = sd_circle(p - left_eye_pos - pupil_offset + hl_off1, 0.004);
    let hl_r1 = sd_circle(p - right_eye_pos - pupil_offset + hl_off1, 0.004);
    let hl_l2 = sd_circle(p - left_eye_pos - pupil_offset + hl_off2, 0.002);
    let hl_r2 = sd_circle(p - right_eye_pos - pupil_offset + hl_off2, 0.002);

    let highlight_l1 = (1.0 - smoothstep(-0.001, 0.002, hl_l1)) * pupil_l;
    let highlight_r1 = (1.0 - smoothstep(-0.001, 0.002, hl_r1)) * pupil_r;
    let highlight_l2 = (1.0 - smoothstep(-0.001, 0.002, hl_l2)) * pupil_l;
    let highlight_r2 = (1.0 - smoothstep(-0.001, 0.002, hl_r2)) * pupil_r;

    col = mix(col, vec3<f32>(1.0), highlight_l1);
    col = mix(col, vec3<f32>(1.0), highlight_r1);
    col = mix(col, vec3<f32>(1.0), highlight_l2 * 0.7);
    col = mix(col, vec3<f32>(1.0), highlight_r2 * 0.7);

    // Blush - mood and hover based (subtle)
    let blush_intensity = hover_excitement * 0.25 + is_happy * 0.25 + is_excited * 0.35 + is_concerned * 0.1;
    if (blush_intensity > 0.0) {
        let left_cheek = vec2<f32>(-0.045, -0.012);
        let right_cheek = vec2<f32>(0.045, -0.012);
        let blush_l = exp(-length(p - left_cheek) * 40.0);
        let blush_r = exp(-length(p - right_cheek) * 40.0);
        // Concerned blush is more muted
        var blush_color = vec3<f32>(1.0, 0.5, 0.55);
        blush_color = mix(blush_color, vec3<f32>(0.9, 0.5, 0.55), is_concerned);
        col = mix(col, blush_color, (blush_l + blush_r) * blush_intensity * shape);
    }

    // Poke reaction - bounce effect
    if (u.poke_time >= 0.0 && u.poke_time < 0.5) {
        let poke_t = u.poke_time / 0.5;
        let bounce = sin(poke_t * PI) * 0.02 * (1.0 - poke_t);
        // Could apply additional visual effect here
    }

    // Hover outline - bright ring around mascot when pointer is over it
    if (u.outline_amount > 0.01) {
        // Create an outline by checking if we're near the edge of the shape
        let outline_thickness = 0.012;
        let outline_inner = smoothstep(0.0, 0.004, d);
        let outline_outer = 1.0 - smoothstep(outline_thickness, outline_thickness + 0.004, d);
        let outline_strength = outline_inner * outline_outer;

        // Pulsing effect for visibility (subtle)
        let pulse = 0.5 + 0.2 * sin(t * 3.0);
        let outline_color = vec3<f32>(0.9, 0.7, 1.0); // Soft purple/white
        col = mix(col, outline_color, outline_strength * pulse * 0.3 * u.outline_amount);
        alpha = max(alpha, outline_strength * pulse * 0.4 * u.outline_amount);
    }

    // Apply global alpha
    alpha *= u.alpha;

    // Make translucent when in picking mode (dragging + shift)
    if (u.translucent_amount > 0.01) {
        // Fade from opaque (1.0) to 40% opacity (0.4) based on transition
        let target_opacity = mix(1.0, 0.4, u.translucent_amount);
        alpha *= target_opacity;
    }

    // === SPEECH BUBBLE - compact glass style ===
    if (u.bubble_visible > 0.5) {
        // Compact bubble centered below mascot
        let bubble_center = center + vec2<f32>(0.0, -0.048);
        let bubble_p = uv - bubble_center;

        // Smaller dimensions
        let bubble_width = 0.038;
        let bubble_height = 0.012;
        let bubble_radius = 0.007;

        // Rounded rectangle SDF
        let bq = abs(bubble_p) - vec2<f32>(bubble_width - bubble_radius, bubble_height - bubble_radius);
        let bubble_d = length(max(bq, vec2<f32>(0.0))) + min(max(bq.x, bq.y), 0.0) - bubble_radius;

        // Small tail pointing up to mascot
        let tail_p = bubble_p - vec2<f32>(0.0, bubble_height + 0.002);
        let tail_d = max(abs(tail_p.x) * 2.5 - tail_p.y, tail_p.y - 0.005);

        let speech_d = min(bubble_d, tail_d);

        // Fade in
        let bubble_fade = clamp(u.bubble_time * 8.0, 0.0, 1.0);

        let bubble_shape = 1.0 - smoothstep(-0.001, 0.001, speech_d);

        // Shadow
        let bsh_p = bubble_p - vec2<f32>(0.002, -0.002);
        let bsh_q = abs(bsh_p) - vec2<f32>(bubble_width - bubble_radius, bubble_height - bubble_radius);
        let bsh_d = length(max(bsh_q, vec2<f32>(0.0))) + min(max(bsh_q.x, bsh_q.y), 0.0) - bubble_radius;
        let bubble_shadow = exp(-max(bsh_d, 0.0) * 100.0) * 0.15;
        col = mix(col, vec3<f32>(0.0), bubble_shadow * bubble_fade * (1.0 - bubble_shape));

        // Dark glass
        let bubble_glass = vec3<f32>(0.08, 0.07, 0.1);
        col = mix(col, bubble_glass, bubble_shape * bubble_fade * 0.8);
        alpha = mix(alpha, 0.9, bubble_shape * bubble_fade);

        // Top highlight
        let bub_hl = exp(-(bubble_p.y - bubble_height + bubble_radius) * 180.0) * bubble_shape;
        col = mix(col, vec3<f32>(0.25, 0.22, 0.3), bub_hl * 0.3 * bubble_fade);

        // Border glow
        let bub_border = exp(-abs(bubble_d) * 250.0) * 0.1;
        col = mix(col, vec3<f32>(0.5, 0.4, 0.6), bub_border * bubble_fade);

        // Animated dots - smaller
        let dot_spacing = 0.009;
        for (var i = 0; i < 3; i++) {
            let dot_x = bubble_center.x + (f32(i) - 1.0) * dot_spacing;
            let dot_delay = f32(i) * 0.1;
            let dot_bounce = sin(max(0.0, u.bubble_time * 6.0 - dot_delay)) * 0.0015;
            let dot_pos = vec2<f32>(dot_x, bubble_center.y + dot_bounce);

            let dot_d = length(uv - dot_pos) - 0.002;
            let dot_shape = 1.0 - smoothstep(-0.001, 0.001, dot_d);
            col = mix(col, vec3<f32>(0.6, 0.55, 0.7), dot_shape * bubble_fade * bubble_shape);
        }
    }

    // === RIGHT-CLICK MENU - macOS glass pills ===
    if (u.menu_open > 0.5) {
        let menu_fade = clamp(u.menu_time * 10.0, 0.0, 1.0);
        let bounce = 1.0 + sin(menu_fade * 3.14159) * 0.08; // Subtle bounce

        // Menu positioned to the right of mascot - more padding
        let menu_base = center + vec2<f32>(0.075, 0.0);

        // Button parameters - floating glass circles
        let pill_radius = 0.0125 * bounce;
        let pill_spacing = 0.032;

        // === BACKGROUND PANEL ===
        let panel_p = uv - menu_base;
        let panel_size = vec2<f32>(0.038, 0.022);
        let panel_radius = 0.012;
        let panel_q = abs(panel_p) - (panel_size - vec2<f32>(panel_radius));
        let panel_d = length(max(panel_q, vec2<f32>(0.0))) + min(max(panel_q.x, panel_q.y), 0.0) - panel_radius;

        let panel_shape = 1.0 - smoothstep(-0.001, 0.001, panel_d);

        // Panel shadow
        let panel_shadow_p = panel_p - vec2<f32>(0.003, -0.004);
        let panel_shadow_q = abs(panel_shadow_p) - (panel_size - vec2<f32>(panel_radius));
        let panel_shadow_d = length(max(panel_shadow_q, vec2<f32>(0.0))) + min(max(panel_shadow_q.x, panel_shadow_q.y), 0.0) - panel_radius;
        let panel_shadow = exp(-max(panel_shadow_d, 0.0) * 60.0) * 0.25;
        col = mix(col, vec3<f32>(0.0), panel_shadow * menu_fade * (1.0 - panel_shape));

        // Frosted glass panel
        let panel_glass = vec3<f32>(0.12, 0.11, 0.14);
        col = mix(col, panel_glass, panel_shape * menu_fade * 0.7);
        alpha = mix(alpha, 0.75, panel_shape * menu_fade);

        // Panel top highlight
        let panel_highlight = exp(-(panel_p.y - panel_size.y + panel_radius) * 100.0) * panel_shape;
        col = mix(col, vec3<f32>(0.3, 0.28, 0.35), panel_highlight * 0.3 * menu_fade);

        // Subtle border
        let panel_border = exp(-abs(panel_d) * 150.0) * 0.15;
        col = mix(col, vec3<f32>(0.4, 0.38, 0.45), panel_border * menu_fade);

        // Two floating glass pills
        let chat_pos = menu_base + vec2<f32>(-pill_spacing * 0.5, 0.0);
        let close_pos = menu_base + vec2<f32>(pill_spacing * 0.5, 0.0);

        let chat_hovered = step(0.5, u.menu_hovered) * step(u.menu_hovered, 1.5);
        let close_hovered = step(2.5, u.menu_hovered);

        // === CHAT PILL ===
        let chat_p = uv - chat_pos;
        let chat_d = length(chat_p) - pill_radius;

        // Glass pill shape
        let chat_pill = 1.0 - smoothstep(-0.001, 0.001, chat_d);

        // macOS frosted glass - light with high transparency
        let glass_base = vec3<f32>(0.95, 0.95, 0.97);
        let glass_tint = vec3<f32>(0.85, 0.88, 0.95);

        // Gradient across pill for depth
        let chat_grad = (chat_p.y / pill_radius) * 0.5 + 0.5;
        var chat_glass = mix(glass_tint, glass_base, chat_grad);

        // Hover: subtle purple tint
        chat_glass = mix(chat_glass, vec3<f32>(0.9, 0.85, 1.0), chat_hovered * 0.4);

        // Apply glass with transparency
        col = mix(col, chat_glass, chat_pill * menu_fade * 0.55);
        alpha = mix(alpha, 0.85, chat_pill * menu_fade);

        // Soft shadow underneath
        let chat_shadow_d = length(chat_p - vec2<f32>(0.002, -0.003)) - pill_radius * 1.1;
        let chat_shadow = exp(-max(chat_shadow_d, 0.0) * 100.0) * 0.2;
        col = mix(col, vec3<f32>(0.0), chat_shadow * menu_fade * (1.0 - chat_pill));

        // Inner highlight at top
        let chat_highlight = exp(-(chat_p.y - pill_radius * 0.6) * 120.0) * chat_pill;
        col = mix(col, vec3<f32>(1.0), chat_highlight * 0.4 * menu_fade);

        // Chat icon - simple speech bubble outline
        let ci_p = chat_p * 2.2;
        let bubble_outer = length(ci_p) - 0.012;
        let bubble_inner = length(ci_p) - 0.007;
        let bubble_ring = max(bubble_outer, -bubble_inner);
        let tail_p = ci_p - vec2<f32>(0.008, -0.01);
        let tail = length(tail_p) - 0.004;
        let chat_icon_d = min(bubble_ring, tail);
        let chat_icon = 1.0 - smoothstep(-0.001, 0.002, chat_icon_d);
        let icon_col = mix(vec3<f32>(0.3, 0.3, 0.4), vec3<f32>(0.5, 0.3, 0.7), chat_hovered);
        col = mix(col, icon_col, chat_icon * chat_pill * menu_fade * 0.9);

        // === CLOSE PILL ===
        let close_p = uv - close_pos;
        let close_d = length(close_p) - pill_radius;
        let close_pill = 1.0 - smoothstep(-0.001, 0.001, close_d);

        // Glass with slight warm tint on hover
        let close_grad = (close_p.y / pill_radius) * 0.5 + 0.5;
        var close_glass = mix(glass_tint, glass_base, close_grad);
        close_glass = mix(close_glass, vec3<f32>(1.0, 0.9, 0.9), close_hovered * 0.3);

        col = mix(col, close_glass, close_pill * menu_fade * 0.55);
        alpha = mix(alpha, 0.85, close_pill * menu_fade);

        // Shadow
        let close_shadow_d = length(close_p - vec2<f32>(0.002, -0.003)) - pill_radius * 1.1;
        let close_shadow = exp(-max(close_shadow_d, 0.0) * 100.0) * 0.2;
        col = mix(col, vec3<f32>(0.0), close_shadow * menu_fade * (1.0 - close_pill));

        // Highlight
        let close_highlight = exp(-(close_p.y - pill_radius * 0.6) * 120.0) * close_pill;
        col = mix(col, vec3<f32>(1.0), close_highlight * 0.4 * menu_fade);

        // X icon - clean lines
        let xi_p = close_p * 2.5;
        let x_d1 = abs(xi_p.x + xi_p.y) - 0.0018;
        let x_d2 = abs(xi_p.x - xi_p.y) - 0.0018;
        let x_bound = max(abs(xi_p.x), abs(xi_p.y)) - 0.009;
        let x_d = max(min(x_d1, x_d2), x_bound);
        let x_icon = 1.0 - smoothstep(-0.001, 0.001, x_d);
        let x_col = mix(vec3<f32>(0.35, 0.3, 0.3), vec3<f32>(0.8, 0.3, 0.35), close_hovered);
        col = mix(col, x_col, x_icon * close_pill * menu_fade * 0.9);

        // === CHAT INPUT MODE - compact pill ===
        if (u.chat_active > 0.5) {
            // Small input pill below the menu
            let input_center = menu_base + vec2<f32>(0.0, -0.042);
            let input_w = 0.042;
            let input_h = 0.01;
            let input_r = 0.006;
            let input_p = uv - input_center;
            let input_q = abs(input_p) - vec2<f32>(input_w - input_r, input_h - input_r);
            let input_d = length(max(input_q, vec2<f32>(0.0))) + min(max(input_q.x, input_q.y), 0.0) - input_r;

            let input_shape = 1.0 - smoothstep(-0.001, 0.001, input_d);

            // Shadow
            let inp_sh_p = input_p - vec2<f32>(0.002, -0.002);
            let inp_sh_q = abs(inp_sh_p) - vec2<f32>(input_w - input_r, input_h - input_r);
            let inp_sh_d = length(max(inp_sh_q, vec2<f32>(0.0))) + min(max(inp_sh_q.x, inp_sh_q.y), 0.0) - input_r;
            let inp_shadow = exp(-max(inp_sh_d, 0.0) * 100.0) * 0.15;
            col = mix(col, vec3<f32>(0.0), inp_shadow * menu_fade * (1.0 - input_shape));

            // Dark input field
            let input_bg = vec3<f32>(0.05, 0.04, 0.07);
            col = mix(col, input_bg, input_shape * menu_fade * 0.85);
            alpha = mix(alpha, 0.9, input_shape * menu_fade);

            // Subtle border
            let inp_border = exp(-abs(input_d) * 200.0) * 0.15;
            col = mix(col, vec3<f32>(0.4, 0.35, 0.5), inp_border * menu_fade);

            // Blinking cursor - thin line
            let cursor_blink = step(0.5, fract(u.cursor_time * 2.0));
            let cursor_x = input_center.x - input_w + 0.006 + min(u.input_length * 0.003, input_w * 1.6);
            let cursor_p = uv - vec2<f32>(cursor_x, input_center.y);
            let cursor_d = max(abs(cursor_p.x) - 0.0008, abs(cursor_p.y) - 0.006);
            let cursor_shape = 1.0 - smoothstep(-0.001, 0.001, cursor_d);
            col = mix(col, vec3<f32>(0.8, 0.7, 0.95), cursor_shape * cursor_blink * menu_fade * input_shape);

            // Text dots - smaller
            let chars_to_show = min(u.input_length, 10.0);
            for (var ci = 0; ci < 10; ci++) {
                if (f32(ci) < chars_to_show) {
                    let char_x = input_center.x - input_w + 0.007 + f32(ci) * 0.006;
                    let char_d = length(uv - vec2<f32>(char_x, input_center.y)) - 0.0018;
                    let char_shape = 1.0 - smoothstep(-0.001, 0.001, char_d);
                    col = mix(col, vec3<f32>(0.7, 0.65, 0.8), char_shape * menu_fade * input_shape);
                }
            }

            // Waiting spinner - smaller
            if (u.chat_waiting > 0.5) {
                for (var wi = 0; wi < 3; wi++) {
                    let wait_angle = t * 5.0 + f32(wi) * 2.094;
                    let wait_pos = input_center + vec2<f32>(cos(wait_angle) * 0.01, sin(wait_angle) * 0.005);
                    let wait_d = length(uv - wait_pos) - 0.002;
                    let wait_shape = 1.0 - smoothstep(-0.001, 0.001, wait_d);
                    col = mix(col, vec3<f32>(0.6, 0.45, 0.8), wait_shape * menu_fade * input_shape);
                }
            }
        }
    }

    return vec4<f32>(col * alpha, alpha);
}
