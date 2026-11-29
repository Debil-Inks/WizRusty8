use bytemuck::{Pod, Zeroable};
use wgpu::util::DeviceExt;
use wiz8_formats::sti::RgbaFrame;

pub const VIRTUAL_WIDTH: f32 = 640.0;
pub const VIRTUAL_HEIGHT: f32 = 480.0;

#[repr(C)]
#[derive(Copy, Clone, Debug, Pod, Zeroable)]
struct UiVertex {
    pos: [f32; 2],
    uv: [f32; 2],
}

pub struct GpuSprite {
    pub width: u32,
    pub height: u32,
    pub bind_group: wgpu::BindGroup,
}

pub struct UiDrawCall<'a> {
    pub sprite: &'a GpuSprite,
    /// Top-left position in 640x480 virtual coordinates.
    pub x: f32,
    pub y: f32,
    /// Drawn size in 640x480 virtual coordinates.
    pub w: f32,
    pub h: f32,
}

pub struct Ui2dRenderer {
    pipeline: wgpu::RenderPipeline,
    bind_group_layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
}

impl Ui2dRenderer {
    pub fn new(device: &wgpu::Device, surface_format: wgpu::TextureFormat) -> Self {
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

        Self {
            pipeline,
            bind_group_layout,
            sampler,
        }
    }

    pub fn upload_frame(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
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
            layout: &self.bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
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

    pub fn render(
        &self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        target_view: &wgpu::TextureView,
        win_w: u32,
        win_h: u32,
        draws: &[UiDrawCall<'_>],
    ) {
        let (ox, oy, vw, vh) = Self::letterbox_rect(win_w as f32, win_h as f32);
        let sx = vw / VIRTUAL_WIDTH;
        let sy = vh / VIRTUAL_HEIGHT;
        let wf = win_w.max(1) as f32;
        let hf = win_h.max(1) as f32;

        let mut vertices = Vec::with_capacity(draws.len() * 6);
        for d in draws {
            let x0 = ((ox + d.x * sx) / wf) * 2.0 - 1.0;
            let x1 = ((ox + (d.x + d.w) * sx) / wf) * 2.0 - 1.0;
            let y0 = 1.0 - ((oy + d.y * sy) / hf) * 2.0;
            let y1 = 1.0 - ((oy + (d.y + d.h) * sy) / hf) * 2.0;
            vertices.extend_from_slice(&[
                UiVertex { pos: [x0, y0], uv: [0.0, 0.0] },
                UiVertex { pos: [x1, y0], uv: [1.0, 0.0] },
                UiVertex { pos: [x1, y1], uv: [1.0, 1.0] },
                UiVertex { pos: [x0, y0], uv: [0.0, 0.0] },
                UiVertex { pos: [x1, y1], uv: [1.0, 1.0] },
                UiVertex { pos: [x0, y1], uv: [0.0, 1.0] },
            ]);
        }

        let vb = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("ui2d_vb"),
            contents: bytemuck::cast_slice(&vertices),
            usage: wgpu::BufferUsages::VERTEX,
        });

        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("ui2d_pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target_view,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color {
                        r: 0.02,
                        g: 0.02,
                        b: 0.03,
                        a: 1.0,
                    }),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            occlusion_query_set: None,
            timestamp_writes: None,
        });

        pass.set_pipeline(&self.pipeline);
        pass.set_vertex_buffer(0, vb.slice(..));
        for (i, d) in draws.iter().enumerate() {
            pass.set_bind_group(0, &d.sprite.bind_group, &[]);
            let start = (i * 6) as u32;
            pass.draw(start..start + 6, 0..1);
        }
    }
}
