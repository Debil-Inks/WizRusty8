use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3};
use std::collections::HashMap;
use wgpu::util::DeviceExt;
use wiz8_formats::ifl::parse_ifl;
use wiz8_formats::pvl::PvlLevel;
use wiz8_vfs::Wiz8Vfs;

#[repr(C)]
#[derive(Copy, Clone, Debug, Pod, Zeroable)]
struct WorldVertex {
    pos: [f32; 3],
    normal: [f32; 3],
    uv: [f32; 2],
    color: [f32; 4],
}

#[repr(C)]
#[derive(Copy, Clone, Debug, Pod, Zeroable)]
struct CameraUniform {
    view_proj: [[f32; 4]; 4],
    sun_dir: [f32; 4],
}

pub struct FlyCamera {
    pub position: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub fov_y_radians: f32,
    pub speed: f32,
}

impl FlyCamera {
    pub fn new(pos: [f32; 3]) -> Self {
        Self {
            position: Vec3::from_array(pos),
            yaw: 0.0,
            pitch: -0.1,
            fov_y_radians: 65.0_f32.to_radians(),
            speed: 3200.0,
        }
    }

    pub fn forward(&self) -> Vec3 {
        let (sy, cy) = self.yaw.sin_cos();
        let (sp, cp) = self.pitch.sin_cos();
        Vec3::new(cp * cy, sp, cp * sy).normalize_or_zero()
    }

    pub fn right(&self) -> Vec3 {
        self.forward().cross(Vec3::Y).normalize_or_zero()
    }

    pub fn view_proj(&self, aspect: f32) -> Mat4 {
        let view = Mat4::look_to_rh(self.position, self.forward(), Vec3::Y);
        let proj = Mat4::perspective_rh(self.fov_y_radians, aspect.max(0.01), 25.0, 500_000.0);
        proj * view
    }
}

struct DrawBatch {
    tex_idx: usize,
    vertex_start: u32,
    vertex_count: u32,
}

pub struct GpuLevelScene {
    pub name: String,
    pub triangle_count: usize,
    pub mesh_count: usize,
    pub texture_count: usize,
    pub spawn_pos: [f32; 3],
    vertex_buffer: wgpu::Buffer,
    batches: Vec<DrawBatch>,
    textures: Vec<wgpu::BindGroup>,
}

pub struct World3dRenderer {
    pipeline: wgpu::RenderPipeline,
    camera_buffer: wgpu::Buffer,
    camera_bind_group: wgpu::BindGroup,
    tex_bgl: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    depth_view: wgpu::TextureView,
    depth_size: (u32, u32),
}

