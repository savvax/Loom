
@group(0) @binding(6) var beneath: texture_2d<f32>;
@group(0) @binding(7) var<uniform> tint_values: array<vec4f, 13>;

fn frame_color(color: vec4f) -> vec4f {
    return round(saturate(color) * 255.0) / 255.0;
}

fn joined(pos: vec4f, color: vec4f, rim: f32, tint: f32, values: array<vec4f, 13>) -> vec4f {
    if (rim == 0.0 && tint <= 0.0) { return color; }
    let src = saturate(color);
    var below = vec4f(0.0);
    if (src.a < 1.0) { below = textureLoad(beneath, vec2i(pos.xy), 0); }
    var result = frame_color(src + below * (1.0 - src.a));
    if (tint > 0.0) {
        result = frame_color(vibrant(tint, result, values, value(values, 33) > 0.0));
    }
    if (rim != 0.0) { result = enc4p(vibrant(rim, lin4p(result), V, false)); }
    if (src.a == 1.0 || below.a == 1.0) { return result; }
    let a = saturate((result.a - below.a) / (1.0 - below.a));
    return vec4f(result.rgb - below.rgb * (1.0 - a), a);
}

@fragment fn glass_rim_frag(@builtin(position) pos: vec4f) -> @location(0) vec4f {
    let pt = canvas_point(pos);
    let s = scene_sdf(pt, false);
    return joined(pos, vec4f(glass_color(pos, s)), rim_amount(pt, vec4f(s)), 0.0, V);
}

@fragment fn glass_tint_rim_frag(@builtin(position) pos: vec4f) -> @location(0) vec4f {
    let pt = canvas_point(pos);
    let s = scene_sdf(pt, false);
    let tint = tint_amount(pt, f32(s.x), tint_values);
    return joined(pos, vec4f(glass_color(pos, s)), rim_amount(pt, vec4f(s)), tint, tint_values);
}
