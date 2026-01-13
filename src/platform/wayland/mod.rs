//! Wayland platform implementation using winit with layer-shell support

use crate::ai::AiOrchestrator;
use crate::config::Config;
use crate::core::{AttachmentTarget, ClaudeState, MenuItem, Vec2};
use crate::input::{kwin_window_picker, TmuxMonitor, WindowInfo};
use crate::renderer::{TextRenderer, Uniforms};
use anyhow::Result;
use std::collections::HashMap;
use std::sync::mpsc;
use std::sync::Arc;
use std::thread;
use std::time::Instant;
use tokio::runtime::Handle;
use winit::{
    application::ApplicationHandler,
    dpi::PhysicalSize,
    event::{ButtonSource, ElementState, Modifiers, MouseButton, WindowEvent},
    event_loop::{ActiveEventLoop, EventLoop},
    keyboard::{Key, NamedKey},
    window::{Window, WindowAttributes, WindowId},
};

#[cfg(target_os = "linux")]
use winit::platform::wayland::{
    ActiveEventLoopExtWayland, Anchor, KeyboardInteractivity, Layer, WindowAttributesWayland,
    Window as WaylandWindow,
};

/// Wayland platform using winit with layer-shell
pub struct WaylandPlatform {
    config: Config,
}

impl WaylandPlatform {
    pub fn new(config: &Config) -> Result<Self> {
        Ok(Self {
            config: config.clone(),
        })
    }

    pub fn run(self) -> Result<()> {
        // Create a tokio runtime for async operations (API calls)
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()?;
        let tokio_handle = runtime.handle().clone();

        let event_loop = EventLoop::new()?;
        let mut app = WaylandApp::new(self.config, tokio_handle);
        event_loop.run_app(&mut app)?;
        Ok(())
    }
}

struct RenderState {
    surface: wgpu::Surface<'static>,
    surface_config: wgpu::SurfaceConfiguration,
    device: wgpu::Device,
    queue: wgpu::Queue,
    pipeline: wgpu::RenderPipeline,
    uniform_buffer: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
    text_renderer: TextRenderer,
}

struct WindowState {
    window: Arc<dyn Window>,
    render_state: Option<RenderState>,
    width: u32,
    height: u32,
}

struct WaylandApp {
    config: Config,
    windows: HashMap<WindowId, WindowState>,
    claude_state: Option<ClaudeState>,
    pointer_x: f64,
    pointer_y: f64,
    is_hovering: bool,
    last_frame: Instant,
    running: bool,
    modifiers: Modifiers,
    window_picker_rx: Option<mpsc::Receiver<WindowInfo>>,
    tmux_monitor: TmuxMonitor,
    last_tmux_refresh: Instant,
    ai_orchestrator: AiOrchestrator,
    tokio_handle: Handle,
}

impl WaylandApp {
    fn new(config: Config, tokio_handle: Handle) -> Self {
        let ai_orchestrator = AiOrchestrator::with_config(&config.ai);
        Self {
            config,
            windows: HashMap::new(),
            claude_state: None,
            pointer_x: 0.0,
            pointer_y: 0.0,
            is_hovering: false,
            last_frame: Instant::now(),
            running: true,
            modifiers: Modifiers::default(),
            window_picker_rx: None,
            tmux_monitor: TmuxMonitor::new(),
            last_tmux_refresh: Instant::now(),
            ai_orchestrator,
            tokio_handle,
        }
    }

    /// Start window picker in a background thread
    fn start_window_picker(&mut self) {
        let (tx, rx) = mpsc::channel();
        self.window_picker_rx = Some(rx);

        // Run in background thread to not block the event loop
        thread::spawn(move || {
            // Get window at cursor position immediately
            if let Some(info) = kwin_window_picker::pick_window() {
                let _ = tx.send(info);
            }
        });
    }

    fn create_render_state(window: Arc<dyn Window>, width: u32, height: u32) -> Option<RenderState> {
        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor {
            backends: wgpu::Backends::VULKAN | wgpu::Backends::GL,
            ..Default::default()
        });

