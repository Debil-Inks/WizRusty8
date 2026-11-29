struct CameraUniform {
    view_proj: mat4x4<f32>,
    sun_dir: vec4<f32>,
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
    @location(0) normal: vec3<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) color: vec4<f32>,
};

@vertex
fn vs_main(v: WorldVertex) -> WorldVarying {
    var out: WorldVarying;
    out.clip_pos = camera.view_proj * vec4<f32>(v.pos, 1.0);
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
    // Wizardry 8 PVL vertices carry pre-baked RGB radiance lighting in [0..~1.1].
    // Blend with a gentle directional fill so dark unlit corners remain legible while preserving mood.
    let n = normalize(in.normal);
    let sun = max(dot(n, normalize(camera.sun_dir.xyz)), 0.0);
    let baked = max(in.color.rgb, vec3<f32>(0.08, 0.08, 0.10));
    let lit = baked * (0.85 + 0.25 * sun);
    let rgb = clamp(tex.rgb * lit, vec3<f32>(0.0), vec3<f32>(1.0));
    return vec4<f32>(rgb, alpha);
}
