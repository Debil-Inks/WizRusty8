struct CameraUniform {
    view_proj: mat4x4<f32>,
    /// xyz = camera world position, w = anim_time (seconds)
    camera_pos: vec4<f32>,
    sun_dir: vec4<f32>,
    fog_color: vec4<f32>,
    /// x = fog_start, y = fog_end, z = enabled (1.0 or 0.0), w = active_light_count
    fog_params: vec4<f32>,
    /// Up to 16 dynamic point lights (Party Lantern/Light spell, flying 3D spell orbs, nearest .PVL torches): xyz = world pos, w = radius
    light_pos_range: array<vec4<f32>, 16>,
    /// xyz = rgb intensity (with organic flicker pre-applied), w = specular boost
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

/// Soft highlight rolloff so overlapping bright torches & spell orbs stay warm and rich instead of harsh clipping.
fn soft_tonemap(c: vec3<f32>) -> vec3<f32> {
    return clamp(c / (vec3<f32>(1.0) + max(c - vec3<f32>(0.82), vec3<f32>(0.0)) * 0.55), vec3<f32>(0.0), vec3<f32>(1.0));
}

@fragment
fn fs_main(in: WorldVarying) -> @location(0) vec4<f32> {
    let tex = textureSample(t_albedo, s_albedo, in.uv);
    // Hard alpha-test cutout for foliage, grates, and decals; solid walls always have tex.a == 1.0
    if tex.a < 0.45 {
        discard;
    }

    let n = normalize(in.normal);
    let v = normalize(camera.camera_pos.xyz - in.world_pos);
    let sun = max(dot(n, normalize(camera.sun_dir.xyz)), 0.0);
    // Pre-baked .PVL vertex radiance with a clean ambient floor
    let baked = max(in.color.rgb, vec3<f32>(0.14, 0.14, 0.16));
    var lit = baked * (0.82 + 0.28 * sun);
    var spec_accum = vec3<f32>(0.0);

    // Dynamic point lights (Party Light spell, flying 3D spell orbs, flickering .PVL torches/runes)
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
            let ndotl = max(dot(n, ldir), 0.32);
            let lc = camera.light_color[i].rgb;
            lit = lit + lc * (smooth_atten * ndotl * 0.65);

            // Subtle Blinn-Phong sheen on nearby stone/metal from torches & spell orbs
            let h = normalize(ldir + v);
            let s = pow(max(dot(n, h), 0.0), 18.0) * smooth_atten * 0.16 * camera.light_color[i].w;
            spec_accum = spec_accum + lc * s;
        }
    }

    var rgb = soft_tonemap(tex.rgb * lit + spec_accum);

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
    let t = camera.camera_pos.w;
    // Gentle animated UV shimmer so water & slime ripple smoothly between .IFL frame ticks
    let wave_uv = in.uv + vec2<f32>(
        sin(in.world_pos.x * 0.0035 + t * 1.9) * 0.004,
        cos(in.world_pos.z * 0.0035 + t * 1.5) * 0.004
    );
    let tex = textureSample(t_albedo, s_albedo, wave_uv);
    if tex.a < 0.10 {
        discard;
    }

    // Subtle multi-wave normal perturbation for living specular reflections
    let wx = sin(in.world_pos.x * 0.006 + t * 2.4) * 0.08 + cos(in.world_pos.z * 0.0045 - t * 1.7) * 0.06;
    let wz = cos(in.world_pos.z * 0.006 + t * 2.1) * 0.08 + sin(in.world_pos.x * 0.0045 + t * 1.3) * 0.06;
    let n = normalize(in.normal + vec3<f32>(wx, 0.0, wz));

    let l = normalize(camera.sun_dir.xyz);
    let v = normalize(camera.camera_pos.xyz - in.world_pos);
    let h = normalize(l + v);
    let sun = max(dot(n, l), 0.0);
    var spec_rgb = vec3<f32>(0.85, 0.94, 1.0) * (pow(max(dot(n, h), 0.0), 28.0) * 0.30);

    let baked = max(in.color.rgb, vec3<f32>(0.22, 0.28, 0.34));
    var lit = baked * (0.85 + 0.25 * sun);

    // Dynamic point lights + sparkling torch/spell reflections across water & slime!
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
            let ndotl = max(dot(n, ldir), 0.30);
            let lc = camera.light_color[i].rgb;
            lit = lit + lc * (smooth_atten * ndotl * 0.55);

            let lh = normalize(ldir + v);
            let lspec = pow(max(dot(n, lh), 0.0), 32.0) * smooth_atten * 0.45 * camera.light_color[i].w;
            spec_rgb = spec_rgb + lc * lspec;
        }
    }

    var rgb = soft_tonemap(tex.rgb * lit + spec_rgb);

    if camera.fog_params.z > 0.5 {
        let dist = length(in.world_pos - camera.camera_pos.xyz);
        let fog_t = clamp(
            (dist - camera.fog_params.x) / max(camera.fog_params.y - camera.fog_params.x, 1.0),
            0.0,
            0.90
        );
        rgb = mix(rgb, camera.fog_color.rgb, fog_t);
    }

    return vec4<f32>(rgb, 0.64);
}
