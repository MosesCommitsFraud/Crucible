// Metal that runs into a mould with the shape of Crucible's sign. Everything is in the units of its drawing, `k` points
// of the window each. How far the metal is, and how warm, comes from metal.rs.

const MIDDLE = vec2<f32>(268.0, 268.0);
const HEAD = vec2<f32>(347.3, 303.0);
const CORNER = vec2<f32>(48.0, 42.0);
const SPAN = 420.0;
const TURN = 6.2831853;

fn hash(p: vec2<f32>) -> f32 {
    let q = fract(p * vec2<f32>(0.1031, 0.1130));
    let r = q + dot(q, q.yx + 33.33);
    return fract((r.x + r.y) * (r.x * 7.31 + r.y));
}

fn noise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = p - i;
    let u = f * f * (3.0 - 2.0 * f);
    let low = mix(hash(i), hash(i + vec2<f32>(1.0, 0.0)), u.x);
    let high = mix(hash(i + vec2<f32>(0.0, 1.0)), hash(i + vec2<f32>(1.0, 1.0)), u.x);
    return mix(low, high, u.y);
}

fn clouds(p: vec2<f32>) -> f32 {
    return noise(p) * 0.55 + noise(p * 2.1 + 7.3) * 0.3 + noise(p * 4.3 + 1.7) * 0.15;
}

fn chart(q: vec2<f32>) -> vec3<f32> {
    let at = (q - CORNER) / SPAN;
    if (at.x <= 0.0 || at.y <= 0.0 || at.x >= 1.0 || at.y >= 1.0) {
        return vec3<f32>(0.0, 1.0, 0.0);
    }
    // The map lies over the whole element, so that the place in it is the share of the element.
    return rune_tex0(at).rgb;
}

// From the edge, more than nothing inside.
fn edge(q: vec2<f32>) -> f32 {
    return (chart(q).r - 0.5) * 24.0;
}

// The colours of the sign, from its cold strands to its light head.
fn glow_of(degrees: f32) -> vec3<f32> {
    var stops = array<vec4<f32>, 9>(
        vec4<f32>(0.729, 0.137, 0.106, 40.0),
        vec4<f32>(0.835, 0.173, 0.129, 100.0),
        vec4<f32>(0.902, 0.259, 0.173, 140.0),
        vec4<f32>(0.949, 0.373, 0.216, 180.0),
        vec4<f32>(0.980, 0.529, 0.302, 220.0),
        vec4<f32>(0.988, 0.620, 0.392, 240.0),
        vec4<f32>(1.000, 0.843, 0.694, 280.0),
        vec4<f32>(1.000, 0.945, 0.886, 300.0),
        vec4<f32>(1.000, 0.980, 0.945, 330.0),
    );
    var c = stops[0].rgb;
    for (var i = 1; i < 9; i += 1) {
        c = mix(c, stops[i].rgb, smoothstep(stops[i - 1].w, stops[i].w, degrees));
    }
    return c;
}

fn turned(p: vec2<f32>, degrees: f32) -> vec2<f32> {
    let a = degrees / 360.0 * TURN;
    return vec2<f32>(p.x * cos(a) - p.y * sin(a), p.x * sin(a) + p.y * cos(a));
}

// A spark on its way, longer the faster it is.
fn spark(q: vec2<f32>, at: vec2<f32>, speed: vec2<f32>, thick: f32) -> f32 {
    let tail = speed * 0.028;
    let to = q - at;
    let share = clamp(-dot(to, tail) / max(dot(tail, tail), 0.001), 0.0, 1.0);
    let off = length(to + tail * share);
    let core = 1.0 - smoothstep(thick * 0.4, thick, off);
    return core * (1.0 - share * 0.8) + 0.22 * exp(-off / (thick * 1.8));
}

