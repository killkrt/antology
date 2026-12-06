// Stage 4 of a step (`Sim::contacts`): averaged Jacobi non-penetration on
// the contact grid (built on `next`, i.e. on the predicted positions).
//   contact_init      per slot: current position x (the exit point for an
//                     ant that came out of the nest this step) -> cur,
//                     predicted position x* -> pred
//   contact_stability `stability_iterations` times: correction of the
//                     current positions (src = cur) -> dst (a delta), then
//   stability_apply   cur += delta, pred += delta (no velocity is created)
//   contact_solve     `iterations` times on x*: dst = src + correction,
//                     ping-pong between two position buffers
// Obstacles (nests, non-empty food piles) come from the mound table, which
// holds the circles as they were at the start of the step.

@group(0) @binding(0) var<uniform> p: SimParams;
@group(0) @binding(1) var<storage, read> ants: array<Ant>;
@group(0) @binding(2) var<storage, read> next: array<Ant>;
@group(0) @binding(3) var<storage, read_write> cur: array<vec2<f32>>;
@group(0) @binding(4) var<storage, read_write> pred: array<vec2<f32>>;
@group(0) @binding(5) var<storage, read> src: array<vec2<f32>>;
@group(0) @binding(6) var<storage, read_write> dst: array<vec2<f32>>;
@group(0) @binding(7) var<storage, read> cstart: array<u32>;
@group(0) @binding(8) var<storage, read> csorted: array<u32>;
@group(0) @binding(9) var<storage, read> mounds: array<Mound>;

@compute @workgroup_size(64)
fn contact_init(@builtin(global_invocation_id) gid: vec3<u32>, @builtin(num_workgroups) nwg: vec3<u32>) {
    let i = flat_id(gid, nwg);
    if (i >= p.capacity) {
        return;
    }
    let n = next[i];
    if (is_inside(ants[i])) {
        cur[i] = vec2<f32>(n.pos.x - n.vel.x * p.dt, n.pos.y - n.vel.y * p.dt);
    } else {
        cur[i] = ants[i].pos;
    }
    pred[i] = n.pos;
}

// `sim::contact_delta` for ant i at src[i].
fn contact_delta(i: u32) -> vec2<f32> {
    let xi = src[i];
    let mi = ant_mass(next[i], p.carrier_mass);
    let d2max = CONTACT_DIST * CONTACT_DIST;
    var ax = 0.0;
    var ay = 0.0;
    var k = 0u;
    let c = cell_xy(xi, p.contact_w, p.contact_h, p.contact_cell, p.half);
    for (var ny = max(c.y - 1, 0); ny <= min(c.y + 1, i32(p.contact_h) - 1); ny++) {
        for (var nx = max(c.x - 1, 0); nx <= min(c.x + 1, i32(p.contact_w) - 1); nx++) {
            let cell = u32(ny) * p.contact_w + u32(nx);
            for (var t = cstart[cell]; t < cstart[cell + 1u]; t++) {
                let j = csorted[t];
                if (j == i) {
                    continue;
                }
                let dx = xi.x - src[j].x;
                let dy = xi.y - src[j].y;
                let d2 = dx * dx + dy * dy;
                if (d2 >= d2max) {
                    continue;
                }
                let d = sqrt(d2);
                let pen = CONTACT_DIST - d;
                var u: vec2<f32>;
                if (d > 1e-6) {
                    u = vec2<f32>(dx / d, dy / d);
                } else {
                    u = coincident_dir(i, j);
                }
                let mj = ant_mass(next[j], p.carrier_mass);
                let share = mj / (mi + mj);
                ax += u.x * pen * share;
                ay += u.y * pen * share;
                k++;
            }
        }
    }
    // Solid discs: nests of colonies 0..colonies, then the non-empty piles.
    for (var m = 0u; m < MAX_COLONIES + p.piles; m++) {
        if (m >= p.colonies && m < MAX_COLONIES) {
            continue;
        }
        let o = mounds[m];
        if (o.radius <= 0.0) {
            continue;
        }
        let r = o.radius + ANT_RADIUS;
        let dx = xi.x - o.center.x;
        let dy = xi.y - o.center.y;
        let d2 = dx * dx + dy * dy;
        if (d2 < r * r) {
            let d = sqrt(d2);
            var u = vec2<f32>(1.0, 0.0);
            if (d > 1e-6) {
                u = vec2<f32>(dx / d, dy / d);
            }
            ax += u.x * (r - d);
            ay += u.y * (r - d);
            k++;
        }
    }
    if (abs(xi.x) > p.wall) {
        ax += clamp(xi.x, -p.wall, p.wall) - xi.x;
        k++;
    }
    if (abs(xi.y) > p.wall) {
        ay += clamp(xi.y, -p.wall, p.wall) - xi.y;
        k++;
    }
    if (k == 0u) {
        return vec2<f32>(0.0);
    }
    let f = p.omega / f32(k);
    return vec2<f32>(ax * f, ay * f);
}

@compute @workgroup_size(64)
fn contact_stability(@builtin(global_invocation_id) gid: vec3<u32>, @builtin(num_workgroups) nwg: vec3<u32>) {
    let i = flat_id(gid, nwg);
    if (i >= p.capacity) {
        return;
    }
    var d = vec2<f32>(0.0);
    if (on_surface(next[i])) {
        d = contact_delta(i);
    }
    dst[i] = d;
}

@compute @workgroup_size(64)
fn stability_apply(@builtin(global_invocation_id) gid: vec3<u32>, @builtin(num_workgroups) nwg: vec3<u32>) {
    let i = flat_id(gid, nwg);
    if (i >= p.capacity) {
        return;
    }
    let d = src[i];
    cur[i] = vec2<f32>(cur[i].x + d.x, cur[i].y + d.y);
    pred[i] = vec2<f32>(pred[i].x + d.x, pred[i].y + d.y);
}

@compute @workgroup_size(64)
fn contact_solve(@builtin(global_invocation_id) gid: vec3<u32>, @builtin(num_workgroups) nwg: vec3<u32>) {
    let i = flat_id(gid, nwg);
    if (i >= p.capacity) {
        return;
    }
    let x = src[i];
    if (on_surface(next[i])) {
        let d = contact_delta(i);
        dst[i] = vec2<f32>(x.x + d.x, x.y + d.y);
    } else {
        dst[i] = x;
    }
}
