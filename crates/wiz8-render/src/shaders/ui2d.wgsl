// Resolution-independent GPU Vector SDF + Sprite UI shader for WizRusty8 (Milestone 25).
// Supports crisp anti-aliased Gothic-Bronze framed panels, beveled glass gauges, and circular
// bronze medallions/eyes at ANY display resolution (1080p, 1440p, 4K, ultrawide).

struct UiVertex {
    @location(0) pos: vec2<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) color: vec4<f32>,
    @location(3) extra_color: vec4<f32>,
    /// x = mode (0=Sprite/Rect, 1=Vector Panel, 2=Vector Gauge, 3=Vector Medallion/Eye)
    /// y = virtual width, z = virtual height, w = arg (corner radius / fill frac / eye flag)
    @location(4) vparams: vec4<f32>,
};

struct UiVarying {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec4<f32>,
    @location(2) extra_color: vec4<f32>,
    @location(3) vparams: vec4<f32>,
};

@vertex
fn vs_main(v: UiVertex) -> UiVarying {
    var out: UiVarying;
    out.clip_pos = vec4<f32>(v.pos, 0.0, 1.0);
    out.uv = v.uv;
    out.color = v.color;
    out.extra_color = v.extra_color;
    out.vparams = v.vparams;
    return out;
}

@group(0) @binding(0)
var t_sprite: texture_2d<f32>;
@group(0) @binding(1)
var s_sprite: sampler;

fn sd_round_box(p: vec2<f32>, b: vec2<f32>, r: f32) -> f32 {
    let q = abs(p) - b + vec2<f32>(r, r);
    return length(max(q, vec2<f32>(0.0, 0.0))) + min(max(q.x, q.y), 0.0) - r;
}

