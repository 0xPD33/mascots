//! Text rendering using glyphon

use glyphon::{
    Attrs, Buffer, Cache, Color, Family, FontSystem, Metrics, Shaping, SwashCache,
    TextArea, TextAtlas, TextBounds, TextRenderer as GlyphonRenderer, Viewport,
};
use wgpu::{Device, MultisampleState, Queue, TextureFormat};

/// Text renderer for UI elements
pub struct TextRenderer {
    font_system: FontSystem,
    swash_cache: SwashCache,
    atlas: TextAtlas,
    viewport: Viewport,
    renderer: GlyphonRenderer,
    buffer: Buffer,
}

impl TextRenderer {
    /// Create a new text renderer
    pub fn new(device: &Device, queue: &Queue, format: TextureFormat) -> Self {
        let mut font_system = FontSystem::new();
        let swash_cache = SwashCache::new();
        let cache = Cache::new(device);
        let mut atlas = TextAtlas::new(device, queue, &cache, format);
        let viewport = Viewport::new(device, &cache);
        let renderer = GlyphonRenderer::new(&mut atlas, device, MultisampleState::default(), None);

        // Create a buffer for input text
        let mut buffer = Buffer::new(&mut font_system, Metrics::new(14.0, 16.0));
        buffer.set_size(&mut font_system, Some(200.0), Some(20.0));

        Self {
            font_system,
            swash_cache,
            atlas,
            viewport,
            renderer,
            buffer,
        }
    }

    /// Update the text content
    pub fn set_text(&mut self, text: &str) {
        self.buffer.set_text(
            &mut self.font_system,
            text,
            Attrs::new().family(Family::SansSerif),
            Shaping::Advanced,
        );
    }

    /// Prepare text for rendering
    pub fn prepare(
        &mut self,
        device: &Device,
        queue: &Queue,
        screen_width: u32,
        screen_height: u32,
        text: &str,
        x: f32,
        y: f32,
    ) -> Result<(), glyphon::PrepareError> {
        // Update text if changed
        self.set_text(text);

        // Shape the text
        self.buffer.shape_until_scroll(&mut self.font_system, false);

        // Update viewport
        self.viewport.update(queue, glyphon::Resolution {
            width: screen_width,
            height: screen_height,
        });

        self.renderer.prepare(
            device,
            queue,
            &mut self.font_system,
            &mut self.atlas,
            &self.viewport,
            [TextArea {
                buffer: &self.buffer,
                left: x,
                top: y,
                scale: 1.0,
                bounds: TextBounds {
                    left: x as i32,
                    top: y as i32,
                    right: (x + 200.0) as i32,
                    bottom: (y + 30.0) as i32,
                },
                default_color: Color::rgba(200, 190, 220, 255),
                custom_glyphs: &[],
            }],
            &mut self.swash_cache,
        )
    }

    /// Render the prepared text
    pub fn render<'pass>(&'pass self, pass: &mut wgpu::RenderPass<'pass>) -> Result<(), glyphon::RenderError> {
        self.renderer.render(&self.atlas, &self.viewport, pass)
    }
}
