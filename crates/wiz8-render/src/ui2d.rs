use bytemuck::{Pod, Zeroable};
use std::cell::Cell;
use wgpu::util::DeviceExt;
use wiz8_formats::font::BitmapFont;
use wiz8_formats::sti::RgbaFrame;

pub const VIRTUAL_WIDTH: f32 = 640.0;
pub const VIRTUAL_HEIGHT: f32 = 480.0;

/// Selectable HUD & UI rendering theme (persisted in `saves/settings.cfg`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UiTheme {
    /// Resolution-independent GPU Vector SDF Gothic-Bronze panels, glossy gauges, vector compass & eye.
    Vector,
    /// Original Wizardry 8 bitmap HUD & UI chrome loaded from `Data/MAIN INTERFACE/*.STI` & `Data/DIALOGS/*.STI`.
    Classic,
    /// Clean lightweight flat-bordered HUD & panels.
    Flat,
}

impl UiTheme {
    pub const ALL: [UiTheme; 3] = [UiTheme::Vector, UiTheme::Classic, UiTheme::Flat];

    pub fn label(self) -> &'static str {
        match self {
            UiTheme::Vector => "Vector (SDF)",
            UiTheme::Classic => "Classic (Bitmaps)",
            UiTheme::Flat => "Flat (Minimal)",
        }
    }

    pub fn config_key(self) -> &'static str {
        match self {
            UiTheme::Vector => "vector",
            UiTheme::Classic => "classic",
            UiTheme::Flat => "flat",
        }
    }

    pub fn from_config_key(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "classic" | "bitmap" | "bitmaps" | "original" => UiTheme::Classic,
            "flat" | "minimal" => UiTheme::Flat,
            _ => UiTheme::Vector,
        }
    }

    pub fn cycle(self, delta: isize) -> Self {
        let idx = Self::ALL.iter().position(|&t| t == self).unwrap_or(0) as isize;
        let next = (idx + delta).rem_euclid(Self::ALL.len() as isize) as usize;
        Self::ALL[next]
    }
}

#[repr(C)]
#[derive(Copy, Clone, Debug, Pod, Zeroable)]
struct UiVertex {
    pos: [f32; 2],
    uv: [f32; 2],
    color: [f32; 4],
    extra_color: [f32; 4],
    vparams: [f32; 4],
}

pub struct GpuSprite {
    pub width: u32,
    pub height: u32,
    pub bind_group: wgpu::BindGroup,
}

#[derive(Clone, Copy)]
pub struct GlyphAtlasEntry {
    pub u0: f32,
    pub v0: f32,
    pub u1: f32,
    pub v1: f32,
    pub width: f32,
    pub height: f32,
    pub offset_y: f32,
}

/// GPU-packed Sir-Tech `.STI` bitmap font atlas (single texture bind group).
pub struct GpuBitmapFont {
    pub atlas: GpuSprite,
    pub entries: Vec<GlyphAtlasEntry>,
    pub line_height: f32,
    pub space_advance: f32,
    pub letter_spacing: f32,
}

impl GpuBitmapFont {
    pub fn measure_width(&self, text: &str, scale: f32) -> f32 {
        let mut x = 0.0f32;
        for ch in text.chars() {
            if ch == ' ' {
                x += self.space_advance * scale;
            } else if let Some(idx) = BitmapFont::char_to_glyph_index(ch) {
                if let Some(g) = self.entries.get(idx) {
                    x += (g.width + self.letter_spacing) * scale;
                } else {
                    x += self.space_advance * scale;
                }
            } else {
                x += self.space_advance * scale;
            }
        }
        x
    }
}

pub struct UiDrawCall<'a> {
    pub sprite: &'a GpuSprite,
    /// Top-left position in 640x480 virtual coordinates.
    pub x: f32,
    pub y: f32,
    /// Drawn size in 640x480 virtual coordinates.
    pub w: f32,
    pub h: f32,
    pub uv: [f32; 4], // [u0, v0, u1, v1]
    pub color: [f32; 4],
    /// Secondary color for GPU vector primitives (border/bevel, gauge track, or medallion rim).
    pub extra_color: [f32; 4],
    /// `[mode, w, h, arg]` where `mode = 0` sprite/rect, `1` vector bronze panel, `2` vector gauge, `3` vector medallion/eye.
    pub vparams: [f32; 4],
    /// Optional explicit 4 corner points in 640x480 virtual coordinates (`[tl, tr, br, bl]`).
    /// When `Some`, overrides `(x, y, w, h)` to support arbitrary rotated quads / crisp 2D lines.
    pub quad: Option<[[f32; 2]; 4]>,
}

