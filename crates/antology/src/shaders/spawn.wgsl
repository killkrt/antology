// Stage 1 of a step (`Sim::spawn`): per slot, compare the control word (CPU
// owned, `antsim::population`) with the word the ant was spawned with;
// respawn around the colony's nest or die. Also clears the per-step counters
// of `SimState` (counted again by `finish`).

@group(0) @binding(0) var<uniform> p: SimParams;
@group(0) @binding(1) var<storage, read_write> ants: array<Ant>;
@group(0) @binding(2) var<storage, read> control: array<u32>;
@group(0) @binding(3) var<storage, read_write> state: SimState;

@compute @workgroup_size(64)
fn spawn(@builtin(global_invocation_id) gid: vec3<u32>, @builtin(num_workgroups) nwg: vec3<u32>) {
    let slot = flat_id(gid, nwg);
    if (slot == 0u) {
        atomicStore(&state.alive, 0u);
        atomicStore(&state.on_surface, 0u);
        atomicStore(&state.carrying, 0u);
    }
    if (slot >= p.capacity) {
        return;
    }
    let word = control[slot];
    if (ants[slot].slot_word == word) {
        return;
    }
    if ((word & CONTROL_ALIVE) == 0u) {
        ants[slot] = Ant(vec2<f32>(0.0), vec2<f32>(0.0), 0.0, 0.0, 0.0, 0.0, 0u, CONTROL_DEAD);
        return;
    }
    let c = word & CONTROL_COLONY_MASK;
    let nest = p.nests[c];
    let h = hash3(p.seed, slot, word);
    // Uniform over the ring between the nest rim and the spawn radius.
    let r0 = nest.z + ANT_RADIUS;
    let r1 = nest.w;
    let r = sqrt(r0 * r0 + (r1 * r1 - r0 * r0) * unit(h));
    let ang = unit(pcg(h ^ 0x68e31da4u)) * TAU;
    let x = clamp(nest.x + r * cos(ang), -p.wall, p.wall);
    let y = clamp(nest.y + r * sin(ang), -p.wall, p.wall);
    ants[slot] = Ant(
        vec2<f32>(x, y),
        vec2<f32>(0.0),
        ang, // facing away from the nest: new ants walk out
        unit(pcg(h ^ 0x1b56c4e9u)) * TAU,
        max(r - nest.z, 0.0) / ant_speed(p, slot),
        0.0,
        FLAG_ALIVE | (c << COLONY_SHIFT),
        word,
    );
}
