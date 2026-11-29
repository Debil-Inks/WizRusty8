struct UiVertex {
    @location(0) pos: vec2<f32>,
    @location(1) uv: vec2<f32>,
};

struct UiVarying {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_main(v: UiVertex) -> UiVarying {
    var out: UiVarying;
    out.clip_pos = vec4<f32>(v.pos, 0.0, 1.0);
    out.uv = v.uv;
    return out;
}

@group(0) @binding(0)
var t_sprite: texture_2d<f32>;
@group(0) @binding(1)
var s_sprite: sampler;

@fragment
fn fs_main(in: UiVarying) -> @location(0) vec4<f32> {
    let color = textureSample(t_sprite, s_sprite, in.uv);
    if color.a < 0.01 {
        discard;
    }
    return color;
}
