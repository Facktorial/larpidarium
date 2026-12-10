// ASCII pass. Mirrors glyph::Grid::from_image with one scene texel per cell:
// brightness -> levels + gamma -> glyph from the atlas; colour from the grey or crimson ramp.

struct AsciiParams {
    grid: vec4<f32>,    // cols, rows, glyph count, accent threshold
    tone: vec4<f32>,    // black, white, gamma, background
    lens: vec4<f32>,    // grey ramp length, accent ramp length, UI columns, UI rows
    dim: vec4<f32>,     // x world brightness (below 1 in dialogue), y outline on, z 1 = UI only, w unused
    greys: array<vec4<f32>, 12>,
    accents: array<vec4<f32>, 12>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> params: AsciiParams;
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var scene_texture: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(2) var scene_sampler: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(3) var atlas_texture: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(4) var atlas_sampler: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(5) var karel_texture: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(6) var karel_sampler: sampler;
// UI layer: one texel per UI cell = (glyph index, fg ink code, bg ink code, present) / 255.
// Mirrors glyph::UiGrid::render.
@group(constants::MATERIAL_BIND_GROUP) @binding(7) var ui_texture: texture_2d<f32>;
// kino8 text atlas, 8x8 glyphs in rows: red = ink, green = opaque.
@group(constants::MATERIAL_BIND_GROUP) @binding(8) var text_texture: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(9) var drawn_texture: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(10) var drawn_sampler: sampler;

// The scene image has one texel per fine cell. Everything is drawn in real ASCII glyphs, one per
// ASCII_CELL x ASCII_CELL fine cells (8 px). Karel alone (alpha of his own render) is drawn per
// fine cell (4 px) in solid blocks, with a stronger tone curve.
const ASCII_CELL: f32 = 2.0;
// Glyphs 0..12 of the atlas are the mixed ramp ` .-:=+*#@▒▓█`; glyph 12 is `░`.
const MIXED_LEN: f32 = 12.0;
// Karel's tone curve: darker black point, early white, so he is contrasted against the frame.
const KAREL_BLACK: f32 = 0.03;
const KAREL_WHITE: f32 = 0.85;
const KAREL_GAMMA: f32 = 0.9;
// How much redder than green/blue a pixel of Karel must be to be drawn crimson.
const KAREL_ACCENT: f32 = 0.6;

// Only the fields this shader reads; locations match bevy's mesh2d VertexOutput.
struct FragmentInput {
    @builtin(position) position: vec4<f32>,
    @location(2) uv: vec2<f32>,
}

fn linear_to_srgb(c: vec3<f32>) -> vec3<f32> {
    let lo = c * 12.92;
    let hi = 1.055 * pow(c, vec3<f32>(1.0 / 2.4)) - 0.055;
    return select(hi, lo, c <= vec3<f32>(0.0031308));
}

fn pick(accent: bool, t: f32) -> vec3<f32> {
    if accent {
        let i = u32(round(t * (params.lens.y - 1.0)));
        return params.accents[i].rgb;
    }
    let i = u32(round(t * (params.lens.x - 1.0)));
    return params.greys[i].rgb;
}

// A UI ink code: greys are 0..16, accents 16..32 (glyph::Ink::code).
fn ink(code: u32) -> vec3<f32> {
    if code >= 16u {
        return params.accents[min(code - 16u, u32(params.lens.y) - 1u)].rgb;
    }
    return params.greys[min(code, u32(params.lens.x) - 1u)].rgb;
}

@fragment
fn fragment(in: FragmentInput) -> @location(0) vec4<f32> {
    let grid = params.grid.xy;
    let glyphs = params.grid.z;
    let fine = floor(in.uv * grid);

    // UI layer on top of everything; transparent glyph pixels fall through to the world.
    let ui_pos = in.uv * params.lens.zw;
    let ui = textureLoad(ui_texture, vec2<i32>(floor(ui_pos)), 0);
    if ui.a > 0.5 {
        let gi = u32(round(ui.r * 255.0));
        let cols = textureDimensions(text_texture).x / 8u;
        let origin = vec2<u32>(gi % cols, gi / cols) * 8u;
        let texel = origin + vec2<u32>(floor(fract(ui_pos) * 8.0));
        let tx = textureLoad(text_texture, vec2<i32>(texel), 0);
        if tx.g > 0.5 {
            let code = select(ui.b, ui.g, tx.r > 0.5);
            return vec4<f32>(ink(u32(round(code * 255.0))), 1.0);
        }
    }
    // The UI overlay pass (kino::ascii, drawn after the sprite layer so portraits never cover
    // the name tag or the choices) keeps only the UI.
    if params.dim.z > 0.5 {
        discard;
    }

    // Drawn figures (crate::sprite): full resolution, already lit and covered by the scene in
    // front of them; not turned into glyphs. A thin white outline when params.dim.y is 1.
    let d = textureSampleLevel(drawn_texture, drawn_sampler, in.uv, 0.0);
    if d.a >= 0.5 {
        return vec4<f32>(d.rgb / d.a * params.dim.x, 1.0);
    }
    if params.dim.y > 0.5 {
        let px = 3.0 / vec2<f32>(textureDimensions(drawn_texture));
        for (var dj = -1.0; dj <= 1.0; dj += 1.0) {
            for (var di = -1.0; di <= 1.0; di += 1.0) {
                // Only fully opaque pixels get an outline: plain cards are drawn at alpha 0.75
                // (kino::sprite::PLAIN_ALPHA / OUTLINE_ALPHA).
                if textureSampleLevel(drawn_texture, drawn_sampler, in.uv + vec2<f32>(di, dj) * px, 0.0).a >= 0.9 {
                    return vec4<f32>(pick(false, 1.0), 1.0);
                }
            }
        }
    }

    // Karel's pixel (alpha is a coverage mask; MSAA edges are partial, so threshold it).
    let k = textureSampleLevel(karel_texture, karel_sampler, (fine + 0.5) / grid, 0.0);
    if k.a >= 0.5 {
        let ks = linear_to_srgb(clamp(k.rgb / k.a, vec3<f32>(0.0), vec3<f32>(1.0)));
        let kluma = dot(ks, vec3<f32>(0.2126, 0.7152, 0.0722));
        let kt = pow(clamp((kluma - KAREL_BLACK) / (KAREL_WHITE - KAREL_BLACK), 0.0, 1.0), KAREL_GAMMA);
        // Karel's block ramp ` .:░▒▓█` as atlas indices.
        var blocks = array<f32, 7>(0.0, 1.0, 3.0, 12.0, 9.0, 10.0, 11.0);
        let kg = blocks[u32(round(kt * 6.0))];
        let klocal = fract(in.uv * grid);
        let kink = textureSampleLevel(atlas_texture, atlas_sampler, vec2<f32>((kg + klocal.x) / glyphs, klocal.y), 0.0).r;
        // Greys, except for strongly saturated crimson (a glowing moustache); red light spilling
        // on his coat stays below this and he stays grey.
        let kcolour = pick(ks.r - max(ks.g, ks.b) >= KAREL_ACCENT, kt);
        return vec4<f32>(mix(kcolour * pow(params.tone.w, 2.2), kcolour, kink), 1.0);
    }

    // A one-cell white border around Karel's silhouette, so he stands out of the dark street.
    for (var dj = -1.0; dj <= 1.0; dj += 1.0) {
        for (var di = -1.0; di <= 1.0; di += 1.0) {
            let n = textureSampleLevel(karel_texture, karel_sampler, (fine + vec2<f32>(di, dj) + 0.5) / grid, 0.0);
            if n.a >= 0.5 {
                return vec4<f32>(pick(false, 1.0), 1.0);
            }
        }
    }

    // The scene target holds linear values (checked against --raw stills, 2026-12-09); glyph's tone
    // curve works on sRGB-encoded values like asciify's input images, so encode first. One glyph
    // covers ASCII_CELL x ASCII_CELL texels: average them in sRGB, as `glyph::Grid::from_image`.
    let cell = floor(in.uv * grid / ASCII_CELL) * ASCII_CELL;
    let local = fract(in.uv * grid / ASCII_CELL);
    var s = vec3<f32>(0.0);
    for (var j = 0.0; j < ASCII_CELL; j += 1.0) {
        for (var i = 0.0; i < ASCII_CELL; i += 1.0) {
            let lin = textureSampleLevel(scene_texture, scene_sampler, (cell + vec2<f32>(i, j) + 0.5) / grid, 0.0).rgb;
            s += linear_to_srgb(clamp(lin, vec3<f32>(0.0), vec3<f32>(1.0)));
        }
    }
    s = s / (ASCII_CELL * ASCII_CELL);
    let luma = dot(s, vec3<f32>(0.2126, 0.7152, 0.0722));
    let span = max(params.tone.y - params.tone.x, 0.001);
    let t = pow(clamp((luma - params.tone.x) / span, 0.0, 1.0), max(params.tone.z, 0.001)) * params.dim.x;

    let g = round(t * (MIXED_LEN - 1.0));
    let atlas_uv = vec2<f32>((g + local.x) / glyphs, local.y);
    let glyph_ink = textureSampleLevel(atlas_texture, atlas_sampler, atlas_uv, 0.0).r;

    let accent = s.r - max(s.g, s.b) >= params.grid.w;
    let colour = pick(accent, t);
    // glyph scales the background in sRGB; k in sRGB is about k^2.2 in linear.
    let background = colour * pow(params.tone.w, 2.2);
    return vec4<f32>(mix(background, colour, glyph_ink), 1.0);
}
