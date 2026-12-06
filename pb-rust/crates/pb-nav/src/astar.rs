use crate::graph::NavGraph;
use std::cmp::Ordering;
use std::collections::BinaryHeap;

const MAX_EXPANDED: usize = 20_000;

#[derive(Debug, Clone, Copy)]
struct HeapItem {
    f: f32,
    node: usize,
}

impl PartialEq for HeapItem {
    fn eq(&self, other: &Self) -> bool {
        self.node == other.node && self.f.to_bits() == other.f.to_bits()
    }
}

impl Eq for HeapItem {}

impl Ord for HeapItem {
    fn cmp(&self, other: &Self) -> Ordering {
        // Min-heap: smaller f_score pops first; deterministic tie-break on lower node index.
        other
            .f
            .total_cmp(&self.f)
            .then_with(|| other.node.cmp(&self.node))
    }
}

impl PartialOrd for HeapItem {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// Reusable zero-allocation A* scratch buffer using generation counters.
///
/// Once sized to the largest `NavGraph` node count, repeated calls to
/// `NavGraph::find_path` perform zero heap allocations.
#[derive(Debug, Clone, Default)]
pub struct NavScratch {
    gen: u32,
    pub g_score: Vec<f32>,
    pub f_score: Vec<f32>,
    pub parent: Vec<i32>,
    pub closed_gen: Vec<u32>,
    g_gen: Vec<u32>,
    heap: BinaryHeap<HeapItem>,
    path: Vec<usize>,
}

impl NavScratch {
    pub fn new(capacity: usize) -> Self {
        Self {
            gen: 0,
            g_score: vec![f32::INFINITY; capacity],
            f_score: vec![f32::INFINITY; capacity],
            parent: vec![-1; capacity],
            closed_gen: vec![0; capacity],
            g_gen: vec![0; capacity],
            heap: BinaryHeap::with_capacity(capacity.min(1024)),
            path: Vec::with_capacity(256),
        }
    }

    pub fn ensure_capacity(&mut self, n: usize) {
        if self.g_score.len() < n {
            self.g_score.resize(n, f32::INFINITY);
            self.f_score.resize(n, f32::INFINITY);
            self.parent.resize(n, -1);
            self.closed_gen.resize(n, 0);
            self.g_gen.resize(n, 0);
        }
    }

    #[inline]
    fn next_gen(&mut self, n: usize) -> u32 {
        self.ensure_capacity(n);
        let next = self.gen.wrapping_add(1);
        if next == 0 {
            self.closed_gen.fill(0);
            self.g_gen.fill(0);
            self.gen = 1;
        } else {
            self.gen = next;
        }
        self.heap.clear();
        self.path.clear();
        self.gen
    }

