// Stage 7 of a step (`Sim::update_food`): one thread per pile takes the
// claimed units, auto-refills, recomputes the radius and writes the pile's
// entry of the mound table (the renderer reads it; the next step's contacts
// use it as the obstacle). Thread 0 advances the step counter.

@group(0) @binding(0) var<uniform> p: SimParams;
@group(0) @binding(1) var<storage, read_write> state: SimState;
@group(0) @binding(2) var<storage, read_write> mounds: array<Mound>;

@compute @workgroup_size(64)
fn food(@builtin(global_invocation_id) gid: vec3<u32>) {
    let k = gid.x;
    if (k == 0u) {
        state.step = state.step + 1u;
    }
    if (k >= p.piles) {
        return;
    }
    let claims = atomicExchange(&state.piles[k].claims, 0u);
    let authored = state.piles[k].authored;
    var remaining = state.piles[k].remaining;
    remaining -= min(claims, remaining);
    if (p.auto_refill != 0u && remaining < authored) {
        let add = max(u32(floor(f32(authored) * p.dt / max(p.refill_time, p.dt) + 0.5)), 1u);
        remaining = min(remaining + add, authored);
    }
    let r = food_radius(remaining);
    state.piles[k].remaining = remaining;
    state.piles[k].radius = r;
    mounds[MAX_COLONIES + k] = Mound(state.piles[k].center, r, MOUND_FOOD);
}
