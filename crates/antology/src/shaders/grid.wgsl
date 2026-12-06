// Counting-sort uniform grid (`antsim::Grid`; spike D24: fixed-capacity bins
// overflow in dense crowds). One build = grid_clear -> grid_count -> exclusive
// scan of `start` (`scan.wgsl`) -> grid_scatter. Afterwards the ants of cell c
// are sorted[start[c] .. start[c + 1]] (start[cells] = number of ants in the
// grid). Only ants on the surface are inserted. The order inside a cell is
// arbitrary (atomic ranks): every consumer sums, so it matches the CPU grid up
// to float rounding.
//
// Used for three grids (`backend/gpu.rs`): the long-range grid on the current
// state, the contact grid on the predicted positions and the overlap
// measurement on the final positions.

@group(0) @binding(0) var<uniform> g: GridParams;
@group(0) @binding(1) var<storage, read> src: array<Ant>;
@group(0) @binding(2) var<storage, read_write> start: array<atomic<u32>>;
@group(0) @binding(3) var<storage, read_write> sorted: array<u32>;
@group(0) @binding(4) var<storage, read_write> ant_cell: array<u32>;
@group(0) @binding(5) var<storage, read_write> ant_rank: array<u32>;

@compute @workgroup_size(64)
fn grid_clear(@builtin(global_invocation_id) gid: vec3<u32>, @builtin(num_workgroups) nwg: vec3<u32>) {
    let c = flat_id(gid, nwg);
    if (c <= g.cells) {
        atomicStore(&start[c], 0u);
    }
}

@compute @workgroup_size(64)
fn grid_count(@builtin(global_invocation_id) gid: vec3<u32>, @builtin(num_workgroups) nwg: vec3<u32>) {
    let i = flat_id(gid, nwg);
    if (i >= g.capacity) {
        return;
    }
    let a = src[i];
    if (!on_surface(a)) {
        ant_cell[i] = NO_CELL;
        return;
    }
    let cxy = cell_xy(a.pos, g.w, g.h, g.cell, g.half);
    let c = u32(cxy.y) * g.w + u32(cxy.x);
    ant_cell[i] = c;
    ant_rank[i] = atomicAdd(&start[c], 1u);
}

@compute @workgroup_size(64)
fn grid_scatter(@builtin(global_invocation_id) gid: vec3<u32>, @builtin(num_workgroups) nwg: vec3<u32>) {
    let i = flat_id(gid, nwg);
    if (i >= g.capacity) {
        return;
    }
    let c = ant_cell[i];
    if (c == NO_CELL) {
        return;
    }
    sorted[atomicLoad(&start[c]) + ant_rank[i]] = i;
}
