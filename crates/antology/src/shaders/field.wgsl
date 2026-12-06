// Stage 6 of a step (`Field::update`), over the channels of existing
// colonies only (channel-major planes: they are a prefix of the buffer).
//   field_apply   per cell: tmp = min(field + this step's deposits, cap);
//                 deposits cleared
//   field_diffuse per cell: 4-neighbour blur (edge cells clamp to themselves,
//                 mass-conserving) and evaporation, tmp -> field (the buffer
//                 the renderer reads)

@group(0) @binding(0) var<uniform> p: SimParams;
@group(0) @binding(1) var<storage, read_write> field: array<f32>;
@group(0) @binding(2) var<storage, read_write> tmp: array<f32>;
@group(0) @binding(3) var<storage, read_write> deposit: array<atomic<u32>>;

fn active_cells() -> u32 {
    return p.colonies * CHANNELS_PER_COLONY * p.field_cells;
}

@compute @workgroup_size(64)
fn field_apply(@builtin(global_invocation_id) gid: vec3<u32>, @builtin(num_workgroups) nwg: vec3<u32>) {
    let c = flat_id(gid, nwg);
    if (c >= active_cells()) {
        return;
    }
    let d = f32(atomicExchange(&deposit[c], 0u)) / DEPOSIT_SCALE;
    tmp[c] = min(field[c] + d, p.field_cap);
}

@compute @workgroup_size(64)
fn field_diffuse(@builtin(global_invocation_id) gid: vec3<u32>, @builtin(num_workgroups) nwg: vec3<u32>) {
    let c = flat_id(gid, nwg);
    if (c >= active_cells()) {
        return;
    }
    let w = p.field_w;
    let h = p.field_h;
    let base = (c / p.field_cells) * p.field_cells;
    let cell = c - base;
    let x = cell % w;
    let y = cell / w;
    let up = select(y, y - 1u, y > 0u);
    let down = select(y, y + 1u, y + 1u < h);
    let left = select(x, x - 1u, x > 0u);
    let right = select(x, x + 1u, x + 1u < w);
    let avg = 0.25 * (tmp[base + up * w + x] + tmp[base + down * w + x] + tmp[base + y * w + left] + tmp[base + y * w + right]);
    field[c] = ((1.0 - p.field_diffuse) * tmp[c] + p.field_diffuse * avg) * p.field_keep;
}