    #[inline]
    pub fn last_path(&self) -> &[usize] {
        &self.path
    }
}

impl NavGraph {
    /// Zero-allocation A* from `start` to `goal` using `scratch`.
    ///
    /// Optionally penalizes edges entering nodes within `avoid_radius_sq` XZ distance of
    /// `avoid_nodes` so squadmates spread across lanes instead of clumping single-file.
    /// Returns a slice pointing into `scratch.last_path()` (excluding `start`, ending at `goal`).
    pub fn find_path<'a>(
        &self,
        scratch: &'a mut NavScratch,
        start: usize,
        goal: usize,
        avoid_nodes: &[usize],
        avoid_radius_sq: f32,
        avoid_penalty: f32,
    ) -> Option<&'a [usize]> {
        if self.find_path_inner(
            scratch,
            start,
            goal,
            avoid_nodes,
            avoid_radius_sq,
            avoid_penalty,
        ) {
            Some(&scratch.path)
        } else {
            None
        }
    }

    /// Zero-allocation A* writing the resulting waypoint indices into caller-owned `out`.
    pub fn find_path_into(
        &self,
        scratch: &mut NavScratch,
        start: usize,
        goal: usize,
        avoid_nodes: &[usize],
        avoid_radius_sq: f32,
        avoid_penalty: f32,
        out: &mut Vec<usize>,
    ) -> bool {
        out.clear();
        if self.find_path_inner(
            scratch,
            start,
            goal,
            avoid_nodes,
            avoid_radius_sq,
            avoid_penalty,
        ) {
            out.extend_from_slice(&scratch.path);
            true
        } else {
            false
        }
    }

    fn find_path_inner(
        &self,
        scratch: &mut NavScratch,
        start: usize,
        goal: usize,
        avoid_nodes: &[usize],
        avoid_radius_sq: f32,
        avoid_penalty: f32,
    ) -> bool {
        let n = self.px.len();
        if start >= n || goal >= n {
            return false;
        }
        let g_id = scratch.next_gen(n);
        if start == goal {
            scratch.path.push(goal);
            return true;
        }

        let px = &self.px;
        let py = &self.py;
        let pz = &self.pz;
        let bx = px[goal];
        let by = py[goal];
        let bz = pz[goal];

        let heuristic = |i: usize| -> f32 {
            let dx = px[i] - bx;
            let dy = py[i] - by;
            let dz = pz[i] - bz;
            (dx * dx + dy * dy + dz * dz).sqrt()
        };

        let spacing_f32 = self.spacing() as f32;
        let flat_diag = self.flat_diagonal;
        let has_avoid = !avoid_nodes.is_empty() && avoid_radius_sq > 0.0 && avoid_penalty > 0.0;

        scratch.g_score[start] = 0.0;
        let h0 = heuristic(start);
        scratch.f_score[start] = h0;
        scratch.g_gen[start] = g_id;
        scratch.parent[start] = -1;
        scratch.heap.push(HeapItem { f: h0, node: start });

        let mut expanded = 0usize;
        let mut found = false;

        while let Some(HeapItem { node: cur, .. }) = scratch.heap.pop() {
            if cur == goal {
                found = true;
                break;
            }
            if scratch.closed_gen[cur] == g_id {
                continue;
            }
            scratch.closed_gen[cur] = g_id;
            expanded += 1;
            if expanded > MAX_EXPANDED {
                return false;
            }

            let cur_g = scratch.g_score[cur];
            let x = px[cur];
            let y = py[cur];
            let z = pz[cur];

            for &nb in &self.adj[cur] {
                if scratch.closed_gen[nb] == g_id {
                    continue;
                }
                let nbx = px[nb];
                let nby = py[nb];
                let nbz = pz[nb];
                let dx = nbx - x;
                let dy = nby - y;
                let dz = nbz - z;

                let mut edge = if dy == 0.0 && dx == 0.0 {
                    dz.abs()
                } else if dy == 0.0 && dz == 0.0 {
                    dx.abs()
                } else if dy == 0.0
                    && (dx.abs() - spacing_f32).abs() < 1e-4
                    && (dz.abs() - spacing_f32).abs() < 1e-4
                {
                    flat_diag
                } else {
                    (dx * dx + dy * dy + dz * dz).sqrt()
                };

                if has_avoid {
                    for &cn in avoid_nodes {
                        if cn >= n {
                            continue;
                        }
                        let adx = nbx - px[cn];
                        let adz = nbz - pz[cn];
                        let d2 = adx * adx + adz * adz;
                        if d2 < avoid_radius_sq {
                            edge += avoid_penalty * (1.0 - d2 / avoid_radius_sq);
                            break;
                        }
                    }
                }

                let cost = cur_g + edge;
                let prev_g = if scratch.g_gen[nb] == g_id {
                    scratch.g_score[nb]
                } else {
                    f32::INFINITY
                };
                if cost < prev_g {
                    let f = cost + heuristic(nb);
                    scratch.g_score[nb] = cost;
                    scratch.f_score[nb] = f;
                    scratch.g_gen[nb] = g_id;
                    scratch.parent[nb] = cur as i32;
                    scratch.heap.push(HeapItem { f, node: nb });
                }
            }
        }

        if !found {
            return false;
        }

        let mut c = goal as i32;
        while c >= 0 && (c as usize) != start {
            scratch.path.push(c as usize);
            c = scratch.parent[c as usize];
        }
        scratch.path.reverse();
        true
    }
}
