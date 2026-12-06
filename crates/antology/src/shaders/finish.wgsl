// Stage 5 of a step (`Sim::finish`): hard clamp to solid discs and walls,
// velocity from the displacement (clamped to the walking speed), blocked
// timer, gait phase; writes the final record into `ants` (the buffer the
// renderer reads) and counts alive / on-surface / carrying ants.
//
// Also the overlap measurement (`antsim::measure_contacts`, run on request
// after a step on a grid built on the final positions): measure_clear (one
// thread), then measure (one thread per slot, each pair counted once, j > i).

@group(0) @binding(0) var<uniform> p: SimParams;
@group(0) @binding(1) var<storage, read> next: array<Ant>;
@group(0) @binding(2) var<storage, read> fin: array<vec2<f32>>;
@group(0) @binding(3) var<storage, read> cur: array<vec2<f32>>;
@group(0) @binding(4) var<storage, read> mounds: array<Mound>;
@group(0) @binding(5) var<storage, read_write> ants: array<Ant>;
@group(0) @binding(6) var<storage, read_write> state: SimState;
@group(0) @binding(7) var<storage, read> mstart: array<u32>;
@group(0) @binding(8) var<storage, read> msorted: array<u32>;

var<workgroup> wg_a: atomic<u32>;
var<workgroup> wg_b: atomic<u32>;
var<workgroup> wg_c: atomic<u32>;
var<workgroup> wg_d: atomic<u32>;

@compute @workgroup_size(64)
fn finish(
    @builtin(global_invocation_id) gid: vec3<u32>,
    @builtin(num_workgroups) nwg: vec3<u32>,
    @builtin(local_invocation_index) li: u32,
) {
    let i = flat_id(gid, nwg);
    if (i < p.capacity) {
        var n = next[i];
        if (on_surface(n)) {
            var q = fin[i];
            // Push out of solid discs (nests, then food piles) and into the world.
            for (var m = 0u; m < MAX_COLONIES + p.piles; m++) {
                if (m >= p.colonies && m < MAX_COLONIES) {
                    continue;
                }
                let o = mounds[m];
                if (o.radius <= 0.0) {
                    continue;
                }
                let r = o.radius + ANT_RADIUS;
                let dx = q.x - o.center.x;
                let dy = q.y - o.center.y;
                let d2 = dx * dx + dy * dy;
                if (d2 < r * r) {
                    let d = sqrt(d2);
                    var u = vec2<f32>(1.0, 0.0);
                    if (d > 1e-6) {
                        u = vec2<f32>(dx / d, dy / d);
                    }
                    q = vec2<f32>(o.center.x + u.x * r, o.center.y + u.y * r);
                }
            }
            q = clamp(q, vec2<f32>(-p.wall), vec2<f32>(p.wall));
            // Velocity = what the solver let the ant do, never faster than it walks.
            let s = ant_speed(p, i);
            let x0 = cur[i];
            var vx = (q.x - x0.x) / p.dt;
            var vy = (q.y - x0.y) / p.dt;
            var v = sqrt(vx * vx + vy * vy);
            if (v > s) {
                vx = vx * s / v;
                vy = vy * s / v;
                v = s;
            }
            if (n.blocked < 0.0) {
                n.blocked = min(n.blocked + p.dt, 0.0);
            } else if (v < BLOCKED_SPEED * s) {
                n.blocked = n.blocked + p.dt;
            } else {
                n.blocked = max(n.blocked - BLOCKED_DECAY * p.dt, 0.0);
            }
            n.phase = wrap_tau(n.phase + length(q - x0) * (TAU / STRIDE));
            n.pos = q;
            n.vel = vec2<f32>(vx, vy);
        }
        ants[i] = n;
        if (is_alive(n)) {
            atomicAdd(&wg_a, 1u);
            if (on_surface(n)) {
                atomicAdd(&wg_b, 1u);
            }
            if (is_carrying(n)) {
                atomicAdd(&wg_c, 1u);
            }
        }
    }
    workgroupBarrier();
    if (li == 0u) {
        atomicAdd(&state.alive, atomicLoad(&wg_a));
        atomicAdd(&state.on_surface, atomicLoad(&wg_b));
        atomicAdd(&state.carrying, atomicLoad(&wg_c));
    }
}

@compute @workgroup_size(1)
fn measure_clear() {
    atomicStore(&state.ov_live, 0u);
    atomicStore(&state.ov_pairs, 0u);
    atomicStore(&state.ov_deep, 0u);
    atomicStore(&state.ov_sum_lo, 0u);
    atomicStore(&state.ov_sum_hi, 0u);
    atomicStore(&state.ov_max, 0u);
    state.ov_step = state.step;
}

@compute @workgroup_size(64)
fn measure(
    @builtin(global_invocation_id) gid: vec3<u32>,
    @builtin(num_workgroups) nwg: vec3<u32>,
    @builtin(local_invocation_index) li: u32,
) {
    let i = flat_id(gid, nwg);
    var live = 0u;
    var pairs = 0u;
    var deep = 0u;
    var sum = 0.0;
    var worst = 0.0;
    if (i < p.capacity && on_surface(ants[i])) {
        live = 1u;
        let xi = ants[i].pos;
        let d2max = CONTACT_DIST * CONTACT_DIST;
        let c = cell_xy(xi, p.contact_w, p.contact_h, p.contact_cell, p.half);
        for (var ny = max(c.y - 1, 0); ny <= min(c.y + 1, i32(p.contact_h) - 1); ny++) {
            for (var nx = max(c.x - 1, 0); nx <= min(c.x + 1, i32(p.contact_w) - 1); nx++) {
                let cell = u32(ny) * p.contact_w + u32(nx);
                for (var t = mstart[cell]; t < mstart[cell + 1u]; t++) {
                    let j = msorted[t];
                    if (j <= i) {
                        continue;
                    }
                    let dv = xi - ants[j].pos;
                    let d2 = dv.x * dv.x + dv.y * dv.y;
                    if (d2 >= d2max) {
                        continue;
                    }
                    let pen = CONTACT_DIST - sqrt(d2);
                    if (pen > OVERLAP_EPS) {
                        pairs++;
                        sum += pen;
                        worst = max(worst, pen);
                        if (pen > DEEP_FRACTION * CONTACT_DIST) {
                            deep++;
                        }
                    }
                }
            }
        }
    }
    atomicAdd(&wg_a, live);
    atomicAdd(&wg_b, pairs);
    atomicAdd(&wg_c, u32(sum * OVERLAP_FIX + 0.5));
    atomicMax(&wg_d, bitcast<u32>(worst));
    workgroupBarrier();
    if (li == 0u) {
        atomicAdd(&state.ov_live, atomicLoad(&wg_a));
        atomicAdd(&state.ov_pairs, atomicLoad(&wg_b));
        let v = atomicLoad(&wg_c);
        let old = atomicAdd(&state.ov_sum_lo, v);
        if (old + v < old) {
            atomicAdd(&state.ov_sum_hi, 1u);
        }
        atomicMax(&state.ov_max, atomicLoad(&wg_d));
    }
    // Deep pairs are rare: one global atomic per thread that has any.
    if (deep > 0u) {
        atomicAdd(&state.ov_deep, deep);
    }
}