        let surface = instance.create_surface(window.clone()).ok()?;

        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::LowPower,
            compatible_surface: Some(&surface),
            force_fallback_adapter: false,
        }))?;

        tracing::info!(adapter = adapter.get_info().name, "Selected GPU adapter");

        let (device, queue) = pollster::block_on(adapter.request_device(
            &wgpu::DeviceDescriptor {
                label: Some("mascots"),
                required_features: wgpu::Features::empty(),
                required_limits: wgpu::Limits::default(),
                memory_hints: wgpu::MemoryHints::Performance,
            },
            None,
        ))
        .ok()?;

        let caps = surface.get_capabilities(&adapter);
        let format = caps
            .formats
            .iter()
            .find(|f| f.is_srgb())
            .copied()
            .unwrap_or(caps.formats[0]);

        let alpha_mode = if caps.alpha_modes.contains(&wgpu::CompositeAlphaMode::PreMultiplied) {
            wgpu::CompositeAlphaMode::PreMultiplied
        } else if caps.alpha_modes.contains(&wgpu::CompositeAlphaMode::PostMultiplied) {
            wgpu::CompositeAlphaMode::PostMultiplied
        } else {
            caps.alpha_modes[0]
        };

        let surface_config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            width,
            height,
            present_mode: wgpu::PresentMode::AutoVsync,
            alpha_mode,
            view_formats: vec![],
            desired_maximum_frame_latency: 2,
        };
        surface.configure(&device, &surface_config);

        // Create shader and pipeline
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Claude Shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("../../renderer/shader.wgsl").into()),
        });

        let uniform_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Uniforms"),
            size: std::mem::size_of::<Uniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Bind Group Layout"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });

        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Bind Group"),
            layout: &bind_group_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform_buffer.as_entire_binding(),
            }],
        });

        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Pipeline Layout"),
            bind_group_layouts: &[&bind_group_layout],
            push_constant_ranges: &[],
        });

        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("Render Pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });

        let text_renderer = TextRenderer::new(&device, &queue, format);

        Some(RenderState {
            surface,
            surface_config,
            device,
            queue,
            pipeline,
            uniform_buffer,
            bind_group,
            text_renderer,
        })
    }

    fn render(&mut self, window_id: WindowId) {
        let Some(window_state) = self.windows.get_mut(&window_id) else {
            return;
        };
        let Some(ref mut render) = window_state.render_state else {
            return;
        };
        let Some(ref claude_state) = self.claude_state else {
            return;
        };

        let width = window_state.width;
        let height = window_state.height;

        let uniforms = Uniforms::from_state(
            claude_state,
            (width, height),
            self.config.appearance.scale,
            (self.pointer_x as f32, self.pointer_y as f32),
        );
        render
            .queue
            .write_buffer(&render.uniform_buffer, 0, bytemuck::bytes_of(&uniforms));

        // Prepare text rendering if chat is active
        let chat_active = claude_state.menu.chat_active;
        let input_text = claude_state.menu.input_text.clone();
        if chat_active && !input_text.is_empty() {
            // Calculate text position to match shader's input field location
            // Shader uses centered normalized coords: pos = (pixel - 0.5*res) / min_res
            // menu_base = center + (0.075, 0.0)  -- to the right of mascot
            // input_center = menu_base + (0.0, -0.042)  -- above menu (negative Y = up)
            // input_w = 0.042 (half-width), so left edge at input_center.x - 0.042
            let min_res = (width as f32).min(height as f32);
            let mascot_x = claude_state.position.x;
            let mascot_y = claude_state.position.y;

            // Input field left edge X: mascot_x + (0.075 - 0.042) * min_res + small padding
            let text_x = mascot_x + 0.037 * min_res;
            // Input field Y: mascot_y - 0.042 * min_res (above mascot), adjust for text centering
            let text_y = mascot_y - 0.042 * min_res - 5.0;

            if let Err(e) = render.text_renderer.prepare(
                &render.device,
                &render.queue,
                width,
                height,
                &input_text,
                text_x,
                text_y,
            ) {
                tracing::warn!("Failed to prepare text: {:?}", e);
            }
        }

        match render.surface.get_current_texture() {
            Ok(output) => {
                let view = output
                    .texture
                    .create_view(&wgpu::TextureViewDescriptor::default());
                let mut encoder =
                    render
                        .device
                        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                            label: Some("Render Encoder"),
                        });

                {
                    let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                        label: Some("Render Pass"),
                        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                            view: &view,
                            resolve_target: None,
                            ops: wgpu::Operations {
                                load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                                store: wgpu::StoreOp::Store,
                            },
                        })],
                        depth_stencil_attachment: None,
                        timestamp_writes: None,
                        occlusion_query_set: None,
                    });

                    pass.set_pipeline(&render.pipeline);
                    pass.set_bind_group(0, &render.bind_group, &[]);
                    pass.draw(0..6, 0..1);

                    // Render text on top if chat is active
                    if chat_active && !input_text.is_empty() {
                        if let Err(e) = render.text_renderer.render(&mut pass) {
                            tracing::warn!("Failed to render text: {:?}", e);
                        }
                    }
                }

                render.queue.submit(std::iter::once(encoder.finish()));
                output.present();
            }
            Err(wgpu::SurfaceError::Lost) => {
                render.surface.configure(&render.device, &render.surface_config);
            }
            Err(wgpu::SurfaceError::OutOfMemory) => {
                tracing::error!("Out of memory");
                self.running = false;
            }
            Err(e) => {
                tracing::warn!("Surface error: {:?}", e);
            }
        }
    }
}

