// Stage 2 of a step (`Sim::behaviour`, line by line): one thread per slot.
// Reads the current state (`ants`), the field as it was at the end of the
// previous step, the long-range grid (built on `ants`) and the food piles;
// writes `next` with `pos` = predicted position x*, the fixed-point deposits,
// the food claims and the deliveries.

@group(0) @binding(0) var<uniform> p: SimParams;
@group(0) @binding(1) var<storage, read> ants: array<Ant>;
@group(0) @binding(2) var<storage, read_write> next: array<Ant>;
@group(0) @binding(3) var<storage, read> field: array<f32>;
@group(0) @binding(4) var<storage, read_write> deposit: array<atomic<u32>>;
@group(0) @binding(5) var<storage, read> look_start: array<u32>;
@group(0) @binding(6) var<storage, read> look_sorted: array<u32>;
@group(0) @binding(7) var<storage, read_write> state: SimState;

fn look_xy(q: vec2<f32>) -> vec2<i32> {
    return cell_xy(q, p.look_w, p.look_h, p.look_cell, p.half);
}

fn in_circle(c: vec3<f32>, r: f32, q: vec2<f32>) -> bool {
    let d = q - c.xy;
    return d.x * d.x + d.y * d.y <= r * r;
}

// The nest exit point e is free: no ant on the surface within NEST_EXIT_CLEAR
// (`Sim::behaviour`, inside branch).
fn exit_free(e: vec2<f32>) -> bool {
    let c = NEST_EXIT_CLEAR;
    let lo = look_xy(e - vec2<f32>(c));
    let hi = look_xy(e + vec2<f32>(c));
    for (var cy = lo.y; cy <= hi.y; cy++) {
        for (var cx = lo.x; cx <= hi.x; cx++) {
            let cell = u32(cy) * p.look_w + u32(cx);
            for (var t = look_start[cell]; t < look_start[cell + 1u]; t++) {
                let d = ants[look_sorted[t]].pos - e;
                if (d.x * d.x + d.y * d.y < c * c) {
                    return false;
                }
            }
        }
    }
    return true;
}

// `sim::long_range`: long-range collision constraint with the tangential
// avoidance model for ant i (correction of its predicted position).
fn long_range(i: u32, a: Ant, fwd: vec2<f32>) -> vec2<f32> {
    let x = a.pos.x;
    let y = a.pos.y;
    let own = sqrt(a.vel.x * a.vel.x + a.vel.y * a.vel.y);
    let range = min(p.look_range, CONTACT_DIST + (own + p.s_max) * p.look_horizon);
    let range2 = range * range;
    let contact2 = CONTACT_DIST * CONTACT_DIST;
    let mi = ant_mass(a, p.carrier_mass);
    // Bounding box of the half disc ahead.
    let side_x = range * sqrt(max(1.0 - fwd.x * fwd.x, 0.0));
    let side_y = range * sqrt(max(1.0 - fwd.y * fwd.y, 0.0));
    let x0 = x - select(side_x, range, fwd.x * -1.0 >= 0.0);
    let x1 = x + select(side_x, range, fwd.x >= 0.0);
    let y0 = y - select(side_y, range, fwd.y * -1.0 >= 0.0);
    let y1 = y + select(side_y, range, fwd.y >= 0.0);
    let lo = look_xy(vec2<f32>(x0, y0));
    let hi = look_xy(vec2<f32>(x1, y1));
    var sx = 0.0;
    var sy = 0.0;
    var sw = 0.0;
    for (var cy = lo.y; cy <= hi.y; cy++) {
        for (var cx = lo.x; cx <= hi.x; cx++) {
            let cell = u32(cy) * p.look_w + u32(cx);
            for (var t = look_start[cell]; t < look_start[cell + 1u]; t++) {
                let j = look_sorted[t];
                if (j == i) {
                    continue;
                }
                let b = ants[j];
                let xr = x - b.pos.x;
                let yr = y - b.pos.y;
                let d2 = xr * xr + yr * yr;
                // In range, not touching (contacts handle that), ahead.
                if (d2 >= range2 || d2 <= contact2 || xr * fwd.x + yr * fwd.y > 0.0) {
                    continue;
                }
                let vxr = a.vel.x - b.vel.x;
                let vyr = a.vel.y - b.vel.y;
                let qa = vxr * vxr + vyr * vyr;
                let qb = -(xr * vxr + yr * vyr);
                if (qb <= 0.0 || qa < 1e-8) {
                    continue; // separating
                }
                let disc = qb * qb - qa * (d2 - contact2);
                if (disc <= 0.0) {
                    continue; // passes clear
                }
                let tau = (qb - sqrt(disc)) / qa;
                if (tau >= p.look_horizon) {
                    continue;
                }
                let tau_hat = p.dt * floor(tau / p.dt);
                var nx = xr + (tau_hat + p.dt) * vxr;
                var ny = yr + (tau_hat + p.dt) * vyr;
                let nl = sqrt(nx * nx + ny * ny);
                if (nl < 1e-6) {
                    continue;
                }
                nx = nx / nl;
                ny = ny / nl;
                let dn = (vxr * nx + vyr * ny) * p.dt;
                let tx = vxr * p.dt - dn * nx;
                let ty = vyr * p.dt - dn * ny;
                let w = exp(-tau_hat * tau_hat / p.look_horizon);
                let mj = ant_mass(b, p.carrier_mass);
                let share = mj / (mi + mj);
                sx += share * w * tx;
                sy += share * w * ty;
                sw += w;
            }
        }
    }
    let f = p.look_strength / max(sw, 1.0);
    return vec2<f32>(sx * f, sy * f);
}

