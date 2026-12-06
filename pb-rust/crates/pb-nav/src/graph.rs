use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use thiserror::Error;

pub const NAV_MAGIC: u32 = 0x564e_4250; // "PBNV" little-endian
pub const NAV_VERSION: u32 = 2;

#[derive(Debug, Error, PartialEq)]
pub enum NavError {
    #[error("navgraph buffer too short: {0} bytes")]
    TooShort(usize),
    #[error("invalid navgraph magic: 0x{0:08x}")]
    BadMagic(u32),
    #[error("unsupported navgraph version: {0}")]
    UnsupportedVersion(u32),
    #[error("navgraph byte length mismatch: expected {expected}, got {actual}")]
    LengthMismatch { expected: usize, actual: usize },
    #[error("navgraph bounds mismatch")]
    BoundsMismatch,
    #[error("navgraph seed hash mismatch: expected 0x{expected:08x}, got 0x{actual:08x}")]
    SeedHashMismatch { expected: u32, actual: u32 },
    #[error("navgraph spacing mismatch: expected {expected}, got {actual}")]
    SpacingMismatch { expected: f64, actual: f64 },
    #[error("invalid edge index {edge} (node count {nodes})")]
    InvalidEdge { edge: u32, nodes: usize },
    #[error("invalid CSR offset ordering at node {0}")]
    InvalidOffsetOrder(usize),
    #[error("cannot bake navgraph: invalid adjacency ordering at node {0}")]
    CannotBakeAdjacencyOrder(usize),
    #[error("non-finite coordinate in navgraph")]
    NonFiniteValue,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct NavBounds {
    pub min: [f32; 3],
    pub max: [f32; 3],
}

impl NavBounds {
    pub fn center(self) -> [f32; 3] {
        [
            (self.min[0] + self.max[0]) * 0.5,
            (self.min[1] + self.max[1]) * 0.5,
            (self.min[2] + self.max[2]) * 0.5,
        ]
    }