@fragment
fn fs_main(in: UiVarying) -> @location(0) vec4<f32> {
    let mode = in.vparams.x;

    // Mode 0: Standard textured sprite, bitmap font glyph, or solid rect
    if mode < 0.5 {
        let tex = textureSample(t_sprite, s_sprite, in.uv);
        let out_col = tex * in.color;
        if out_col.a < 0.005 {
            discard;
        }
        return out_col;
    }

    let size = max(in.vparams.yz, vec2<f32>(2.0, 2.0));
    let local = (in.uv - vec2<f32>(0.5, 0.5)) * size;
    let half_sz = size * 0.5;

    // Mode 1: Vector Gothic-Bronze / Carved Stone Framed Panel (resolution-independent SDF)
    if mode < 1.5 {
        let min_dim = min(size.x, size.y);
        let radius = clamp(in.vparams.w, 1.0, min_dim * 0.35);
        let d = sd_round_box(local, half_sz - vec2<f32>(0.4, 0.4), radius);
        let aa = max(fwidth(d), 0.35);
        let outer_cov = 1.0 - smoothstep(-aa, aa, d);
        if outer_cov < 0.005 {
            discard;
        }

        // Border thickness adapts cleanly to small buttons vs large modals
        let border_w = select(1.4, 2.2, min_dim >= 36.0);
        // Directional 3D bronze bevel lighting (top-left bright gold, bottom-right deep shadow)
        let diag = clamp(((-local.x / max(half_sz.x, 1.0)) + (-local.y / max(half_sz.y, 1.0))) * 0.5, -1.0, 1.0);
        let rim_shade = 0.80 + 0.32 * diag;
        let rim_col = clamp(in.extra_color.rgb * rim_shade, vec3<f32>(0.0), vec3<f32>(1.0));

        // Subtle brushed vertical slate gradient inside the panel
        let v_grad = 1.0 + (0.5 - in.uv.y) * 0.24;
        var fill_rgb = clamp(in.color.rgb * v_grad, vec3<f32>(0.0), vec3<f32>(1.0));
        // Subtle recessed inner shadow groove just inside the bronze border
        let inner_groove = smoothstep(-border_w - 2.2, -border_w - 0.3, d) * (1.0 - smoothstep(-border_w - 0.3, -border_w + 0.3, d));
        fill_rgb = fill_rgb * (1.0 - 0.38 * inner_groove);

        let is_border = smoothstep(-border_w - aa, -border_w + aa, d);
        var rgb = mix(fill_rgb, rim_col, is_border);
        var alpha = mix(in.color.a, in.extra_color.a, is_border) * outer_cov;

        // Corner brass rivets on larger HUD cards & modals
        if min_dim >= 42.0 {
            let inset = vec2<f32>(4.2, 4.2);
            let corner_p = abs(local) - (half_sz - inset);
            let rd = length(corner_p) - 1.55;
            let rivet_cov = 1.0 - smoothstep(-aa, aa, rd);
            if rivet_cov > 0.01 {
                let spec = clamp(1.0 - length(corner_p + vec2<f32>(0.45, 0.45)) * 0.45, 0.0, 1.0);
                let brass = clamp(in.extra_color.rgb * (0.95 + 0.45 * spec), vec3<f32>(0.0), vec3<f32>(1.0));
                rgb = mix(rgb, brass, rivet_cov);
                alpha = max(alpha, rivet_cov * outer_cov);
            }
        }

        return vec4<f32>(rgb, alpha);
    }

    // Mode 2: Vector Glossy Beveled Gauge Bar (HP / SP / Stamina / Boss Health)
    if mode < 2.5 {
        let radius = min(half_sz.y, 2.5);
        let d = sd_round_box(local, half_sz - vec2<f32>(0.25, 0.25), radius);
        let aa = max(fwidth(d), 0.35);
        let cov = 1.0 - smoothstep(-aa, aa, d);
        if cov < 0.005 {
            discard;
        }
        let frac = clamp(in.vparams.w, 0.0, 1.0);
        let fill_cov = 1.0 - smoothstep(frac - 0.005, frac + 0.005, in.uv.x);
        // Glossy glass specular highlight along the upper 45% of the bar
        let gloss = smoothstep(0.52, 0.08, in.uv.y) * 0.26;
        let depth = 0.78 + 0.22 * (1.0 - in.uv.y);
        let fill_rgb = clamp(in.color.rgb * depth + vec3<f32>(gloss), vec3<f32>(0.0), vec3<f32>(1.0));
        let track_rgb = in.extra_color.rgb * (0.85 + 0.15 * in.uv.y);
        var rgb = mix(track_rgb, fill_rgb, fill_cov);
        // Crisp thin bronze rim around the gauge
        let rim = smoothstep(-0.85 - aa, -0.85 + aa, d);
        rgb = mix(rgb, vec3<f32>(0.58, 0.48, 0.28), rim * 0.85);
        return vec4<f32>(rgb, max(in.color.a, in.extra_color.a) * cov);
    }

    // Mode 3: Circular Bronze-Rimmed Vector Medallion (Compass Dial & Glowing Threat Eye)
    let r = min(half_sz.x, half_sz.y) - 0.5;
    let dist = length(local);
    let d = dist - r;
    let aa = max(fwidth(d), 0.35);
    let cov = 1.0 - smoothstep(-aa, aa, d);
    if cov < 0.005 {
        discard;
    }
    let rim_w = max(r * 0.19, 1.8);
    let is_rim = smoothstep(-rim_w - aa, -rim_w + aa, d);
    let light = clamp((-local.x - local.y) / max(r, 1.0) * 0.5, -1.0, 1.0);
    let rim_rgb = clamp(in.extra_color.rgb * (0.82 + 0.34 * light), vec3<f32>(0.0), vec3<f32>(1.0));

    var inner_rgb = in.color.rgb;
    if in.vparams.w > 0.5 {
        // Glowing Wizardry 8 Threat Eye: radial iris glow + dark vertical slit pupil + glass glint
        let nr = dist / max(r - rim_w, 1.0);
        let iris_glow = clamp(1.18 - nr * 0.65, 0.25, 1.15);
        inner_rgb = clamp(in.color.rgb * iris_glow, vec3<f32>(0.0), vec3<f32>(1.0));
        // Almond / vertical cat-eye pupil
        let pupil_d = length(vec2<f32>(local.x * 2.1, local.y * 0.95)) - (r * 0.32);
        let pupil_cov = 1.0 - smoothstep(-aa, aa, pupil_d);
        inner_rgb = mix(inner_rgb, vec3<f32>(0.03, 0.03, 0.05), pupil_cov * 0.92);
        // Specular catch-light dot
        let glint_d = length(local + vec2<f32>(r * 0.22, r * 0.24)) - (r * 0.13);
        let glint = 1.0 - smoothstep(-aa, aa, glint_d);
        inner_rgb = clamp(inner_rgb + vec3<f32>(0.85) * glint, vec3<f32>(0.0), vec3<f32>(1.0));
    } else {
        // Dark obsidian compass face with subtle radial vignette
        let nr = dist / max(r - rim_w, 1.0);
        inner_rgb = in.color.rgb * (1.12 - 0.32 * nr * nr);
    }

    let rgb = mix(inner_rgb, rim_rgb, is_rim);
    let alpha = mix(in.color.a, in.extra_color.a, is_rim) * cov;
    return vec4<f32>(rgb, alpha);
}