// Nearest non-empty pile by distance to its edge; w = 0: none.
fn nearest_pile(q: vec2<f32>) -> vec4<f32> {
    var best = vec4<f32>(0.0);
    var best_d = 3.4e38;
    for (var k = 0u; k < p.piles; k++) {
        let r = state.piles[k].radius;
        if (r <= 0.0) {
            continue;
        }
        let c = state.piles[k].center;
        let d = length(c - q) - r;
        if (d < best_d) {
            best_d = d;
            best = vec4<f32>(c, r, 1.0);
        }
    }
    return best;
}

fn sense(ch: u32, q: vec2<f32>, ang: f32) -> f32 {
    let s = q + vec2<f32>(cos(ang), sin(ang)) * p.sense_dist;
    return field[ch * p.field_cells + field_index(p, s)];
}

@compute @workgroup_size(64)
fn behaviour(@builtin(global_invocation_id) gid: vec3<u32>, @builtin(num_workgroups) nwg: vec3<u32>) {
    let i = flat_id(gid, nwg);
    if (i >= p.capacity) {
        return;
    }
    let a = ants[i];
    if (!is_alive(a)) {
        next[i] = a;
        return;
    }
    let dt = p.dt;
    let step = state.step;
    let frame_seed = hash2(p.seed, step * 0x85ebca6bu + 0x1234u);
    let max_turn = p.turn_rate * dt;
    let reach = ANT_RADIUS + REACH;
    let colony = (a.flags >> COLONY_SHIFT) & COLONY_MASK;
    let nest = p.nests[colony].xyz;
    let x = a.pos.x;
    let y = a.pos.y;

    if (is_inside(a)) {
        // Underground: wait, then come out at the rim where it is free.
        let stay = NEST_STAY_MIN + NEST_STAY_SPREAD * unit(hash2(p.seed ^ 0x3c6ef372u, i));
        var out = a;
        out.timer = a.timer + dt;
        if (a.timer >= stay) {
            let spread = min(NEST_EXIT_SPREAD + NEST_EXIT_WIDEN * (a.timer - stay), PI);
            let jitter = (unit(pcg(i ^ frame_seed ^ 0x2545f491u)) - 0.5) * 2.0 * spread;
            let ang = atan2(y - nest.y, x - nest.x) + jitter;
            let r = nest.z + ANT_RADIUS;
            let e = vec2<f32>(nest.x + r * cos(ang), nest.y + r * sin(ang));
            if (exit_free(e)) {
                // `pos` is the predicted position (one step out); `contact_init`
                // takes the exit point as the current position.
                let s = ant_speed(p, i);
                let v = vec2<f32>(s * cos(ang), s * sin(ang));
                out.pos = vec2<f32>(e.x + v.x * dt, e.y + v.y * dt);
                out.vel = v;
                out.heading = wrap_tau(ang);
                out.timer = 0.0;
                out.blocked = 0.0;
                out.flags = a.flags & ~FLAG_INSIDE;
            }
        }
        next[i] = out;
        return;
    }

    let crush = p.crush != 0u;
    var h = a.heading;
    var carrying = is_carrying(a);
    var timer = a.timer;
    var vel = a.vel;
    var blocked = a.blocked;
    let rnd = unit(pcg(i) ^ frame_seed);
    let s = ant_speed(p, i);
    // Giving up: a blocked searcher turns back and walks away for a while.
    if (!carrying && !crush && blocked > p.give_up_after) {
        h += PI * (0.5 + unit(pcg(i ^ frame_seed ^ 0x51edu)));
        blocked = -p.retreat_time * (0.5 + unit(pcg(i ^ frame_seed ^ 0x77aau)));
    }
    let retreating = blocked < 0.0;

    // Steering. Target: xyz = circle, w = 1 if there is one.
    var tgt: vec4<f32>;
    if (crush) {
        tgt = vec4<f32>(nest.xy, 0.0, 1.0);
    } else if (carrying) {
        tgt = vec4<f32>(nest, 1.0);
    } else {
        tgt = nearest_pile(a.pos);
    }
    h += (rnd - 0.5) * p.wander * dt;
    var seen = false;
    if (!retreating && tgt.w > 0.0) {
        let dx = tgt.x - x;
        let dy = tgt.y - y;
        let see = tgt.z + p.see_dist;
        seen = crush || dx * dx + dy * dy <= see * see;
    }
    if (seen) {
        h += clamp(wrap_pi(atan2(tgt.y - y, tgt.x - x) - h), -max_turn, max_turn);
    } else if (!retreating) {
        if (carrying) {
            let max_home = p.homing * dt;
            h += clamp(wrap_pi(atan2(nest.y - y, nest.x - x) - h), -max_home, max_home);
        }
        var at_home = false;
        if (!carrying) {
            let r = nest.z * NEST_NO_TRAIL;
            let dx = x - nest.x;
            let dy = y - nest.y;
            at_home = dx * dx + dy * dy < r * r;
        }
        let ch = colony * CHANNELS_PER_COLONY + select(TO_FOOD, TO_HOME, carrying);
        // Proportional steering towards the stronger side.
        let l = sense(ch, a.pos, h + p.sense_angle);
        let r = sense(ch, a.pos, h - p.sense_angle);
        if (!at_home && l + r > p.sense_threshold) {
            h += max_turn * (l - r) / (l + r);
            // On a to-food trail, a searcher prefers the direction away from its nest.
            if (!carrying) {
                let max_out = p.homing * dt;
                h += clamp(wrap_pi(atan2(y - nest.y, x - nest.x) - h), -max_out, max_out);
            }
        }
    }
    // At a wall: reflect a heading that points out of the world.
    if ((x >= p.wall - 1e-3 && cos(h) > 0.0) || (x <= -p.wall + 1e-3 && cos(h) < 0.0)) {
        h = PI - h;
    }
    if ((y >= p.wall - 1e-3 && sin(h) > 0.0) || (y <= -p.wall + 1e-3 && sin(h) < 0.0)) {
        h = -h;
    }

    // Arrival at the target: the ant touches the solid disc, stops, turns back.
    var entered = 0u;
    if (!crush) {
        var arrived = false;
        let at_nest = in_circle(nest, nest.z + reach, a.pos);
        if (carrying) {
            if (at_nest) {
                // Delivered: the ant goes inside the nest.
                atomicAdd(&state.delivered[colony], 1u);
                carrying = false;
                arrived = true;
                entered = FLAG_INSIDE;
            }
        } else if ((retreating || blocked > NEST_REENTER) && at_nest) {
            // Held against its own nest: go back inside, try again later.
            blocked = 0.0;
            arrived = true;
            entered = FLAG_INSIDE;
        } else if (!retreating) {
            for (var k = 0u; k < p.piles; k++) {
                let pr = state.piles[k].radius;
                if (pr > 0.0 && in_circle(vec3<f32>(state.piles[k].center, pr), pr + reach, a.pos)) {
                    // The pick-up is granted if fewer ants than units claimed before.
                    let old = atomicAdd(&state.piles[k].claims, 1u);
                    if (old < state.piles[k].remaining) {
                        carrying = true;
                        arrived = true;
                    }
                    break;
                }
            }
        }
        if (arrived) {
            h += PI;
            timer = 0.0;
            vel = vec2<f32>(0.0);
        }
    }

    // Deposit on the channel the other state follows, per distance walked.
    let dch = colony * CHANNELS_PER_COLONY + select(TO_HOME, TO_FOOD, carrying);
    var walked = min(sqrt(a.vel.x * a.vel.x + a.vel.y * a.vel.y) / s, 1.0);
    if (entered != 0u) {
        walked = 0.0;
    }
    let amount = p.deposit * exp(-timer * p.trail_decay) * walked * dt;
    let q = u32(max(amount * DEPOSIT_SCALE + 0.5, 0.0));
    if (q > 0u) {
        atomicAdd(&deposit[dch * p.field_cells + field_index(p, a.pos)], q);
    }
    timer += dt;

    // Blended velocity and predicted position.
    let ux = cos(h);
    let uy = sin(h);
    var v = vec2<f32>(vel.x + p.blend * (ux * s - vel.x), vel.y + p.blend * (uy * s - vel.y));
    if (entered != 0u) {
        v = vec2<f32>(0.0);
    }
    var pred = vec2<f32>(x + v.x * dt, y + v.y * dt);

    // Long-range constraint (tangential avoidance), half the ants per step.
    if (p.look != 0u && entered == 0u && i % LOOK_STRIDE == step % LOOK_STRIDE) {
        let d = long_range(i, a, vec2<f32>(ux, uy));
        pred += d * f32(LOOK_STRIDE);
    }

    var flags = (a.flags & ~FLAG_CARRYING) | entered;
    if (carrying) {
        flags |= FLAG_CARRYING;
    }
    next[i] = Ant(pred, v, wrap_tau(h), a.phase, timer, blocked, flags, a.slot_word);
}