    pub fn size(self) -> [f32; 3] {
        [
            self.max[0] - self.min[0],
            self.max[1] - self.min[1],
            self.max[2] - self.min[2],
        ]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum LaneTag {
    Left,
    Center,
    Right,
    RedSpawn,
    BlueSpawn,
    SiteA,
    SiteB,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct BombSite {
    pub area: u8,
    pub pos: [f32; 3],
}

/// FNV-1a over respawn feet (exact parity with `navGraph.ts` `seedHash`).
pub fn seed_hash(seeds: &[[f32; 3]]) -> u32 {
    let mut h: u32 = 0x811c_9dc5;
    for s in seeds {
        for &c in s {
            let bits = (c as f64).to_bits();
            let lo = bits as u32;
            let hi = (bits >> 32) as u32;
            for w in [lo, hi] {
                h ^= w;
                h = h.wrapping_mul(0x0100_0193);
            }
        }
    }
    h
}

#[derive(Debug, Clone)]
pub struct NavGraph {
    pub(crate) px: Vec<f32>,
    pub(crate) py: Vec<f32>,
    pub(crate) pz: Vec<f32>,
    pub(crate) adj: Vec<Vec<usize>>,
    cells: HashMap<i64, Vec<usize>>,
    lane_tags: Vec<LaneTag>,
    region_tags: Vec<u16>,
    bomb_sites: Vec<BombSite>,
    spacing: f64,
    min_x: f64,
    min_z: f64,
    pub(crate) flat_diagonal: f32,
    bounds: NavBounds,
    playable_bounds: NavBounds,
    seed_hash: u32,
}

impl NavGraph {
    #[inline]
    fn cell_key(ix: i32, iz: i32) -> i64 {
        (ix as i64) * 8192 + (iz as i64)
    }

    /// Parses a baked `navgraph.bin` (v2, little-endian) directly from `&[u8]`.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, NavError> {
        if bytes.len() < 80 {
            return Err(NavError::TooShort(bytes.len()));
        }
        let magic = read_u32_le(bytes, 0);
        if magic != NAV_MAGIC {
            return Err(NavError::BadMagic(magic));
        }
        let version = read_u32_le(bytes, 4);
        if version != NAV_VERSION {
            return Err(NavError::UnsupportedVersion(version));
        }
        let n = read_u32_le(bytes, 8) as usize;
        let edges = read_u32_le(bytes, 12) as usize;
        let seed_hash = read_u32_le(bytes, 16);
        let spacing = read_f64_le(bytes, 24);
        if !spacing.is_finite() || spacing <= 0.0 {
            return Err(NavError::NonFiniteValue);
        }

        let b_min_x = read_f64_le(bytes, 32);
        let b_min_y = read_f64_le(bytes, 40);
        let b_min_z = read_f64_le(bytes, 48);
        let b_max_x = read_f64_le(bytes, 56);
        let b_max_y = read_f64_le(bytes, 64);
        let b_max_z = read_f64_le(bytes, 72);
        for v in [b_min_x, b_min_y, b_min_z, b_max_x, b_max_y, b_max_z] {
            if !v.is_finite() {
                return Err(NavError::NonFiniteValue);
            }
        }
        let bounds = NavBounds {
            min: [b_min_x as f32, b_min_y as f32, b_min_z as f32],
            max: [b_max_x as f32, b_max_y as f32, b_max_z as f32],
        };

        let py_off = (80 + 4 * n + 7) & !7;
        let off_off = py_off + 8 * n;
        let nb_off = off_off + 4 * (n + 1);
        let expected_len = nb_off + 4 * edges;
        if bytes.len() != expected_len {
            return Err(NavError::LengthMismatch {
                expected: expected_len,
                actual: bytes.len(),
            });
        }

        let mut px = Vec::with_capacity(n);
        let mut py = Vec::with_capacity(n);
        let mut pz = Vec::with_capacity(n);
        let mut adj = vec![Vec::new(); n];
        let mut cells: HashMap<i64, Vec<usize>> = HashMap::with_capacity(n);

        let mut pmin = [f32::INFINITY; 3];
        let mut pmax = [f32::NEG_INFINITY; 3];

        for i in 0..n {
            let ix = read_u16_le(bytes, 80 + i * 2) as i32;
            let iz = read_u16_le(bytes, 80 + 2 * n + i * 2) as i32;
            let y = read_f64_le(bytes, py_off + i * 8);
            if !y.is_finite() {
                return Err(NavError::NonFiniteValue);
            }
            let x = (b_min_x + (ix as f64) * spacing) as f32;
            let yf = y as f32;
            let z = (b_min_z + (iz as f64) * spacing) as f32;

            pmin[0] = pmin[0].min(x);
            pmin[1] = pmin[1].min(yf);
            pmin[2] = pmin[2].min(z);
            pmax[0] = pmax[0].max(x);
            pmax[1] = pmax[1].max(yf);
            pmax[2] = pmax[2].max(z);

            px.push(x);
            py.push(yf);
            pz.push(z);
            cells.entry(Self::cell_key(ix, iz)).or_default().push(i);
        }

        let mut prev_off = 0usize;
        for i in 0..n {
            let start = read_u32_le(bytes, off_off + i * 4) as usize;
            let end = read_u32_le(bytes, off_off + (i + 1) * 4) as usize;
            if start < prev_off || end < start || end > edges {
                return Err(NavError::InvalidOffsetOrder(i));
            }
            prev_off = end;
            for e in start..end {
                let nb_u32 = read_u32_le(bytes, nb_off + e * 4);
                let nb = nb_u32 as usize;
                if nb >= n {
                    return Err(NavError::InvalidEdge { edge: nb_u32, nodes: n });
                }
                adj[i].push(nb);
                adj[nb].push(i);
            }
        }

        let playable_bounds = if n > 0 {
            NavBounds { min: pmin, max: pmax }
        } else {
            bounds
        };

        let mut graph = Self {
            px,
            py,
            pz,
            adj,
            cells,
            lane_tags: Vec::new(),
            region_tags: Vec::new(),
            bomb_sites: Vec::new(),
            spacing,
            min_x: b_min_x,
            min_z: b_min_z,
            flat_diagonal: (spacing * std::f64::consts::SQRT_2) as f32,
            bounds,
            playable_bounds,
            seed_hash,
        };
        graph.recompute_tags();
        Ok(graph)
    }

    /// Parses a baked `navgraph.bin` and verifies bounds, respawn seeds, and spacing.
    pub fn from_bytes_checked(
        bytes: &[u8],
        expected_bounds: NavBounds,
        expected_seeds: &[[f32; 3]],
        expected_spacing: f64,
    ) -> Result<Self, NavError> {
        let g = Self::from_bytes(bytes)?;
        let want_seed = seed_hash(expected_seeds);
        if g.seed_hash != want_seed {
            return Err(NavError::SeedHashMismatch {
                expected: want_seed,
                actual: g.seed_hash,
            });
        }
        if (g.spacing - expected_spacing).abs() > 1e-9 {
            return Err(NavError::SpacingMismatch {
                expected: expected_spacing,
                actual: g.spacing,
            });
        }
        for i in 0..3 {
            if (g.bounds.min[i] - expected_bounds.min[i]).abs() > 1e-4
                || (g.bounds.max[i] - expected_bounds.max[i]).abs() > 1e-4
            {
                return Err(NavError::BoundsMismatch);
            }
        }
        Ok(g)
    }

    /// Serializes this graph into `navgraph.bin` v2 format (matching `navGraph.ts` `toBuffer`).
    pub fn to_bytes(&self, seeds: &[[f32; 3]]) -> Result<Vec<u8>, NavError> {
        let n = self.px.len();
        let mut edges = 0usize;
        for (i, nbs) in self.adj.iter().enumerate() {
            let mut seen_higher = false;
            for &j in nbs {
                if j > i {
                    edges += 1;
                    seen_higher = true;
                } else if seen_higher || j == i {
                    return Err(NavError::CannotBakeAdjacencyOrder(i));
                }
            }
        }
        let py_off = (80 + 4 * n + 7) & !7;
        let off_off = py_off + 8 * n;
        let nb_off = off_off + 4 * (n + 1);
        let mut buf = vec![0u8; nb_off + 4 * edges];

        buf[0..4].copy_from_slice(&NAV_MAGIC.to_le_bytes());
        buf[4..8].copy_from_slice(&NAV_VERSION.to_le_bytes());
        buf[8..12].copy_from_slice(&(n as u32).to_le_bytes());
        buf[12..16].copy_from_slice(&(edges as u32).to_le_bytes());
        buf[16..20].copy_from_slice(&seed_hash(seeds).to_le_bytes());
        buf[24..32].copy_from_slice(&self.spacing.to_le_bytes());
        let b_arr = [
            self.bounds.min[0] as f64,
            self.bounds.min[1] as f64,
            self.bounds.min[2] as f64,
            self.bounds.max[0] as f64,
            self.bounds.max[1] as f64,
            self.bounds.max[2] as f64,
        ];
        for (i, v) in b_arr.into_iter().enumerate() {
            let off = 32 + i * 8;
            buf[off..off + 8].copy_from_slice(&v.to_le_bytes());
        }

        let mut e = 0usize;
        for i in 0..n {
            let ix = ((self.px[i] as f64 - self.min_x) / self.spacing).round().max(0.0) as u16;
            let iz = ((self.pz[i] as f64 - self.min_z) / self.spacing).round().max(0.0) as u16;
            buf[80 + i * 2..80 + i * 2 + 2].copy_from_slice(&ix.to_le_bytes());
            buf[80 + 2 * n + i * 2..80 + 2 * n + i * 2 + 2].copy_from_slice(&iz.to_le_bytes());
            let py_b = (self.py[i] as f64).to_le_bytes();
            buf[py_off + i * 8..py_off + i * 8 + 8].copy_from_slice(&py_b);
            buf[off_off + i * 4..off_off + i * 4 + 4].copy_from_slice(&(e as u32).to_le_bytes());
            for &j in &self.adj[i] {
                if j > i {
                    buf[nb_off + e * 4..nb_off + e * 4 + 4]
                        .copy_from_slice(&(j as u32).to_le_bytes());
                    e += 1;
                }
            }
        }
        buf[off_off + n * 4..off_off + n * 4 + 4].copy_from_slice(&(e as u32).to_le_bytes());
        Ok(buf)
    }

    /// Constructs a navigation graph programmatically from waypoints and bidirectional edges.
    /// Useful for procedural fallback arenas and unit tests.
    pub fn from_waypoints(
        spacing: f64,
        bounds: NavBounds,
        positions: Vec<[f32; 3]>,
        edges: &[(usize, usize)],
    ) -> Self {
        let n = positions.len();
        let mut px = Vec::with_capacity(n);
        let mut py = Vec::with_capacity(n);
        let mut pz = Vec::with_capacity(n);
        let mut adj = vec![Vec::new(); n];
        let mut cells: HashMap<i64, Vec<usize>> = HashMap::with_capacity(n);
        let mut pmin = [f32::INFINITY; 3];
        let mut pmax = [f32::NEG_INFINITY; 3];
        let min_x = bounds.min[0] as f64;
        let min_z = bounds.min[2] as f64;

        for (i, pos) in positions.into_iter().enumerate() {
            px.push(pos[0]);
            py.push(pos[1]);
            pz.push(pos[2]);
            pmin[0] = pmin[0].min(pos[0]);
            pmin[1] = pmin[1].min(pos[1]);
            pmin[2] = pmin[2].min(pos[2]);
            pmax[0] = pmax[0].max(pos[0]);
            pmax[1] = pmax[1].max(pos[1]);
            pmax[2] = pmax[2].max(pos[2]);
            let ix = ((pos[0] as f64 - min_x) / spacing).round() as i32;
            let iz = ((pos[2] as f64 - min_z) / spacing).round() as i32;
            cells.entry(Self::cell_key(ix, iz)).or_default().push(i);
        }

        for &(a, b) in edges {
            if a < n && b < n && a != b {
                if !adj[a].contains(&b) {
                    adj[a].push(b);
                }
                if !adj[b].contains(&a) {
                    adj[b].push(a);
                }
            }
        }
        for list in &mut adj {
            list.sort_unstable();
        }

        let playable_bounds = if n > 0 {
            NavBounds { min: pmin, max: pmax }
        } else {
            bounds
        };

        let mut g = Self {
            px,
            py,
            pz,
            adj,
            cells,
            lane_tags: Vec::new(),
            region_tags: Vec::new(),
            bomb_sites: Vec::new(),
            spacing,
            min_x,
            min_z,
            flat_diagonal: (spacing * std::f64::consts::SQRT_2) as f32,
            bounds,
            playable_bounds,
            seed_hash: 0,
        };
        g.recompute_tags();
        g
    }

    pub fn set_bomb_sites(&mut self, sites: Vec<BombSite>) {
        self.bomb_sites = sites;
        self.recompute_tags();
    }

    pub fn set_spawn_regions(&mut self, red_spawns: &[[f32; 3]], blue_spawns: &[[f32; 3]]) {
        self.recompute_tags();
        const SPAWN_RADIUS_SQ: f32 = 100.0; // 10m
        for i in 0..self.px.len() {
            let p = self.pos(i);
            let mut is_red = false;
            for sp in red_spawns {
                let d2 = (p[0] - sp[0]).powi(2) + (p[2] - sp[2]).powi(2);
                if d2 <= SPAWN_RADIUS_SQ {
                    is_red = true;
                    break;
                }
            }
            if is_red {
                self.lane_tags[i] = LaneTag::RedSpawn;
                continue;
            }
            for sp in blue_spawns {
                let d2 = (p[0] - sp[0]).powi(2) + (p[2] - sp[2]).powi(2);
                if d2 <= SPAWN_RADIUS_SQ {
                    self.lane_tags[i] = LaneTag::BlueSpawn;
                    break;
                }
            }
        }
    }

    fn recompute_tags(&mut self) {
        let n = self.px.len();
        self.lane_tags.resize(n, LaneTag::Center);
        self.region_tags.resize(n, 0);
        let center = self.playable_bounds.center();
        let size = self.playable_bounds.size();
        let half_x = (size[0] * 0.5).max(1.0);
        let half_z = (size[2] * 0.5).max(1.0);

        for i in 0..n {
            let x = self.px[i];
            let y = self.py[i];
            let z = self.pz[i];

            // Bomb site proximity overrides lane tag.
            let mut tagged = false;
            for site in &self.bomb_sites {
                let dx = x - site.pos[0];
                let dy = y - site.pos[1];
                let dz = z - site.pos[2];
                if dx * dx + dz * dz <= 36.0 && dy.abs() <= 2.5 {
                    self.lane_tags[i] = if site.area == 0 {
                        LaneTag::SiteA
                    } else {
                        LaneTag::SiteB
                    };
                    tagged = true;
                    break;
                }
            }
            if !tagged {
                let nx = (x - center[0]) / half_x;
                self.lane_tags[i] = if nx < -0.30 {
                    LaneTag::Left
                } else if nx > 0.30 {
                    LaneTag::Right
                } else {
                    LaneTag::Center
                };
            }

            // Coarse 4x4 sector region tag (0..15)
            let sx = (((x - self.playable_bounds.min[0]) / (half_x * 2.0)).clamp(0.0, 0.999) * 4.0) as u16;
            let sz = (((z - self.playable_bounds.min[2]) / (half_z * 2.0)).clamp(0.0, 0.999) * 4.0) as u16;
            self.region_tags[i] = sz * 4 + sx;
        }
    }

    #[inline]
    pub fn len(&self) -> usize {
        self.px.len()
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.px.is_empty()
    }

    #[inline]
    pub fn pos(&self, idx: usize) -> [f32; 3] {
        [self.px[idx], self.py[idx], self.pz[idx]]
    }

    #[inline]
    pub fn node_pos(&self, idx: usize) -> Option<[f32; 3]> {
        if idx < self.px.len() {
            Some([self.px[idx], self.py[idx], self.pz[idx]])
        } else {
            None
        }
    }

    pub fn path(
        &self,
        start: usize,
        goal: usize,
        avoid_nodes: &[usize],
        avoid_radius_sq: f32,
        avoid_penalty: f32,
    ) -> Option<Vec<usize>> {
        let mut scratch = crate::astar::NavScratch::default();
        self.find_path(&mut scratch, start, goal, avoid_nodes, avoid_radius_sq, avoid_penalty)
            .map(|nodes| nodes.to_vec())
    }

    pub fn waypoints(&self) -> impl Iterator<Item = [f32; 3]> + '_ {
        (0..self.px.len()).map(move |i| [self.px[i], self.py[i], self.pz[i]])
    }

    #[inline]
    pub fn edges(&self, idx: usize) -> &[usize] {
        &self.adj[idx]
    }

    #[inline]
    pub fn lane_tag(&self, idx: usize) -> LaneTag {
        self.lane_tags[idx]
    }

    #[inline]
    pub fn region_tag(&self, idx: usize) -> u16 {
        self.region_tags[idx]
    }

    #[inline]
    pub fn bomb_sites(&self) -> &[BombSite] {
        &self.bomb_sites
    }

    #[inline]
    pub fn bounds(&self) -> NavBounds {
        self.bounds
    }

    #[inline]
    pub fn playable_bounds(&self) -> NavBounds {
        self.playable_bounds
    }

    #[inline]
    pub fn spacing(&self) -> f64 {
        self.spacing
    }

    #[inline]
    pub fn seed_hash_value(&self) -> u32 {
        self.seed_hash
    }

    /// Nearest node within `radius_cells` grid cells (vertical distance weighted 2x).
    pub fn nearest(&self, p: [f32; 3], radius_cells: i32) -> Option<usize> {
        if self.px.is_empty() {
            return None;
        }
        let cx = ((p[0] as f64 - self.min_x) / self.spacing).round() as i32;
        let cz = ((p[2] as f64 - self.min_z) / self.spacing).round() as i32;
        let mut best: Option<usize> = None;
        let mut best_d = f32::INFINITY;
        for r in 0..=radius_cells {
            for ix in (cx - r)..=(cx + r) {
                for iz in (cz - r)..=(cz + r) {
                    if (ix - cx).abs().max((iz - cz).abs()) != r {
                        continue;
                    }
                    let Some(list) = self.cells.get(&Self::cell_key(ix, iz)) else {
                        continue;
                    };
                    for &i in list {
                        let dy = (self.py[i] - p[1]) * 2.0;
                        let dx = self.px[i] - p[0];
                        let dz = self.pz[i] - p[2];
                        let d = dx * dx + dy * dy + dz * dz;
                        if d < best_d {
                            best_d = d;
                            best = Some(i);
                        }
                    }
                }
            }
            if best.is_some() && r >= 1 {
                break;
            }
        }
        best
    }

    /// Deterministic random-node helper given a unit float `u in [0, 1)`.
    pub fn node_at_unit(&self, u: f32) -> Option<usize> {
        if self.px.is_empty() {
            None
        } else {
            let idx = ((u.clamp(0.0, 0.999_999) * self.px.len() as f32) as usize)
                .min(self.px.len() - 1);
            Some(idx)
        }
    }
}

#[inline]
fn read_u16_le(b: &[u8], off: usize) -> u16 {
    u16::from_le_bytes([b[off], b[off + 1]])
}

#[inline]
fn read_u32_le(b: &[u8], off: usize) -> u32 {
    u32::from_le_bytes([b[off], b[off + 1], b[off + 2], b[off + 3]])
}

#[inline]
fn read_f64_le(b: &[u8], off: usize) -> f64 {
    f64::from_le_bytes([
        b[off],
        b[off + 1],
        b[off + 2],
        b[off + 3],
        b[off + 4],
        b[off + 5],
        b[off + 6],
        b[off + 7],
    ])
}
