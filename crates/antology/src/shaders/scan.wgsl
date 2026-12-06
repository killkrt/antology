// In-place exclusive prefix sum over u32 (counting-sort grids, `grid.wgsl`).
// Ported from the spike (`crates/spike/src/scan.wgsl`, validated natively, in
// Safari and in Firefox). Multi-level: `scan_blocks` scans blocks of BLOCK
// elements and writes each block total to `sums`; the next level scans `sums`
// the same way, and `add_sums` (run from the second-to-last level down) adds
// the scanned block offsets back (`backend/gpu.rs`, `ScanLevel`).

struct ScanParams {
    n: u32,
    _pad0: u32,
    _pad1: u32,
    _pad2: u32,
};

const SCAN_WG: u32 = 256u;
const PER: u32 = 4u;
const BLOCK: u32 = 1024u; // SCAN_WG * PER

@group(0) @binding(0) var<uniform> sp: ScanParams;
@group(0) @binding(1) var<storage, read_write> data: array<u32>;
@group(0) @binding(2) var<storage, read_write> sums: array<u32>;

var<workgroup> tmp: array<u32, 256>;

@compute @workgroup_size(256)
fn scan_blocks(@builtin(workgroup_id) wid: vec3<u32>, @builtin(local_invocation_index) li: u32) {
    let base = wid.x * BLOCK + li * PER;
    var v: array<u32, 4>;
    var s = 0u;
    for (var k = 0u; k < PER; k++) {
        let idx = base + k;
        var x = 0u;
        if (idx < sp.n) {
            x = data[idx];
        }
        v[k] = s;
        s += x;
    }
    tmp[li] = s;
    workgroupBarrier();
    // Hillis-Steele inclusive scan of the per-thread totals.
    for (var off = 1u; off < SCAN_WG; off <<= 1u) {
        var t = 0u;
        if (li >= off) {
            t = tmp[li - off];
        }
        workgroupBarrier();
        tmp[li] += t;
        workgroupBarrier();
    }
    let excl = tmp[li] - s;
    for (var k = 0u; k < PER; k++) {
        let idx = base + k;
        if (idx < sp.n) {
            data[idx] = v[k] + excl;
        }
    }
    if (li == SCAN_WG - 1u) {
        sums[wid.x] = tmp[li];
    }
}

@compute @workgroup_size(256)
fn add_sums(@builtin(workgroup_id) wid: vec3<u32>, @builtin(local_invocation_index) li: u32) {
    let off = sums[wid.x];
    let base = wid.x * BLOCK + li * PER;
    for (var k = 0u; k < PER; k++) {
        let idx = base + k;
        if (idx < sp.n) {
            data[idx] += off;
        }
    }
}