impl<'a> UiDrawCall<'a> {
    pub fn sprite(sprite: &'a GpuSprite, x: f32, y: f32, w: f32, h: f32) -> Self {
        Self {
            sprite,
            x,
            y,
            w,
            h,
            uv: [0.0, 0.0, 1.0, 1.0],
            color: [1.0, 1.0, 1.0, 1.0],
            extra_color: [0.0; 4],
            vparams: [0.0; 4],
            quad: None,
        }
    }

    pub fn sprite_tinted(
        sprite: &'a GpuSprite,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        color: [f32; 4],
    ) -> Self {
        Self {
            sprite,
            x,
            y,
            w,
            h,
            uv: [0.0, 0.0, 1.0, 1.0],
            color,
            extra_color: [0.0; 4],
            vparams: [0.0; 4],
            quad: None,
        }
    }
}

pub struct Ui2dRenderer {
    pipeline: wgpu::RenderPipeline,
    bind_group_layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    nearest_sampler: wgpu::Sampler,
    repeat_sampler: wgpu::Sampler,
    white_sprite: GpuSprite,
    theme: Cell<UiTheme>,
    classic_panel_bg: Option<GpuSprite>,
}

impl Ui2dRenderer {
    pub fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        surface_format: wgpu::TextureFormat,
    ) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("ui2d_shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders/ui2d.wgsl").into()),
        });

        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("ui2d_bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        multisampled: false,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });

        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("ui2d_pipeline_layout"),
            bind_group_layouts: &[&bind_group_layout],
            push_constant_ranges: &[],
        });

        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("ui2d_pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                buffers: &[wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<UiVertex>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &[
                        wgpu::VertexAttribute {
                            offset: 0,
                            shader_location: 0,
                            format: wgpu::VertexFormat::Float32x2,
                        },
                        wgpu::VertexAttribute {
                            offset: 8,
                            shader_location: 1,
                            format: wgpu::VertexFormat::Float32x2,
                        },
                        wgpu::VertexAttribute {
                            offset: 16,
                            shader_location: 2,
                            format: wgpu::VertexFormat::Float32x4,
                        },
                        wgpu::VertexAttribute {
                            offset: 32,
                            shader_location: 3,
                            format: wgpu::VertexFormat::Float32x4,
                        },
                        wgpu::VertexAttribute {
                            offset: 48,
                            shader_location: 4,
                            format: wgpu::VertexFormat::Float32x4,
                        },
                    ],
                }],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: surface_format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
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

        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("ui2d_sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            ..Default::default()
        });

        let nearest_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("ui2d_nearest_sampler"),
            mag_filter: wgpu::FilterMode::Nearest,
            min_filter: wgpu::FilterMode::Nearest,
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            ..Default::default()
        });

        let repeat_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("ui2d_repeat_sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            ..Default::default()
        });

        let white_frame = RgbaFrame {
            width: 1,
            height: 1,
            x_offset: 0,
            y_offset: 0,
            rgba: vec![255, 255, 255, 255],
        };
        let white_sprite = Self::upload_frame_with_sampler(
            device,
            queue,
            &bind_group_layout,
            &nearest_sampler,
            "ui2d_white",
            &white_frame,
        );

        Self {
            pipeline,
            bind_group_layout,
            sampler,
            nearest_sampler,
            repeat_sampler,
            white_sprite,
            theme: Cell::new(UiTheme::Vector),
            classic_panel_bg: None,
        }
    }

    pub fn set_theme(&self, theme: UiTheme) {
        self.theme.set(theme);
    }

    pub fn theme(&self) -> UiTheme {
        self.theme.get()
    }

    /// Uploads a tiling bitmap (e.g. `DIALOGS/DIALOGBACKGROUND_DARK.STI`) for `UiTheme::Classic` panels.
    pub fn set_classic_panel_bg(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        frame: &RgbaFrame,
    ) {
        self.classic_panel_bg = Some(Self::upload_frame_with_sampler(
            device,
            queue,
            &self.bind_group_layout,
            &self.repeat_sampler,
            "ui2d_classic_panel_bg",
            frame,
        ));
    }

    pub fn white_sprite(&self) -> &GpuSprite {
        &self.white_sprite
    }

    /// Helper to construct a solid or translucent colored rectangle in 640x480 virtual space.
    pub fn rect(&self, x: f32, y: f32, w: f32, h: f32, color: [f32; 4]) -> UiDrawCall<'_> {
        UiDrawCall {
            sprite: &self.white_sprite,
            x,
            y,
            w,
            h,
            uv: [0.0, 0.0, 1.0, 1.0],
            color,
            extra_color: [0.0; 4],
            vparams: [0.0; 4],
            quad: None,
        }
    }

    /// Push a crisp 2D line segment `(x0, y0) -> (x1, y1)` in 640x480 virtual space.
    pub fn push_line<'a>(
        &'a self,
        draws: &mut Vec<UiDrawCall<'a>>,
        x0: f32,
        y0: f32,
        x1: f32,
        y1: f32,
        thickness: f32,
        color: [f32; 4],
    ) {
        let dx = x1 - x0;
        let dy = y1 - y0;
        let len = (dx * dx + dy * dy).sqrt();
        if len < 0.25 {
            return;
        }
        let half = thickness * 0.5;
        let nx = -dy / len * half;
        let ny = dx / len * half;
        draws.push(UiDrawCall {
            sprite: &self.white_sprite,
            x: 0.0,
            y: 0.0,
            w: 0.0,
            h: 0.0,
            uv: [0.0, 0.0, 1.0, 1.0],
            color,
            extra_color: [0.0; 4],
            vparams: [0.0; 4],
            quad: Some([
                [x0 + nx, y0 + ny],
                [x1 + nx, y1 + ny],
                [x1 - nx, y1 - ny],
                [x0 - nx, y0 - ny],
            ]),
        });
    }

    /// Push a panel respecting the active `UiTheme` (`Vector` SDF bronze, `Classic` Wizardry 8 bitmap, or `Flat`).
    pub fn push_panel<'a>(
        &'a self,
        draws: &mut Vec<UiDrawCall<'a>>,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        bg: [f32; 4],
        border: [f32; 4],
    ) {
        match self.theme.get() {
            UiTheme::Vector => {
                let radius = if w.min(h) >= 40.0 { 4.0 } else { 2.5 };
                draws.push(UiDrawCall {
                    sprite: &self.white_sprite,
                    x,
                    y,
                    w,
                    h,
                    uv: [0.0, 0.0, 1.0, 1.0],
                    color: bg,
                    extra_color: border,
                    vparams: [1.0, w, h, radius],
                    quad: None,
                });
            }
            UiTheme::Classic => {
                // Authentic Wizardry 8 tiled `DIALOGBACKGROUND_DARK.STI` stone/slate texture + classic 3D raised bronze rim
                if let Some(ref tex) = self.classic_panel_bg {
                    let tw = (tex.width.max(1)) as f32;
                    let th = (tex.height.max(1)) as f32;
                    draws.push(UiDrawCall {
                        sprite: tex,
                        x,
                        y,
                        w,
                        h,
                        uv: [0.0, 0.0, w / tw, h / th],
                        color: [0.88, 0.85, 0.80, bg[3].max(0.88)],
                        extra_color: [0.0; 4],
                        vparams: [0.0; 4],
                        quad: None,
                    });
                    // Preserve highlight / tinted panel cues (selected buttons, green/red states)
                    if bg[0] > 0.12 || bg[1] > 0.14 || bg[2] > 0.18 {
                        draws.push(self.rect(x + 2.0, y + 2.0, (w - 4.0).max(0.0), (h - 4.0).max(0.0), [bg[0], bg[1], bg[2], 0.42]));
                    }
                } else {
                    draws.push(self.rect(x, y, w, h, bg));
                }
                // Outer dark outline
                let dark = [0.04, 0.03, 0.02, 0.96];
                let hi = [
                    (border[0] * 1.18).min(1.0),
                    (border[1] * 1.15).min(1.0),
                    (border[2] * 1.05).min(1.0),
                    border[3],
                ];
                let sh = [border[0] * 0.48, border[1] * 0.45, border[2] * 0.42, border[3]];
                // Top & left bright bronze bevel
                draws.push(self.rect(x, y, w, 1.5, hi));
                draws.push(self.rect(x, y, 1.5, h, hi));
                // Bottom & right shaded bronze bevel
                draws.push(self.rect(x, y + h - 1.5, w, 1.5, sh));
                draws.push(self.rect(x + w - 1.5, y, 1.5, h, sh));
                // Crisp recessed inner dark frame
                if w > 6.0 && h > 6.0 {
                    draws.push(self.rect(x + 1.5, y + 1.5, w - 3.0, 1.0, dark));
                    draws.push(self.rect(x + 1.5, y + h - 2.5, w - 3.0, 1.0, dark));
                    draws.push(self.rect(x + 1.5, y + 1.5, 1.0, h - 3.0, dark));
                    draws.push(self.rect(x + w - 2.5, y + 1.5, 1.0, h - 3.0, dark));
                }
            }
            UiTheme::Flat => {
                draws.push(self.rect(x, y, w, h, bg));
                draws.push(self.rect(x, y, w, 1.0, border));
                draws.push(self.rect(x, y + h - 1.0, w, 1.0, border));
                draws.push(self.rect(x, y, 1.0, h, border));
                draws.push(self.rect(x + w - 1.0, y, 1.0, h, border));
            }
        }
    }

    /// Push a gauge bar (glossy beveled SDF in `Vector` mode, crisp flat bar in `Flat`/`Classic` fallback).
    pub fn push_vector_gauge<'a>(
        &'a self,
        draws: &mut Vec<UiDrawCall<'a>>,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        frac: f32,
        fill_color: [f32; 4],
        track_color: [f32; 4],
    ) {
        let f = frac.clamp(0.0, 1.0);
        if self.theme.get() == UiTheme::Flat {
            draws.push(self.rect(x, y, w, h, track_color));
            draws.push(self.rect(x, y, w * f, h, fill_color));
            return;
        }
        draws.push(UiDrawCall {
            sprite: &self.white_sprite,
            x,
            y,
            w,
            h,
            uv: [0.0, 0.0, 1.0, 1.0],
            color: fill_color,
            extra_color: track_color,
            vparams: [2.0, w, h, f],
            quad: None,
        });
    }

    /// Push a circular bronze-rimmed glowing Wizardry 8 Threat Eye medallion (resolution-independent SDF).
    pub fn push_vector_eye<'a>(
        &'a self,
        draws: &mut Vec<UiDrawCall<'a>>,
        cx: f32,
        cy: f32,
        radius: f32,
        iris_color: [f32; 4],
        rim_color: [f32; 4],
    ) {
        let d = radius * 2.0;
        draws.push(UiDrawCall {
            sprite: &self.white_sprite,
            x: cx - radius,
            y: cy - radius,
            w: d,
            h: d,
            uv: [0.0, 0.0, 1.0, 1.0],
            color: iris_color,
            extra_color: rim_color,
            vparams: [3.0, d, d, 1.0],
            quad: None,
        });
    }

    /// Push a circular bronze-rimmed Vector Compass Rose with cardinal ticks & live rotating needle.
    pub fn push_vector_compass<'a>(
        &'a self,
        draws: &mut Vec<UiDrawCall<'a>>,
        cx: f32,
        cy: f32,
        radius: f32,
        camera_yaw: f32,
        rim_color: [f32; 4],
    ) {
        let d = radius * 2.0;
        draws.push(UiDrawCall {
            sprite: &self.white_sprite,
            x: cx - radius,
            y: cy - radius,
            w: d,
            h: d,
            uv: [0.0, 0.0, 1.0, 1.0],
            color: [0.05, 0.06, 0.09, 0.94],
            extra_color: rim_color,
            vparams: [3.0, d, d, 0.0],
            quad: None,
        });
        // Cardinal N/E/S/W ticks around dial
        let inner = radius * 0.56;
        let outer = radius * 0.78;
        for (i, ang) in [0.0f32, std::f32::consts::FRAC_PI_2, std::f32::consts::PI, 3.0 * std::f32::consts::FRAC_PI_2].iter().enumerate() {
            let (s, c) = ang.sin_cos();
            let col = if i == 3 { [0.98, 0.84, 0.42, 0.95] } else { [0.64, 0.54, 0.34, 0.85] };
            self.push_line(draws, cx + c * inner, cy + s * inner, cx + c * outer, cy + s * outer, 1.2, col);
        }
        // Rotating compass needle pointing toward camera heading (yaw = -90 deg is North / up)
        let (sy, cy_ang) = camera_yaw.sin_cos();
        let tip_len = radius * 0.68;
        let tail_len = radius * 0.36;
        self.push_line(
            draws,
            cx,
            cy,
            cx + cy_ang * tip_len,
            cy + sy * tip_len,
            1.8,
            [0.98, 0.34, 0.24, 1.0],
        );
        self.push_line(
            draws,
            cx,
            cy,
            cx - cy_ang * tail_len,
            cy - sy * tail_len,
            1.4,
            [0.86, 0.82, 0.72, 0.90],
        );
    }

    /// Push bitmap text draw calls using a `GpuBitmapFont` atlas.
    pub fn push_text<'a>(
        draws: &mut Vec<UiDrawCall<'a>>,
        font: &'a GpuBitmapFont,
        x: f32,
        y: f32,
        scale: f32,
        color: [f32; 4],
        text: &str,
    ) {
        let mut cx = x;
        for ch in text.chars() {
            if ch == ' ' {
                cx += font.space_advance * scale;
                continue;
            }
            if let Some(idx) = BitmapFont::char_to_glyph_index(ch) {
                if let Some(g) = font.entries.get(idx) {
                    if g.width > 0.0 && g.height > 0.0 {
                        draws.push(UiDrawCall {
                            sprite: &font.atlas,
                            x: cx,
                            y: y + g.offset_y * scale,
                            w: g.width * scale,
                            h: g.height * scale,
                            uv: [g.u0, g.v0, g.u1, g.v1],
                            color,
                            extra_color: [0.0; 4],
                            vparams: [0.0; 4],
                            quad: None,
                        });
                    }
                    cx += (g.width + font.letter_spacing) * scale;
                    continue;
                }
            }
            cx += font.space_advance * scale;
        }
    }

    /// Push bitmap text with a crisp 1px dark drop shadow for legibility over 3D scenes & art.
    pub fn push_text_shadow<'a>(
        draws: &mut Vec<UiDrawCall<'a>>,
        font: &'a GpuBitmapFont,
        x: f32,
        y: f32,
        scale: f32,
        color: [f32; 4],
        text: &str,
    ) {
        Self::push_text(
            draws,
            font,
            x + 1.0,
            y + 1.0,
            scale,
            [0.02, 0.02, 0.03, color[3] * 0.9],
            text,
        );
        Self::push_text(draws, font, x, y, scale, color, text);
    }

    /// Packs a Sir-Tech `.STI` `BitmapFont` into a single normalized white-tintable GPU atlas.
    pub fn upload_bitmap_font(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        label: &str,
        font: &BitmapFont,
    ) -> GpuBitmapFont {
        let pad = 2u32;
        let atlas_w = 512u32;

        // First pass: measure max luminance across opaque pixels so tinting stays vibrant.
        let mut max_lum = 1u8;
        for g in &font.glyphs {
            for px in g.rgba.chunks_exact(4) {
                if px[3] > 0 {
                    let lum = px[0].max(px[1]).max(px[2]);
                    if lum > max_lum {
                        max_lum = lum;
                    }
                }
            }
        }
        let lum_scale = 255.0 / (max_lum as f32).max(1.0);

        // Layout glyphs in rows inside `atlas_w`.
        let mut cursor_x = pad;
        let mut cursor_y = pad;
        let mut row_h = 0u32;
        let mut placements = Vec::with_capacity(font.glyphs.len());
        for g in &font.glyphs {
            let gw = g.width;
            let gh = g.height;
            if cursor_x + gw + pad > atlas_w {
                cursor_x = pad;
                cursor_y += row_h + pad;
                row_h = 0;
            }
            placements.push((cursor_x, cursor_y, gw, gh));
            cursor_x += gw + pad;
            row_h = row_h.max(gh);
        }
        let atlas_h = (cursor_y + row_h + pad).next_power_of_two().max(32);
        let mut pixels = vec![0u8; (atlas_w * atlas_h * 4) as usize];

        let mut entries = Vec::with_capacity(font.glyphs.len());
        let line_h = font.line_height as f32;
        for (g, &(px_x, px_y, gw, gh)) in font.glyphs.iter().zip(placements.iter()) {
            for y in 0..gh {
                for x in 0..gw {
                    let src_idx = ((y * gw + x) * 4) as usize;
                    if src_idx + 3 >= g.rgba.len() {
                        continue;
                    }
                    let a = g.rgba[src_idx + 3];
                    if a == 0 {
                        continue;
                    }
                    // Convert glyph brightness to white-normalized luminance so vertex color tints cleanly.
                    let raw_lum = g.rgba[src_idx]
                        .max(g.rgba[src_idx + 1])
                        .max(g.rgba[src_idx + 2]) as f32;
                    let norm = ((raw_lum * lum_scale).clamp(48.0, 255.0)) as u8;
                    let dst_idx = (((px_y + y) * atlas_w + (px_x + x)) * 4) as usize;
                    pixels[dst_idx] = norm;
                    pixels[dst_idx + 1] = norm;
                    pixels[dst_idx + 2] = norm;
                    pixels[dst_idx + 3] = a;
                }
            }
            // Bottom-align shorter glyphs slightly to baseline unless offset_y already positions them.
            let offset_y = if g.y_offset != 0 {
                g.y_offset as f32
            } else {
                (line_h - gh as f32).max(0.0) * 0.5
            };
            entries.push(GlyphAtlasEntry {
                u0: px_x as f32 / atlas_w as f32,
                v0: px_y as f32 / atlas_h as f32,
                u1: (px_x + gw) as f32 / atlas_w as f32,
                v1: (px_y + gh) as f32 / atlas_h as f32,
                width: gw as f32,
                height: gh as f32,
                offset_y,
            });
        }

        let atlas_frame = RgbaFrame {
            width: atlas_w,
            height: atlas_h,
            x_offset: 0,
            y_offset: 0,
            rgba: pixels,
        };
        let atlas = Self::upload_frame_with_sampler(
            device,
            queue,
            &self.bind_group_layout,
            &self.nearest_sampler,
            label,
            &atlas_frame,
        );

        GpuBitmapFont {
            atlas,
            entries,
            line_height: line_h,
            space_advance: font.space_advance as f32,
            letter_spacing: font.letter_spacing as f32,
        }
    }

    pub fn upload_frame(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        label: &str,
        frame: &RgbaFrame,
    ) -> GpuSprite {
        Self::upload_frame_with_sampler(
            device,
            queue,
            &self.bind_group_layout,
            &self.sampler,
            label,
            frame,
        )
    }

    fn upload_frame_with_sampler(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        bind_group_layout: &wgpu::BindGroupLayout,
        sampler: &wgpu::Sampler,
        label: &str,
        frame: &RgbaFrame,
    ) -> GpuSprite {
        let w = frame.width.max(1);
        let h = frame.height.max(1);
        let size = wgpu::Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        };
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let fallback;
        let bytes = if frame.rgba.len() == (w * h * 4) as usize {
            &frame.rgba[..]
        } else {
            fallback = vec![0u8; (w * h * 4) as usize];
            &fallback[..]
        };
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            bytes,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(4 * w),
                rows_per_image: Some(h),
            },
            size,
        );
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(label),
            layout: bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(sampler),
                },
            ],
        });
        GpuSprite {
            width: w,
            height: h,
            bind_group,
        }
    }

    /// Computes letterboxed viewport rectangle `(ox, oy, vw, vh)` inside `(win_w, win_h)` for 4:3 (640x480).
    pub fn letterbox_rect(win_w: f32, win_h: f32) -> (f32, f32, f32, f32) {
        let target_aspect = VIRTUAL_WIDTH / VIRTUAL_HEIGHT;
        let win_aspect = (win_w / win_h.max(1.0)).max(0.01);
        if win_aspect > target_aspect {
            let vh = win_h;
            let vw = vh * target_aspect;
            ((win_w - vw) * 0.5, 0.0, vw, vh)
        } else {
            let vw = win_w;
            let vh = vw / target_aspect;
            (0.0, (win_h - vh) * 0.5, vw, vh)
        }
    }

    /// Maps window pixel coordinates `(mx, my)` into 640x480 virtual UI coordinates.
    pub fn window_to_virtual(mx: f32, my: f32, win_w: f32, win_h: f32) -> Option<(f32, f32)> {
        let (ox, oy, vw, vh) = Self::letterbox_rect(win_w, win_h);
        if mx < ox || my < oy || mx > ox + vw || my > oy + vh {
            return None;
        }
        Some((
            (mx - ox) / vw * VIRTUAL_WIDTH,
            (my - oy) / vh * VIRTUAL_HEIGHT,
        ))
    }

    /// Renders full-screen 2D UI (clearing the framebuffer first).
    pub fn render(
        &self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        target_view: &wgpu::TextureView,
        win_w: u32,
        win_h: u32,
        draws: &[UiDrawCall<'_>],
    ) {
        self.render_internal(device, encoder, target_view, win_w, win_h, draws, true);
    }

    /// Renders 2D HUD / modals transparently on top of an already-rendered 3D scene.
    pub fn render_overlay(
        &self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        target_view: &wgpu::TextureView,
        win_w: u32,
        win_h: u32,
        draws: &[UiDrawCall<'_>],
    ) {
        if draws.is_empty() {
            return;
        }
        self.render_internal(device, encoder, target_view, win_w, win_h, draws, false);
    }

    fn render_internal(
        &self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        target_view: &wgpu::TextureView,
        win_w: u32,
        win_h: u32,
        draws: &[UiDrawCall<'_>],
        clear: bool,
    ) {
        let (ox, oy, vw, vh) = Self::letterbox_rect(win_w as f32, win_h as f32);
        let sx = vw / VIRTUAL_WIDTH;
        let sy = vh / VIRTUAL_HEIGHT;
        let wf = win_w.max(1) as f32;
        let hf = win_h.max(1) as f32;

        let mut vertices = Vec::with_capacity(draws.len() * 6);
        let to_ndc = |vx: f32, vy: f32| -> [f32; 2] {
            [
                ((ox + vx * sx) / wf) * 2.0 - 1.0,
                1.0 - ((oy + vy * sy) / hf) * 2.0,
            ]
        };
        for d in draws {
            let [p0, p1, p2, p3] = match d.quad {
                Some([q0, q1, q2, q3]) => [
                    to_ndc(q0[0], q0[1]),
                    to_ndc(q1[0], q1[1]),
                    to_ndc(q2[0], q2[1]),
                    to_ndc(q3[0], q3[1]),
                ],
                None => [
                    to_ndc(d.x, d.y),
                    to_ndc(d.x + d.w, d.y),
                    to_ndc(d.x + d.w, d.y + d.h),
                    to_ndc(d.x, d.y + d.h),
                ],
            };
            let [u0, v0, u1, v1] = d.uv;
            let c = d.color;
            let ec = d.extra_color;
            let vp = d.vparams;
            vertices.extend_from_slice(&[
                UiVertex { pos: p0, uv: [u0, v0], color: c, extra_color: ec, vparams: vp },
                UiVertex { pos: p1, uv: [u1, v0], color: c, extra_color: ec, vparams: vp },
                UiVertex { pos: p2, uv: [u1, v1], color: c, extra_color: ec, vparams: vp },
                UiVertex { pos: p0, uv: [u0, v0], color: c, extra_color: ec, vparams: vp },
                UiVertex { pos: p2, uv: [u1, v1], color: c, extra_color: ec, vparams: vp },
                UiVertex { pos: p3, uv: [u0, v1], color: c, extra_color: ec, vparams: vp },
            ]);
        }

        let vb = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("ui2d_vb"),
            contents: bytemuck::cast_slice(&vertices),
            usage: wgpu::BufferUsages::VERTEX,
        });

        let load_op = if clear {
            wgpu::LoadOp::Clear(wgpu::Color {
                r: 0.02,
                g: 0.02,
                b: 0.03,
                a: 1.0,
            })
        } else {
            wgpu::LoadOp::Load
        };

        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some(if clear { "ui2d_pass" } else { "ui2d_overlay_pass" }),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target_view,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: load_op,
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            occlusion_query_set: None,
            timestamp_writes: None,
        });

        pass.set_pipeline(&self.pipeline);
        pass.set_vertex_buffer(0, vb.slice(..));

        // Batch consecutive draws sharing the exact same bind group pointer!
        let mut i = 0;
        while i < draws.len() {
            let bg = &draws[i].sprite.bind_group;
            let bg_ptr = bg as *const wgpu::BindGroup;
            let start_draw = i;
            i += 1;
            while i < draws.len() && (&draws[i].sprite.bind_group as *const wgpu::BindGroup) == bg_ptr {
                i += 1;
            }
            pass.set_bind_group(0, bg, &[]);
            pass.draw((start_draw * 6) as u32..(i * 6) as u32, 0..1);
        }
    }
}