impl ApplicationHandler for WaylandApp {
    fn resumed(&mut self, _event_loop: &dyn ActiveEventLoop) {
        // Nothing to do on resume
    }

    fn can_create_surfaces(&mut self, event_loop: &dyn ActiveEventLoop) {
        tracing::info!("Creating layer-shell surface");

        // Get first monitor
        let monitor = event_loop.available_monitors().into_iter().next();
        let monitor_size = monitor
            .as_ref()
            .and_then(|m| m.current_video_mode())
            .map(|m| m.size())
            .unwrap_or(PhysicalSize::new(1920, 1080));

        // Create window attributes with explicit size request
        let mut window_attrs = WindowAttributes::default()
            .with_decorations(false)
            .with_transparent(true)
            .with_title("mascots")
            .with_surface_size(monitor_size);

        // Configure layer-shell on Wayland
        #[cfg(target_os = "linux")]
        if event_loop.is_wayland() {
            let wayland_attrs = WindowAttributesWayland::default()
                .with_layer_shell()
                .with_anchor(Anchor::TOP | Anchor::BOTTOM | Anchor::LEFT | Anchor::RIGHT)
                .with_layer(Layer::Overlay)
                .with_keyboard_interactivity(KeyboardInteractivity::OnDemand)
                .with_margin(0, 0, 0, 0);  // No margins, full coverage

            // Bind to specific monitor if available
            if let Some(ref m) = monitor {
                let wayland_attrs = wayland_attrs.with_output(m.native_id());
                window_attrs = window_attrs.with_platform_attributes(Box::new(wayland_attrs));
            } else {
                window_attrs = window_attrs.with_platform_attributes(Box::new(wayland_attrs));
            }
        }

        // Create the window
        let window: Arc<dyn Window> = match event_loop.create_window(window_attrs) {
            Ok(w) => Arc::from(w),
            Err(e) => {
                tracing::error!("Failed to create window: {:?}", e);
                return;
            }
        };

        let width = monitor_size.width;
        let height = monitor_size.height;

        tracing::info!(width, height, "Layer surface created");

        // Create render state
        let render_state = Self::create_render_state(window.clone(), width, height);
        if render_state.is_none() {
            tracing::error!("Failed to create render state");
        }

        let window_id = window.id();
        self.windows.insert(
            window_id,
            WindowState {
                window,
                render_state,
                width,
                height,
            },
        );

        // Initialize claude state
        self.claude_state = Some(ClaudeState::new(&self.config));

        // Initialize cursor at center
        self.pointer_x = width as f64 / 2.0;
        self.pointer_y = height as f64 / 2.0;

        tracing::info!("Render pipeline created, starting main loop");
    }

