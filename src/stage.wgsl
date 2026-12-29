// The wgpu stage: the scene pass draws a pane's
// triangles offscreen, then a bright pass, two blur layers and a
// composite add a gentle bloom.
//
// Colors stay in egui's convention throughout: premultiplied, gamma-encoded
// sRGB. So a shape blends exactly as it did with egui's painter, and the
// bloom threshold of 27% means 27% as you see it on screen.

// ---- Scene pass -----------------------------------------------------------

struct SceneOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) color: vec4<f32>,
};

@vertex
fn vs_seen(@location(0) pos: vec3<f32>, @location(1) seen: vec4<f32>) -> SceneOut {
    var out: SceneOut;
    out.pos = vec4<f32>(pos, 1.0);
    out.color = seen;
    return out;
}

@vertex
fn vs_hidden(@location(0) pos: vec3<f32>, @location(2) hidden: vec4<f32>) -> SceneOut {
    var out: SceneOut;
    out.pos = vec4<f32>(pos, 1.0);
    out.color = hidden;
    return out;
}

// Where a function is undefined its wash is fully transparent. There is no
// surface there, so it must not hide what is behind.
@fragment
fn fs_scene(input: SceneOut) -> @location(0) vec4<f32> {
    if input.color.a <= 0.0 {
        discard;
    }
    return input.color;
}

// ---- Dots -----------------------------------------------------------------

struct Dot {
    @location(0) pos: vec3<f32>,
    @location(1) radius: vec2<f32>,
    @location(2) rim: f32,
    // In view, and behind a wash.
    @location(3) alpha: vec2<f32>,
    @location(4) color: vec4<f32>,
};

struct DotOut {
    @builtin(position) pos: vec4<f32>,
    // -1..1 across the dot.
    @location(0) at: vec2<f32>,
    @location(1) @interpolate(flat) color: vec4<f32>,
    @location(2) @interpolate(flat) rim: f32,
};

fn dot_corner(i: u32, d: Dot, alpha: f32) -> DotOut {
    // The corners of two triangles: 0 1 2, 2 1 3.
    let k = select(i, array<u32, 3>(2u, 1u, 3u)[i % 3u], i >= 3u);
    let at = vec2<f32>(f32(k & 1u), f32(k >> 1u)) * 2.0 - 1.0;
    var out: DotOut;
    out.pos = vec4<f32>(d.pos.xy + at * d.radius, d.pos.z, 1.0);
    out.at = at;
    out.color = vec4<f32>(d.color.rgb * alpha, alpha);
    out.rim = d.rim;
    return out;
}

@vertex
fn vs_dot_seen(@builtin(vertex_index) i: u32, d: Dot) -> DotOut {
    return dot_corner(i, d, d.alpha.x);
}

@vertex
fn vs_dot_hidden(@builtin(vertex_index) i: u32, d: Dot) -> DotOut {
    return dot_corner(i, d, d.alpha.y);
}

@fragment
fn fs_dot(input: DotOut) -> @location(0) vec4<f32> {
    return input.color * (1.0 - smoothstep(1.0 - input.rim, 1.0, length(input.at)));
}

// ---- Full-screen passes ---------------------------------------------------

