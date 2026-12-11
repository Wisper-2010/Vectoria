// Floor with markings: lines every 1 m and 10 m are drawn right in the material.
// Line width is in screen pixels, and where cells get smaller than a pixel the
// lines fade out smoothly, so there is no shimmer or jagged edges far away.

import bevy_pbr::render::{
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
    forward_io::{VertexOutput, FragmentOutput},
};
// 1 - on a line, 0 - between lines. step - distance between lines, m.
fn grid(p: vec2<f32>, step: f32, width: f32) -> f32 {
    let q = p / step;
    let px = max(fwidth(q), vec2<f32>(1e-6));
    let d = abs(fract(q - 0.5) - 0.5) / px;
    let line = clamp(0.5 + width * 0.5 - d, vec2<f32>(0.0), vec2<f32>(1.0));
    let fade = 1.0 - smoothstep(vec2<f32>(0.08), vec2<f32>(0.35), px);
    let l = line * fade;
    return max(l.x, l.y);
}

// Colour of every floor point: regular Bevy lighting plus the grid lines.
@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    var pbr_input = pbr_input_from_standard_material(in, is_front);
    let p = in.world_position.xz;
    let dark = 1.0 - max(grid(p, 1.0, 1.0) * 0.17, grid(p, 10.0, 1.6) * 0.34);
    pbr_input.material.base_color = vec4<f32>(pbr_input.material.base_color.rgb * dark, pbr_input.material.base_color.a);
    pbr_input.material.emissive = vec4<f32>(pbr_input.material.emissive.rgb * dark, pbr_input.material.emissive.a);

    var out: FragmentOutput;
    out.color = apply_pbr_lighting(pbr_input);
    out.color = main_pass_post_lighting_processing(pbr_input, out.color);
    return out;
}