    fn about_to_wait(&mut self, event_loop: &dyn ActiveEventLoop) {
        if !self.running {
            event_loop.exit();
            return;
        }

        // Check for window picker results
        if let Some(ref rx) = self.window_picker_rx {
            match rx.try_recv() {
                Ok(info) => {
                    tracing::info!(
                        "Window selected: {} at ({}, {}) size {}x{}",
                        info.resource_name,
                        info.x,
                        info.y,
                        info.width,
                        info.height
                    );

                    if let Some(ref mut claude_state) = self.claude_state {
                        // Calculate target position (top-center of window, slightly inside)
                        let target_x = info.x as f32 + info.width as f32 / 2.0;
                        let target_y = info.y as f32 + 60.0; // Near top of window

                        let target = AttachmentTarget {
                            window_id: info.id(),
                            resource_name: info.resource_name.clone(),
                            position: Vec2::new(target_x, target_y),
                        };
                        claude_state.set_attachment_target(target);

                        // Start tmux monitoring if it's a terminal
                        if info.is_terminal() {
                            tracing::info!(
                                "Attached to terminal, caption: '{}', starting tmux monitor",
                                info.caption
                            );
                            if self.tmux_monitor.detect_session_for_window(Some(&info.caption)) {
                                // Immediately capture initial context
                                self.tmux_monitor.refresh_context();
                                self.last_tmux_refresh = Instant::now();

                                // Set initial mood on mascot
                                let mood = self.tmux_monitor.mood();
                                claude_state.set_mood(mood);
                                tracing::info!("Initial mood: {:?}", mood);
                            }
                        }
                    }
                    self.window_picker_rx = None;
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    // Picker thread finished without sending result
                    tracing::info!("No window found at cursor position");
                    if let Some(ref mut claude_state) = self.claude_state {
                        claude_state.cancel_window_selection();
                    }
                    self.window_picker_rx = None;
                }
                Err(mpsc::TryRecvError::Empty) => {
                    // Still waiting for picker result
                }
            }
        }

        // Update state
        let now = Instant::now();
        let dt = now.duration_since(self.last_frame).as_secs_f32();
        self.last_frame = now;

        if let Some(ref mut claude_state) = self.claude_state {
            claude_state.set_cursor(self.pointer_x as f32, self.pointer_y as f32);
            claude_state.update(dt);

            // Update animated transitions
            claude_state.update_outline_transition(self.is_hovering, dt);
            let should_be_translucent = self.modifiers.state().shift_key() && claude_state.is_dragging();
            claude_state.update_translucent_transition(should_be_translucent, dt);

            // Update menu animation
            claude_state.update_menu(dt);
        }

        // Periodically refresh tmux context (every 2 seconds when session is active)
        if self.tmux_monitor.session.is_some() {
            let since_refresh = now.duration_since(self.last_tmux_refresh);
            if since_refresh.as_secs_f32() >= 2.0 {
                self.tmux_monitor.refresh_context();
                self.last_tmux_refresh = now;

                // Update mascot mood based on tmux analysis
                let mood = self.tmux_monitor.mood();
                if let Some(ref mut claude_state) = self.claude_state {
                    claude_state.set_mood(mood);
                }

                // AI commentary polling (every 5 seconds, checked internally)
                if self.ai_orchestrator.should_poll() {
                    if let Some(ref context) = self.tmux_monitor.session_context {
                        let context = context.clone();
                        let handle = self.tokio_handle.clone();

                        // Spawn async task for API call
                        let result = handle.block_on(
                            self.ai_orchestrator.process_context(&context, mood)
                        );

                        if let Err(e) = result {
                            tracing::debug!(error = %e, "AI processing error");
                        }

                        // Update mascot's speech bubble
                        if let Some(ref mut claude_state) = self.claude_state {
                            let comment = self.ai_orchestrator.current_comment().map(|s| s.to_string());
                            claude_state.set_comment(comment.clone());

                            if let Some(ref c) = comment {
                                tracing::info!(comment = c.as_str(), "Mascot says");
                            }
                        }
                    }
                }
            }
        }

        // Update bubble animation
        if let Some(ref mut claude_state) = self.claude_state {
            claude_state.update_bubble(dt);
        }

        // Update input region to match mascot position
        if let Some(ref claude_state) = self.claude_state {
            for window_state in self.windows.values() {
                let screen_size = (window_state.width, window_state.height);
                let (x, y, w, h) = claude_state.get_input_region(screen_size);

                // Try to downcast to WaylandWindow to access set_region
                #[cfg(target_os = "linux")]
                if let Some(wayland_window) = (&*window_state.window).cast_ref::<WaylandWindow>() {
                    if let Ok(region) = wayland_window.create_region() {
                        region.add(x, y, w, h);
                        wayland_window.set_region(Some(&region));
                    }
                }
            }
        }

        // Request redraw for all windows
        for window_state in self.windows.values() {
            window_state.window.request_redraw();
        }
    }

