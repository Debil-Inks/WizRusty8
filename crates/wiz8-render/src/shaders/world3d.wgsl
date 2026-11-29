struct CameraUniform {
    view_proj: mat4x4<f32>,
    camera_pos: vec4<f32>,
    sun_dir: vec4<f32>,
    fog_color: vec4<f32>,
    /// x = fog_start, y = fog_end, z = enabled (1.0 or 0.0), w = active_light_count
    fog_params: vec4<f32>,
    /// Up to 16 dynamic .PVL point lights nearest to the camera: xyz = world pos, w = radius
    light_pos_range: array<vec4<f32>, 16>,
    /// xyz = rgb intensity (with torch flicker pre-applied), w = unused
    light_color: array<vec4<f32>, 16>,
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
    // Hard alpha-test cutout for foliage, grates, and decals; solid walls always have tex.a == 1.0
    if tex.a < 0.45 {
        discard;
    }

    let n = normalize(in.normal);
    let sun = max(dot(n, normalize(camera.sun_dir.xyz)), 0.0);
    // Pre-baked .PVL vertex radiance with a clean ambient floor
    let baked = max(in.color.rgb, vec3<f32>(0.14, 0.14, 0.16));
    var lit = baked * (0.82 + 0.28 * sun);

    // Dynamic .PVL point lights (torches, lanterns, glowing runes)
    let light_count = min(u32(camera.fog_params.w), 16u);
    for (var i = 0u; i < light_count; i = i + 1u) {
        let lp = camera.light_pos_range[i];
        let to_light = lp.xyz - in.world_pos;
        let dist = length(to_light);
        let range = max(lp.w, 1.0);
        if dist < range {
            let atten = 1.0 - (dist / range);
            let smooth_atten = atten * atten;
            let ldir = to_light / max(dist, 0.001);
            let ndotl = max(dot(n, ldir), 0.35);
            lit = lit + camera.light_color[i].rgb * (smooth_atten * ndotl * 0.55);
        }
    }

    var rgb = clamp(tex.rgb * lit, vec3<f32>(0.0), vec3<f32>(1.0));

    // Distance atmospheric fog
    if camera.fog_params.z > 0.5 {
        let dist = length(in.world_pos - camera.camera_pos.xyz);
        let fog_t = clamp(
            (dist - camera.fog_params.x) / max(camera.fog_params.y - camera.fog_params.x, 1.0),
            0.0,
            0.90
        );
        rgb = mix(rgb, camera.fog_color.rgb, fog_t);
    }

    return vec4<f32>(rgb, 1.0);
}

@fragment
fn fs_water(in: WorldVarying) -> @location(0) vec4<f32> {
    let tex = textureSample(t_albedo, s_albedo, in.uv);
    if tex.a < 0.10 {
        discard;
    }

    let n = normalize(in.normal);
    let l = normalize(camera.sun_dir.xyz);
    let v = normalize(camera.camera_pos.xyz - in.world_pos);
    let h = normalize(l + v);
    let sun = max(dot(n, l), 0.0);
    let spec = pow(max(dot(n, h), 0.0), 28.0) * 0.28;

    let baked = max(in.color.rgb, vec3<f32>(0.22, 0.28, 0.34));
    let lit = baked * (0.85 + 0.25 * sun);
    var rgb = clamp(tex.rgb * lit + vec3<f32>(0.85, 0.94, 1.0) * spec, vec3<f32>(0.0), vec3<f32>(1.0));

    if camera.fog_params.z > 0.5 {
        let dist = length(in.world_pos - camera.camera_pos.xyz);
        let fog_t = clamp(
            (dist - camera.fog_params.x) / max(camera.fog_params.y - camera.fog_params.x, 1.0),
            0.0,
            0.90
        );
        rgb = mix(rgb, camera.fog_color.rgb, fog_t);
    }

    return vec4<f32>(rgb, 0.62);
}