struct Full {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

// One triangle that covers the viewport; uv runs 0..1 with y down.
@vertex
fn vs_full(@builtin(vertex_index) i: u32) -> Full {
    let uv = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    var out: Full;
    out.pos = vec4<f32>(uv * vec2<f32>(2.0, -2.0) + vec2<f32>(-1.0, 1.0), 0.0, 1.0);
    out.uv = uv;
    return out;
}

@group(0) @binding(0) var t0: texture_2d<f32>;
@group(0) @binding(1) var t1: texture_2d<f32>;
@group(0) @binding(2) var t2: texture_2d<f32>;
@group(0) @binding(3) var samp: sampler;
// xy: blur step in uv units; z: bloom strength; w: bloom threshold.
@group(0) @binding(4) var<uniform> params: vec4<f32>;

fn luma(c: vec3<f32>) -> f32 {
    return dot(c, vec3<f32>(0.2126, 0.7152, 0.0722));
}

// Keeps what is brighter than the threshold, with a short soft knee above it
// so that a slowly brightening color does not switch its bloom on abruptly.
@fragment
fn fs_bright(input: Full) -> @location(0) vec4<f32> {
    let c = textureSampleLevel(t0, samp, input.uv, 0.0).rgb;
    let keep = smoothstep(params.w, params.w + 0.1, luma(c));
    return vec4<f32>(c * keep, 1.0);
}

// One direction of a 13-tap Gaussian (sigma = 3 taps).
@fragment
fn fs_blur(input: Full) -> @location(0) vec4<f32> {
    var sum = vec3<f32>(0.0);
    var weights = 0.0;
    for (var k = -6; k <= 6; k++) {
        let x = f32(k);
        let w = exp(-x * x / 18.0);
        sum += w * textureSampleLevel(t0, samp, input.uv + params.xy * x, 0.0).rgb;
        weights += w;
    }
    return vec4<f32>(sum / weights, 1.0);
}

// The fog over the scene, with its opacity.
@fragment
fn fs_over(input: Full) -> @location(0) vec4<f32> {
    return textureSampleLevel(t0, samp, input.uv, 0.0);
}

@fragment
fn fs_copy(input: Full) -> @location(0) vec4<f32> {
    return vec4<f32>(textureSampleLevel(t0, samp, input.uv, 0.0).rgb, 1.0);
}

// Scene plus both blur layers, each at the bloom strength.
fn composite(uv: vec2<f32>) -> vec3<f32> {
    let scene = textureSampleLevel(t0, samp, uv, 0.0).rgb;
    let tight = textureSampleLevel(t1, samp, uv, 0.0).rgb;
    let wide = textureSampleLevel(t2, samp, uv, 0.0).rgb;
    return min(scene + params.z * (tight + wide), vec3<f32>(1.0));
}

// For an Rgba8Unorm or Bgra8Unorm window surface, which egui prefers.
@fragment
fn fs_composite_gamma(input: Full) -> @location(0) vec4<f32> {
    return vec4<f32>(composite(input.uv), 1.0);
}

// For an sRGB surface, which expects linear values.
@fragment
fn fs_composite_linear(input: Full) -> @location(0) vec4<f32> {
    let c = composite(input.uv);
    let lower = c / 12.92;
    let higher = pow((c + vec3<f32>(0.055)) / 1.055, vec3<f32>(2.4));
    return vec4<f32>(select(higher, lower, c < vec3<f32>(0.04045)), 1.0);
}

// ---- Fog ------------------------------------------------------------------

struct Fog {
    // Where the eye is, and how much of the fog shows behind a wash.
    eye: vec3<f32>,
    through: f32,
    // The ray through a pixel is forward + x right + y up, with x and y from -1
    // to 1. It is as long as it takes to get 1 farther in front of the eye.
    right: vec3<f32>,
    // How opaque a unit of length is at full strength.
    thickness: f32,
    up: vec3<f32>,
    // The strength is the size of the value to this power.
    exponent: f32,
    forward: vec3<f32>,
    // From values in the volume to levels of the palette.
    to_level: f32,
    // Corners of the volume.
    low: vec3<f32>,
    // Of a voxel.
    side: f32,
    high: vec3<f32>,
    painted: f32,
    near: vec4<f32>,
    // From level -1 to 1.
    palette: array<vec4<f32>, 65>,
};

// Value, distance to the surface in voxels (less than 0 inside), how much fog
// there is on the way to the light, in units of length at full strength, and how
// far the outside of the fog is turned to the light, from -1 to 1.
@group(0) @binding(0) var volume: texture_3d<f32>;
@group(0) @binding(1) var washes: texture_depth_2d;
@group(0) @binding(4) var<uniform> fog: Fog;

fn palette(level: f32) -> vec3<f32> {
    let x = (clamp(level, -1.0, 1.0) + 1.0) * 32.0;
    let i = min(u32(x), 63u);
    return mix(fog.palette[i].rgb, fog.palette[i + 1u].rgb, x - f32(i));
}

// Walks along the ray through the volume and adds up what the fog there sends
// to the eye.
@fragment
fn fs_fog(input: Full) -> @location(0) vec4<f32> {
    let at = vec2<f32>(input.uv.x * 2.0 - 1.0, 1.0 - input.uv.y * 2.0);
    let ray = fog.forward + at.x * fog.right + at.y * fog.up;
    // Where it enters and leaves, in distance in front of the eye.
    let a = (fog.low - fog.eye) / ray;
    let b = (fog.high - fog.eye) / ray;
    let first = min(a, b);
    let last = max(a, b);
    let start = max(max(first.x, first.y), max(first.z, fog.near.x));
    let end = min(last.x, min(last.y, last.z));
    if start >= end {
        return vec4<f32>(0.0);
    }
    // Depth is near / distance.
    let pixel = vec2<i32>(input.uv * vec2<f32>(textureDimensions(washes)));
    let wash = fog.near.x / max(textureLoad(washes, pixel, 0), 1e-9);

    let long = length(ray);
    let steps = clamp(ceil((end - start) * long / (0.8 * fog.side)), 1.0, 256.0);
    let step = (end - start) / steps;
    // Each pixel starts a little elsewhere, or the steps would show as bands.
    let noise = fract(52.9829189 * fract(dot(input.pos.xy, vec2<f32>(0.06711056, 0.00583715))));
    var light = vec3<f32>(0.0);
    var clear = 1.0;
    for (var i = 0.0; i < steps; i += 1.0) {
        let w = start + (i + noise) * step;
        let p = fog.eye + w * ray;
        let here = textureSampleLevel(volume, samp, (p - fog.low) / (fog.high - fog.low), 0.0);
        let inside = clamp(0.5 - here.y, 0.0, 1.0);
        // Full strength is approached, not cut off, or its edge would show.
        let most = pow(max(abs(here.x), 1e-6), fog.exponent);
        let strength = (1.0 - exp(-1.5 * most)) * inside;
        if strength > 0.0005 {
            var opacity = 1.0 - exp(-fog.thickness * strength * step * long);
            opacity *= select(1.0, fog.through, w > wash);
            // Darker where it is turned away from the light or in the shadow of
            // other fog, but not black.
            let shadow = 0.45 + 0.55 * exp(-0.3 * fog.thickness * here.z);
            let lit = 0.18 + 1.0 * (0.5 + 0.5 * here.w) * shadow;
            light += clear * opacity * lit * palette(here.x * fog.to_level);
            clear *= 1.0 - opacity;
            if clear < 0.005 {
                break;
            }
        }
    }
    return vec4<f32>(light, 1.0 - clear) * fog.painted;
}