@fragment
fn fs_main(in: RuneShaderIn) -> @location(0) vec4<f32> {
    let p = in.uv * u_rune.size;
    let k = rune_param(2u);
    // The last of it rises to the top of the head, which lies a little off the way around.
    let front = rune_param(3u) + 22.0 * smoothstep(325.0, 350.0, rune_param(3u));
    let pour = rune_param(4u);
    let done = rune_param(5u);
    let cold = rune_param(6u);
    let time = rune_param(7u);
    let rate = rune_param(8u);
    let origin = vec2<f32>(rune_param(0u), rune_param(1u));
    let still = rune_param(15u);
    var q = (p - origin) / k + MIDDLE;

    // The air above hot metal shakes a little.
    let near_head = exp(-length(q - HEAD + vec2<f32>(0.0, 50.0)) / 60.0) * smoothstep(290.0, 340.0, front);
    let shake = (noise(vec2<f32>(q.x * 0.05, q.y * 0.05 + time * 2.4)) - 0.5) * (pour * 1.2 + near_head * 2.0);
    q.x += shake * (1.0 - cold) * (1.0 - still);

    let map = chart(q);
    let deep = (map.r - 0.5) * 24.0;
    let away = map.g * 120.0;
    let pixel = 1.0 / (k * u_rune.scale);
    let step = 1.4;
    let slope = vec2<f32>(
        edge(q + vec2<f32>(step, 0.0)) - edge(q - vec2<f32>(step, 0.0)),
        edge(q + vec2<f32>(0.0, step)) - edge(q - vec2<f32>(0.0, step)),
    ) / (2.0 * step);

    let ray = q - MIDDLE;
    let far = length(ray);
    let angle = atan2(ray.y, ray.x) / TURN * 360.0;
    let s = fract((-20.0 - angle) / 360.0) * 360.0;

    // The ground: iron, lighter towards the top.
    let whole = p / u_rune.size;
    let plain = mix(vec3<f32>(0.086, 0.078, 0.075), vec3<f32>(0.052, 0.046, 0.046), whole.y);
    var c = plain;
    c += vec3<f32>(0.030, 0.027, 0.026) * exp(-length((whole - vec2<f32>(0.72, 0.0)) * vec2<f32>(1.2, 1.0)) * 2.6);
    let brushed = noise(vec2<f32>(p.x * 0.35, p.y * 2.2)) - 0.5;
    c += brushed * 0.006;

    // What the metal lights up around it.
    let lit = 1.0 - cold;
    let head_there = smoothstep(285.0, 340.0, front) * lit;
    let breath = 0.92 + 0.08 * sin(time * 1.3) * (1.0 - still);
    c += vec3<f32>(1.0, 0.42, 0.16) * exp(-length(q - HEAD) / 62.0) * 0.40 * head_there * breath;
    c += vec3<f32>(0.9, 0.22, 0.08) * exp(-length(q - HEAD) / 190.0) * 0.13 * head_there * breath;
    let covered = smoothstep(front + 6.0, front - 24.0, s) * smoothstep(8.0, 60.0, s) * (1.0 - smoothstep(325.0, 352.0, s));
    c += glow_of(s) * exp(-away / 16.0) * (0.08 + 0.10 * smoothstep(150.0, 300.0, s)) * covered * lit;
    for (var i = 0u; i < 3u; i += 1u) {
        let at = vec2<f32>(rune_param(9u + i * 2u), rune_param(10u + i * 2u));
        if (at.x > 0.0) {
            c += vec3<f32>(1.0, 0.45, 0.16) * (exp(-length(q - at) / 30.0) * 0.30 + exp(-length(q - at) / 110.0) * 0.10)
                * max(pour, 0.35 * (1.0 - smoothstep(20.0, 60.0, front))) * lit;
        }
    }

    // The mould: cut into the iron, dark at its upper edge, with a fine light at the lower one.
    let inside = smoothstep(-0.7 * pixel, 0.7 * pixel, deep);
    let rim = 1.0 - smoothstep(0.0, 5.0, deep);
    var groove = c * 0.50;
    groove *= 1.0 - rim * clamp(slope.y, 0.0, 1.0) * 0.75;
    groove += vec3<f32>(0.17, 0.155, 0.148) * (1.0 - smoothstep(0.0, 2.2, deep)) * clamp(-slope.y, 0.0, 1.0);
    let ahead = max(s - front, 0.0) / 360.0 * TURN * far;
    let burning = max(pour, 0.30 * (1.0 - smoothstep(20.0, 60.0, front)));
    groove += vec3<f32>(1.0, 0.36, 0.10) * exp(-ahead / 26.0) * (0.10 + 0.40 * rim) * burning * lit;
    let lip = smoothstep(-2.0, 0.0, deep) * (1.0 - inside);
    c += vec3<f32>(0.13, 0.118, 0.112) * lip * clamp(slope.y * -1.0, 0.0, 1.0);

    // The metal: round where it runs, still light there, and slower to cool the thicker it is.
    let behind = (front - s) / 360.0 * TURN * far;
    let across = clamp(1.0 - deep / 11.0, 0.0, 1.0);
    let wave = sin(time * 3.1 + far * 0.075) * 2.6 + sin(time * 4.7 - far * 0.13) * 1.2;
    let ripple = wave * pour * smoothstep(0.0, 9.0, deep) * (1.0 - still);
    let lag = 11.0 * (1.0 - sqrt(max(1.0 - across * across, 0.0))) + ripple;
    let filled = smoothstep(-0.7 * pixel, 0.7 * pixel, behind - lag);
    let fresh = exp(-max(behind, 0.0) / 70.0) * pour;
    let stream = clouds(vec2<f32>(s * 0.075 - time * (0.35 + 2.2 * pour) * (1.0 - still), far * 0.075));
    let warm = mix(s, 330.0, clamp(fresh * 1.1, 0.0, 1.0));
    let runs = mix(10.0 + 14.0 * smoothstep(200.0, 260.0, s), 78.0, pour);
    var metal = glow_of(warm + (stream - 0.5) * runs);
    metal = mix(metal, vec3<f32>(1.0, 0.97, 0.90), exp(-max(behind, 0.0) / 14.0) * pour * 0.8);
    // What waits is kept hot from below.
    let waits = (1.0 - smoothstep(40.0, 70.0, front)) * lit;
    let heart = smoothstep(0.0, 13.0, min(deep, behind - lag)) * (0.80 + 0.20 * sin(time * 1.7) * (1.0 - still));
    metal = mix(metal, glow_of(205.0 + 70.0 * heart + (stream - 0.5) * 50.0), waits * (0.45 + 0.55 * heart));
    metal += vec3<f32>(0.30, 0.26, 0.22) * (1.0 - smoothstep(0.0, 3.2, deep)) * clamp(slope.y, 0.0, 1.0);
    metal *= 1.0 - 0.22 * (1.0 - smoothstep(0.0, 6.0, deep)) * clamp(-slope.y, 0.0, 1.0) * (1.0 - smoothstep(240.0, 300.0, s));
    if (done >= 0.0) {
        metal = mix(metal, vec3<f32>(1.0, 0.98, 0.93), exp(-done * 3.2) * 0.85);
    }

    // Gone cold before it was full: grey, with some embers left in the cracks.
    let seam = smoothstep(0.030, 0.0, abs(clouds(q * 0.034 + 3.0) - 0.5));
    let crack = seam * smoothstep(0.42, 0.66, clouds(q * 0.021 + 9.0)) * (0.75 + 0.25 * sin(time * 0.9) * (1.0 - still));
    let iron = vec3<f32>(0.225, 0.208, 0.200) * (0.75 + 0.5 * clouds(q * 0.12)) * (1.0 + 0.45 * rim * slope.y);
    metal = mix(metal, iron + vec3<f32>(0.95, 0.27, 0.08) * crack * 0.8, cold);

    c = mix(c, mix(groove, metal, filled), inside);

    // The moment it is full.
    if (done >= 0.0 && done < 2.6) {
        let ring = 460.0 * (1.0 - exp(-done * 1.9));
        let band = (length(q - HEAD) - ring) / (8.0 + 26.0 * done);
        c += vec3<f32>(1.0, 0.50, 0.20) * exp(-band * band) * exp(-done * 2.3) * 0.30;
        c += vec3<f32>(1.0, 0.62, 0.32) * exp(-length(q - HEAD) / 120.0) * exp(-done * 4.0) * 0.55;
    }

    if (still < 0.5) {
        var light = vec3<f32>(0.0);
        // Off the places where it runs. They wander, so a spark starts where they were.
        if (pour > 0.01) {
            for (var i = 0; i < 30; i += 1) {
                let n = f32(i);
                let life = 0.55 + 0.75 * hash(vec2<f32>(n, 3.1));
                let clock = time / life + hash(vec2<f32>(n, 9.7));
                let round = floor(clock);
                let age = fract(clock) * life;
                let slot = u32(i % 3) * 2u;
                var at = vec2<f32>(rune_param(9u + slot), rune_param(10u + slot));
                if (at.x <= 0.0) {
                    at = vec2<f32>(rune_param(9u), rune_param(10u));
                }
                if (at.x <= 0.0) {
                    continue;
                }
                at = MIDDLE + turned(at - MIDDLE, rate * age);
                let aim = (hash(vec2<f32>(n, round)) - 0.5) * 2.7 - 1.5708;
                let force = 50.0 + 170.0 * hash(vec2<f32>(round, n + 0.5));
                let speed = vec2<f32>(cos(aim), sin(aim)) * force + vec2<f32>(0.0, 260.0) * age;
                let place = at + vec2<f32>(cos(aim), sin(aim)) * force * age + vec2<f32>(0.0, 130.0) * age * age;
                let fade = 1.0 - age / life;
                let tone = mix(vec3<f32>(1.0, 0.34, 0.10), vec3<f32>(1.0, 0.90, 0.68), fade);
                light += tone * spark(q, place, speed, 1.5) * fade * pour;
            }
        }
        // All at once when it is full.
        if (done >= 0.0 && done < 2.4) {
            for (var i = 0; i < 46; i += 1) {
                let n = f32(i);
                let life = 0.9 + 1.4 * hash(vec2<f32>(n, 21.0));
                if (done > life) {
                    continue;
                }
                let aim = hash(vec2<f32>(n, 5.0)) * TURN;
                let force = 90.0 + 330.0 * hash(vec2<f32>(n, 8.0));
                let slow = (1.0 - exp(-done * 1.7)) / 1.7;
                let away_from = vec2<f32>(cos(aim), sin(aim) - 0.45) * force;
                let place = HEAD + away_from * slow + vec2<f32>(0.0, 95.0) * done * done;
                let speed = away_from * exp(-done * 1.7) + vec2<f32>(0.0, 190.0) * done;
                let fade = 1.0 - done / life;
                let tone = mix(vec3<f32>(1.0, 0.32, 0.10), vec3<f32>(1.0, 0.93, 0.74), fade);
                light += tone * spark(q, place, speed, 1.7) * fade * 1.1;
            }
        }
        // Embers that rise, whatever else happens.
        for (var i = 0; i < 16; i += 1) {
            let n = f32(i);
            let life = 5.0 + 5.0 * hash(vec2<f32>(n, 31.0));
            let clock = time / life + hash(vec2<f32>(n, 17.0));
            let round = floor(clock);
            let t = fract(clock);
            let start = vec2<f32>(130.0 + 270.0 * hash(vec2<f32>(n, round + 2.0)), 440.0);
            let sway = sin(time * 0.8 + n * 2.0) * 12.0;
            let place = start + vec2<f32>(sway + 26.0 * t, -430.0 * t);
            let blink = 0.6 + 0.4 * sin(time * 3.0 + n * 5.0);
            let fade = smoothstep(0.0, 0.12, t) * (1.0 - smoothstep(0.45, 1.0, t)) * blink;
            light += vec3<f32>(1.0, 0.40, 0.14) * spark(q, place, vec2<f32>(0.0, -14.0), 1.1) * fade * 0.55 * lit;
        }
        // Nothing flies through the words.
        c += light * smoothstep(0.34, 0.50, whole.x);
    }

    c = mix(plain, c, rune_param(16u));

    // Without this the dark ground has steps.
    c += (hash(p * u_rune.scale + fract(time) * 61.0 * (1.0 - still)) - 0.5) / 255.0;
    return rune_from_srgb(vec4<f32>(clamp(c, vec3<f32>(0.0), vec3<f32>(1.0)), 1.0));
}
