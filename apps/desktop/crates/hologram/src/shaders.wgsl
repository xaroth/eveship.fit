// The numbers that set the look come from src/shaders.ts of @eveshipfit/hologram.

struct Scene {
    eye: vec3f,
    // In the size of the hull.
    grid_height: f32,
    right: vec3f,
    grid_cell: f32,
    up: vec3f,
    hull_size: f32,
    forward: vec3f,
    hull_centre: vec3f,
}

@group(0) @binding(0) var<uniform> scene: Scene;
@group(0) @binding(1) var smooth_sampler: sampler;
@group(1) @binding(0) var image: texture_2d<f32>;
@group(1) @binding(0) var nebula: texture_cube<f32>;
@group(1) @binding(0) var light: texture_2d<f32>;
@group(1) @binding(1) var mean: texture_2d<f32>;

const FOCAL = 1.762;
const SHOULDER = 4.5;

// EVE turns light into colour with a soft shoulder before white.
fn shoulder(light: vec3f) -> vec3f {
    return pow(1.0 - exp(-pow(light, vec3f(SHOULDER))), vec3f(1.0 / SHOULDER));
}

fn unshoulder(colour: vec3f) -> vec3f {
    return pow(-log(1.0 - pow(min(colour, vec3f(0.999)), vec3f(SHOULDER))), vec3f(1.0 / SHOULDER));
}

fn project(point: vec3f) -> vec4f {
    let to = point - scene.eye;
    let seen = vec3f(dot(scene.right, to), dot(scene.up, to), dot(scene.forward, to));
    return vec4f(seen.xy * FOCAL, seen.z - 0.05, seen.z);
}

struct Screen {
    @builtin(position) position: vec4f,
    @location(0) at: vec2f,
}

// A triangle over the whole image.
@vertex
fn screen(@builtin(vertex_index) index: u32) -> Screen {
    let at = vec2f(f32(index & 1), f32(index >> 1)) * 4.0 - 1.0;
    return Screen(vec4f(at, 0.0, 1.0), at);
}

@fragment
fn draw_nebula(in: Screen) -> @location(0) vec4f {
    let direction = scene.right * in.at.x / FOCAL + scene.up * in.at.y / FOCAL + scene.forward;
    // The gradients of the direction are smooth also where it goes from one face of the cube to the next.
    let colour = textureSampleGrad(nebula, smooth_sampler, direction, dpdx(direction), dpdy(direction));
    return vec4f(unshoulder(colour.rgb), 0.0);
}

struct HullPoint {
    @builtin(position) position: vec4f,
    @location(0) point: vec3f,
    @location(1) normal: vec3f,
    @location(2) at: vec2f,
}

@vertex
fn hull(@location(0) position: vec3f, @location(1) normal: vec3f, @location(2) uv: vec2f) -> HullPoint {
    let point = (position - scene.hull_centre) / scene.hull_size;
    return HullPoint(project(point), point, normal, uv);
}

fn detailed_normal(in: HullPoint) -> vec3f {
    let normal = normalize(in.normal);
    // Which way u and v go over the surface. The y of the screen goes down here, and up in WebGL.
    let across = cross(-dpdy(in.point), normal);
    let down = cross(normal, dpdx(in.point));
    let dx = dpdx(in.at);
    let dy = -dpdy(in.at);
    let u = across * dx.x + down * dy.x;
    let v = across * dx.y + down * dy.y;
    let size = inverseSqrt(max(max(dot(u, u), dot(v, v)), 1e-20));

    let tilt = textureSample(image, smooth_sampler, in.at).xy * 2.0 - 1.0;
    return normalize((u * tilt.x - v * tilt.y) * size + normal * sqrt(max(0.0, 1.0 - dot(tilt, tilt))));
}

override strength: f32 = 1.0;

@fragment
fn draw_hull(in: HullPoint) -> @location(0) vec4f {
    let facing = saturate(dot(detailed_normal(in), normalize(scene.eye - in.point)));
    // Alpha holds the light of the ship apart, by which EVE dims what is behind it.
    return vec4f(strength * 1.25 * (1.0 - facing));
}

struct GridPoint {
    @builtin(position) position: vec4f,
    @location(0) point: vec3f,
}

@vertex
fn grid(@builtin(vertex_index) index: u32) -> GridPoint {
    let corner = vec2f(f32(index & 1), f32(index >> 1)) * 120.0 - 60.0;
    let point = vec3f(corner.x, scene.grid_height, corner.y);
    return GridPoint(project(point), point);
}

// Where the lines are in the texture.
const LINES = vec2f(0.86, 0.98);

@fragment
fn draw_grid(in: GridPoint) -> @location(0) vec4f {
    let line = textureSample(image, smooth_sampler, in.point.xz / scene.grid_cell + LINES).r;
    let fade = 1.0 / (1.0 + exp((distance(in.point, scene.eye) - 13.8) / 3.0));
    return vec4f(pow(line, 1.174) * fade * vec3f(0.953, 1.205, 1.561), 0.0);
}

@fragment
fn shrink(in: Screen) -> @location(0) vec4f {
    return textureSampleLevel(image, smooth_sampler, in.at * vec2f(0.5, -0.5) + 0.5, 0.0);
}

// The mean light of the ship above which EVE dims what is behind it, and how much.
const BRIGHT_SHIP = 0.041;
const DIMMING = 0.56;

@fragment
fn finish(in: Screen) -> @location(0) vec4f {
    let ship = textureLoad(mean, vec2i(0), 0).a;
    let dim = min(1.0, pow(BRIGHT_SHIP / max(ship, 1e-4), DIMMING));
    // The light of the ship is white, and in alpha too.
    let here = textureLoad(light, vec2i(in.position.xy), 0);
    return vec4f(shoulder((here.rgb - here.a) * dim + here.a), 1.0);
}