    fn window_event(
        &mut self,
        event_loop: &dyn ActiveEventLoop,
        window_id: WindowId,
        event: WindowEvent,
    ) {
        match event {
            WindowEvent::CloseRequested => {
                tracing::info!("Close requested");
                self.running = false;
                event_loop.exit();
            }

            WindowEvent::SurfaceResized(size) => {
                tracing::info!(width = size.width, height = size.height, "Surface resized");
                if let Some(window_state) = self.windows.get_mut(&window_id) {
                    window_state.width = size.width;
                    window_state.height = size.height;
                    if let Some(ref render) = window_state.render_state {
                        let mut config = render.surface_config.clone();
                        config.width = size.width;
                        config.height = size.height;
                        render.surface.configure(&render.device, &config);
                    }
                }
            }

            WindowEvent::RedrawRequested => {
                self.render(window_id);
            }

            WindowEvent::PointerMoved { position, .. } => {
                self.pointer_x = position.x;
                self.pointer_y = position.y;

                // Check if hovering over mascot
                if let Some(ref mut claude_state) = self.claude_state {
                    let screen_size = if let Some(ws) = self.windows.get(&window_id) {
                        (ws.width, ws.height)
                    } else {
                        (1920, 1080)
                    };
                    self.is_hovering = claude_state.contains_point(position.x as f32, position.y as f32, screen_size);

                    // Update menu hover if menu is open
                    if claude_state.menu.open {
                        let min_res = screen_size.0.min(screen_size.1) as f32;
                        let rel_x = (position.x as f32 - claude_state.position.x) / min_res;
                        let rel_y = (position.y as f32 - claude_state.position.y) / min_res;
                        claude_state.update_menu_hover(rel_x, rel_y);
                    }
                }

                tracing::debug!("Pointer moved: ({}, {})", position.x, position.y);
            }

            WindowEvent::ModifiersChanged(modifiers) => {
                self.modifiers = modifiers;
            }

            WindowEvent::PointerButton {
                button,
                state,
                position,
                ..
            } => {
                tracing::debug!(
                    "Pointer button: {:?} {:?} at ({}, {}), shift={}",
                    button,
                    state,
                    position.x,
                    position.y,
                    self.modifiers.state().shift_key()
                );

                if state == ElementState::Pressed {
                    if let Some(ref mut claude_state) = self.claude_state {
                        // Get window dimensions for hit test
                        let screen_size = if let Some(ws) = self.windows.get(&window_id) {
                            (ws.width, ws.height)
                        } else {
                            (1920, 1080)
                        };

                        let on_mascot = claude_state.contains_point(position.x as f32, position.y as f32, screen_size);
                        let is_attached = claude_state.attachment_target.is_some();

                        // Right-click handling
                        if matches!(button, ButtonSource::Mouse(MouseButton::Right)) {
                            if on_mascot && !claude_state.is_dragging() && !is_attached {
                                // Right-click on unattached mascot: toggle menu
                                claude_state.toggle_menu();
                                tracing::info!("Menu toggled: {}", claude_state.menu.open);
                            }
                            return;
                        }

                        // Left-click handling
                        if matches!(button, ButtonSource::Mouse(MouseButton::Left)) {
                            // If menu is open, check for menu item clicks
                            if claude_state.menu.open {
                                if let Some(item) = claude_state.click_menu_item() {
                                    match item {
                                        MenuItem::Chat => {
                                            tracing::info!("Chat mode activated");
                                        }
                                        MenuItem::Close => {
                                            tracing::info!("Close requested via menu");
                                            self.running = false;
                                        }
                                        MenuItem::Settings => {
                                            tracing::info!("Settings clicked (not implemented)");
                                        }
                                        MenuItem::None => {}
                                    }
                                }
                                return;
                            }

                            // Normal mascot interaction
                            if on_mascot {
                                if claude_state.is_dragging() {
                                    // Was dragging, now releasing
                                    if self.modifiers.state().shift_key() {
                                        // Shift held: trigger window picker
                                        tracing::info!("Shift+click detected - starting window picker");
                                        claude_state.await_window_selection();
                                        self.start_window_picker();
                                    } else {
                                        // Normal release: detach and place
                                        claude_state.stop_drag();
                                        self.tmux_monitor.clear();
                                        tracing::info!("Detached from terminal, mood reset to neutral");
                                    }
                                } else {
                                    // Not dragging: start drag
                                    claude_state.start_drag();
                                }
                            }
                        }
                    }
                }
            }

            WindowEvent::PointerEntered { .. } => {
                tracing::info!("Pointer ENTERED our surface");
            }

            WindowEvent::PointerLeft { .. } => {
                self.is_hovering = false;
                // Reset pointer position to center when cursor leaves, so eyes look forward
                if let Some(ref claude_state) = self.claude_state {
                    self.pointer_x = claude_state.position.x as f64;
                    self.pointer_y = claude_state.position.y as f64;
                }
                tracing::info!("Pointer LEFT our surface");
            }

            WindowEvent::KeyboardInput { event, .. } => {
                // Only handle key presses when chat is active
                if let Some(ref mut claude_state) = self.claude_state {
                    if claude_state.menu.chat_active && event.state == ElementState::Pressed {
                        match &event.logical_key {
                            Key::Named(NamedKey::Escape) => {
                                // Close chat/menu on escape
                                claude_state.close_menu();
                                tracing::info!("Chat cancelled");
                            }
                            Key::Named(NamedKey::Backspace) => {
                                claude_state.chat_input_backspace();
                            }
                            Key::Named(NamedKey::Enter) => {
                                if let Some(message) = claude_state.chat_submit() {
                                    tracing::info!(msg = %message, "Chat submitted");

                                    // Submit to AI and get response
                                    let handle = self.tokio_handle.clone();
                                    let result = handle.block_on(
                                        self.ai_orchestrator.chat_message(&message)
                                    );

                                    match result {
                                        Ok(response) => {
                                            claude_state.set_comment(Some(response.clone()));
                                            claude_state.chat_response_received();
                                            tracing::info!(response = %response, "AI response");
                                        }
                                        Err(e) => {
                                            claude_state.set_comment(Some("Error getting response".to_string()));
                                            claude_state.chat_response_received();
                                            tracing::error!(error = %e, "Chat error");
                                        }
                                    }
                                }
                            }
                            Key::Character(c) => {
                                // Add character to input
                                for ch in c.chars() {
                                    if !ch.is_control() {
                                        claude_state.chat_input_char(ch);
                                    }
                                }
                            }
                            _ => {}
                        }
                    }
                }
            }

            _ => {}
        }
    }
}