impl World3dRenderer {
    pub fn new(
        device: &wgpu::Device,
        surface_format: wgpu::TextureFormat,
        width: u32,
        height: u32,
    ) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("world3d_shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders/world3d.wgsl").into()),
        });

        let camera_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("world3d_cam_bgl"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });

        let tex_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("world3d_tex_bgl"),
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
            label: Some("world3d_pipeline_layout"),
            bind_group_layouts: &[&camera_bgl, &tex_bgl],
            push_constant_ranges: &[],
        });

        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("world3d_pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                buffers: &[wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<WorldVertex>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &[
                        wgpu::VertexAttribute {
                            offset: 0,
                            shader_location: 0,
                            format: wgpu::VertexFormat::Float32x3,
                        },
                        wgpu::VertexAttribute {
                            offset: 12,
                            shader_location: 1,
                            format: wgpu::VertexFormat::Float32x3,
                        },
                        wgpu::VertexAttribute {
                            offset: 24,
                            shader_location: 2,
                            format: wgpu::VertexFormat::Float32x2,
                        },
                        wgpu::VertexAttribute {
                            offset: 32,
                            shader_location: 3,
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
                cull_mode: None, // Wiz8 levels include double-sided foliage & planes
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: true,
                depth_compare: wgpu::CompareFunction::Less,
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });

        let init_cam = CameraUniform {
            view_proj: Mat4::IDENTITY.to_cols_array_2d(),
            sun_dir: [0.45, 0.85, 0.25, 0.0],
        };
        let camera_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("world3d_cam_buf"),
            contents: bytemuck::bytes_of(&init_cam),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });

        let camera_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("world3d_cam_bg"),
            layout: &camera_bgl,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: camera_buffer.as_entire_binding(),
            }],
        });

        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("world3d_sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::FilterMode::Linear,
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            ..Default::default()
        });

        let depth_size = (width.max(1), height.max(1));
        let depth_view = create_depth_view(device, depth_size.0, depth_size.1);

        Self {
            pipeline,
            camera_buffer,
            camera_bind_group,
            tex_bgl,
            sampler,
            depth_view,
            depth_size,
        }
    }

    pub fn resize(&mut self, device: &wgpu::Device, width: u32, height: u32) {
        let size = (width.max(1), height.max(1));
        if size != self.depth_size {
            self.depth_size = size;
            self.depth_view = create_depth_view(device, size.0, size.1);
        }
    }

    fn upload_rgba_texture(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        label: &str,
        width: u32,
        height: u32,
        rgba: &[u8],
    ) -> wgpu::BindGroup {
        let size = wgpu::Extent3d {
            width,
            height,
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
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            rgba,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(4 * width),
                rows_per_image: Some(height),
            },
            size,
        );
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(label),
            layout: &self.tex_bgl,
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
        })
    }

    /// Uploads a parsed `.PVL` level and its referenced `.TGA`/`.IFL` textures to the GPU.
    pub fn upload_level(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        vfs: &Wiz8Vfs,
        pvl_vfs_key: &str,
        level: &PvlLevel,
    ) -> GpuLevelScene {
        let level_dir = pvl_vfs_key
            .rsplit_once('/')
            .map(|(dir, _)| dir)
            .unwrap_or("LEVELS");

        // Index 0 is always a neutral white fallback texture.
        let mut textures = Vec::new();
        let fallback_rgba = [210u8, 206, 198, 255];
        textures.push(self.upload_rgba_texture(device, queue, "fallback_white", 1, 1, &fallback_rgba));

        let mut tex_cache: HashMap<String, usize> = HashMap::new();
        let mut mat_to_tex: Vec<usize> = Vec::with_capacity(level.materials.len());

        for mat in &level.materials {
            let Some(raw_name) = mat.primary_texture() else {
                mat_to_tex.push(0);
                continue;
            };
            let resolved_name = resolve_ifl_or_tga(vfs, level_dir, raw_name);
            let Some(vfs_key) = resolved_name else {
                mat_to_tex.push(0);
                continue;
            };
            if let Some(&idx) = tex_cache.get(&vfs_key) {
                mat_to_tex.push(idx);
                continue;
            }
            let bg_idx = match vfs.read(&vfs_key).ok().and_then(|bytes| {
                image::load_from_memory_with_format(&bytes, image::ImageFormat::Tga).ok()
            }) {
                Some(img) => {
                    let rgba = img.to_rgba8();
                    let (w, h) = rgba.dimensions();
                    let bg = self.upload_rgba_texture(device, queue, &vfs_key, w, h, rgba.as_raw());
                    let idx = textures.len();
                    textures.push(bg);
                    idx
                }
                None => 0,
            };
            tex_cache.insert(vfs_key, bg_idx);
            mat_to_tex.push(bg_idx);
        }

        // Group triangles by resolved GPU texture index for minimal draw calls.
        let mut buckets: HashMap<usize, Vec<WorldVertex>> = HashMap::new();
        let mut triangle_count = 0usize;

        for mesh in &level.meshes {
            let n_verts = mesh.positions.len();
            let n_uvs = mesh.uvs.len();
            for (pi, v_idx) in mesh.poly_vert_indices.iter().enumerate() {
                let uv_idx = mesh.poly_uv_indices.get(pi).copied().unwrap_or([0, 0, 0]);
                let raw_tex = mesh.poly_tex_indices.get(pi).copied().unwrap_or(0);
                let mat_idx = if raw_tex >= 0 && (raw_tex as usize) < mat_to_tex.len() {
                    raw_tex as usize
                } else if mesh.single_tex_idx >= 0
                    && (mesh.single_tex_idx as usize) < mat_to_tex.len()
                {
                    mesh.single_tex_idx as usize
                } else {
                    0
                };
                let gpu_tex = mat_to_tex.get(mat_idx).copied().unwrap_or(0);

                // Validate indices before emitting triangle
                if v_idx.iter().any(|&vi| vi < 0 || (vi as usize) >= n_verts) {
                    continue;
                }
                let bucket = buckets.entry(gpu_tex).or_default();
                for corner in 0..3 {
                    let vi = v_idx[corner] as usize;
                    let ui = uv_idx[corner];
                    let pos = mesh.positions[vi];
                    let normal = mesh.vert_normals.get(vi).copied().unwrap_or([0.0, 1.0, 0.0]);
                    let uv = if ui >= 0 && (ui as usize) < n_uvs {
                        mesh.uvs[ui as usize]
                    } else {
                        [0.0, 0.0]
                    };
                    let rgb = mesh.vert_colors.get(vi).copied().unwrap_or([1.0, 1.0, 1.0]);
                    let alpha = mesh.vert_alphas.get(vi).copied().unwrap_or(1.0);
                    bucket.push(WorldVertex {
                        pos,
                        normal,
                        uv: [uv[0], 1.0 - uv[1]],
                        color: [rgb[0], rgb[1], rgb[2], alpha],
                    });
                }
                triangle_count += 1;
            }
        }

        let mut all_verts = Vec::with_capacity(triangle_count * 3);
        let mut batches = Vec::with_capacity(buckets.len());
        let mut sorted_keys: Vec<usize> = buckets.keys().copied().collect();
        sorted_keys.sort();
        for tex_idx in sorted_keys {
            if let Some(verts) = buckets.remove(&tex_idx) {
                if verts.is_empty() {
                    continue;
                }
                let start = all_verts.len() as u32;
                let count = verts.len() as u32;
                all_verts.extend(verts);
                batches.push(DrawBatch {
                    tex_idx,
                    vertex_start: start,
                    vertex_count: count,
                });
            }
        }

        // Guard against empty vertex buffer
        if all_verts.is_empty() {
            all_verts.push(WorldVertex {
                pos: [0.0; 3],
                normal: [0.0, 1.0, 0.0],
                uv: [0.0; 2],
                color: [1.0; 4],
            });
        }

        let vertex_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("world3d_vb"),
            contents: bytemuck::cast_slice(&all_verts),
            usage: wgpu::BufferUsages::VERTEX,
        });

        let loaded_tex_count = textures.len().saturating_sub(1);
        log::info!(
            "Uploaded level '{}': {} meshes, {} triangles, {} batches, {} GPU textures",
            pvl_vfs_key,
            level.meshes.len(),
            triangle_count,
            batches.len(),
            loaded_tex_count
        );

        GpuLevelScene {
            name: pvl_vfs_key.to_string(),
            triangle_count,
            mesh_count: level.meshes.len(),
            texture_count: loaded_tex_count,
            spawn_pos: level.suggested_spawn(),
            vertex_buffer,
            batches,
            textures,
        }
    }

    pub fn render(
        &self,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        target_view: &wgpu::TextureView,
        camera: &FlyCamera,
        scene: &GpuLevelScene,
    ) {
        let aspect = (self.depth_size.0 as f32) / (self.depth_size.1.max(1) as f32);
        let uniform = CameraUniform {
            view_proj: camera.view_proj(aspect).to_cols_array_2d(),
            sun_dir: [0.45, 0.85, 0.25, 0.0],
        };
        queue.write_buffer(&self.camera_buffer, 0, bytemuck::bytes_of(&uniform));

        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("world3d_pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target_view,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color {
                        r: 0.07,
                        g: 0.09,
                        b: 0.14,
                        a: 1.0,
                    }),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &self.depth_view,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(1.0),
                    store: wgpu::StoreOp::Store,
                }),
                stencil_ops: None,
            }),
            occlusion_query_set: None,
            timestamp_writes: None,
        });

        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.camera_bind_group, &[]);
        pass.set_vertex_buffer(0, scene.vertex_buffer.slice(..));
        for batch in &scene.batches {
            pass.set_bind_group(1, &scene.textures[batch.tex_idx], &[]);
            pass.draw(batch.vertex_start..batch.vertex_start + batch.vertex_count, 0..1);
        }
    }
}

fn create_depth_view(device: &wgpu::Device, width: u32, height: u32) -> wgpu::TextureView {
    let tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("world3d_depth"),
        size: wgpu::Extent3d {
            width: width.max(1),
            height: height.max(1),
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Depth32Float,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });
    tex.create_view(&wgpu::TextureViewDescriptor::default())
}

fn resolve_ifl_or_tga(vfs: &Wiz8Vfs, level_dir: &str, filename: &str) -> Option<String> {
    let key = vfs.resolve_level_texture(level_dir, filename)?;
    if key.ends_with(".IFL") {
        let bytes = vfs.read(&key).ok()?;
        let frames = parse_ifl(&bytes);
        let first = frames.first()?;
        return vfs.resolve_level_texture(level_dir, first);
    }
    Some(key)
}
