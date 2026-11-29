struct CameraUniform {
    view_proj: mat4x4<f32>,
    camera_pos: vec4<f32>,
    sun_dir: vec4<f32>,
    fog_color: vec4<f32>,
    /// x = fog_start, y = fog_end, z = enabled (1.0 or 0.0), w = unused
    fog_params: vec4<f32>,
};

@group(0) @binding(0)
var<uniform> camera: CameraUniform;

@group(1) @binding(0)
var t_albedo: texture_2d<f32>;
@group(1) @binding(1)
var s_albedo: sampler;

struct WorldVertex {
    @location(0) pos: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) color: vec4<f32>,
};

struct WorldVarying {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) world_pos: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) color: vec4<f32>,
};

@vertex
fn vs_main(v: WorldVertex) -> WorldVarying {
    var out: WorldVarying;
    out.clip_pos = camera.view_proj * vec4<f32>(v.pos, 1.0);
    out.world_pos = v.pos;
    out.normal = v.normal;
    out.uv = v.uv;
    out.color = v.color;
    return out;
}

@fragment
fn fs_main(in: WorldVarying) -> @location(0) vec4<f32> {
    let tex = textureSample(t_albedo, s_albedo, in.uv);
    let alpha = tex.a * in.color.a;
    if alpha < 0.15 {
        discard;
    }
    let n = normalize(in.normal);
    let sun = max(dot(n, normalize(camera.sun_dir.xyz)), 0.0);
    let baked = max(in.color.rgb, vec3<f32>(0.09, 0.09, 0.11));
    let lit = baked * (0.85 + 0.25 * sun);
    var rgb = clamp(tex.rgb * lit, vec3<f32>(0.0), vec3<f32>(1.0));

    // Distance atmospheric fog
    if camera.fog_params.z > 0.5 {
        let dist = length(in.world_pos - camera.camera_pos.xyz);
        let fog_t = clamp(
            (dist - camera.fog_params.x) / max(camera.fog_params.y - camera.fog_params.x, 1.0),
            0.0,
            0.92
        );
        rgb = mix(rgb, camera.fog_color.rgb, fog_t);
    }

    return vec4<f32>(rgb, alpha);
}
