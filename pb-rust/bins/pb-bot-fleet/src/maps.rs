use pb_nav::{BombSite, NavBounds, NavGraph};
use serde::Deserialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

#[derive(Debug, Clone)]
pub struct SpawnPoint {
    pub feet: [f32; 3],
    pub yaw: f32,
    pub team: u8,
}

#[derive(Debug, Clone)]
pub struct MapAssets {
    pub slug: String,
    pub map_id: i32,
    pub graph: NavGraph,
    pub spawns: Vec<SpawnPoint>,
    pub bomb_sites: Vec<BombSite>,
    pub min_y: f32,
}

#[derive(Debug, Clone, Deserialize)]
struct MapIndexEntry {
    id: String,
    #[serde(rename = "mapId")]
    map_id: Option<i32>,
    #[serde(default)]
    teams: TeamCount,
}

#[derive(Debug, Clone, Default, Deserialize)]
struct TeamCount {
    #[serde(default)]
    red: i32,
    #[serde(default)]
    blue: i32,
}

#[derive(Debug, Deserialize)]
struct CollisionJson {
    bounds: BoundsJson,
    #[serde(default)]
    respawns: Vec<RawRespawn>,
}

#[derive(Debug, Deserialize)]
struct BoundsJson {
    min: [f32; 3],
    max: [f32; 3],
}

#[derive(Debug, Deserialize)]
struct RawRespawn {
    #[serde(default)]
    name: String,
    pos: [f32; 3],
    #[serde(rename = "yawDeg", default)]
    yaw_deg: f32,
    #[serde(rename = "floorY")]
    floor_y: Option<f32>,
    #[serde(default)]
    team: Option<serde_json::Value>,
}

#[derive(Debug, Default, Deserialize)]
struct MatchDataDoc {
    #[serde(default)]
    maps: HashMap<String, MatchMapEntry>,
}

#[derive(Debug, Default, Deserialize)]
struct MatchMapEntry {
    #[serde(default)]
    bombs: Vec<[f32; 3]>,
}

#[derive(Clone)]
pub struct MapCatalog {
    assets_origin: String,
    assets_dir: Option<PathBuf>,
    map_slugs: HashMap<i32, String>,
    bombs_by_map_id: HashMap<i32, Vec<BombSite>>,
}

impl MapCatalog {
    pub async fn load(
        assets_origin: &str,
        assets_dir: Option<PathBuf>,
        match_data_path: Option<&Path>,
    ) -> Self {
        let mut map_slugs = HashMap::new();
        map_slugs.insert(4, "nstation".to_string());
        map_slugs.insert(7, "burninghall".to_string());
        map_slugs.insert(2, "redrock".to_string());
        map_slugs.insert(36, "metro".to_string());
        map_slugs.insert(5, "downtown".to_string());
        map_slugs.insert(6, "luxville".to_string());
        map_slugs.insert(9, "blowcity".to_string());

        let index_bytes = Self::fetch_or_read(
            assets_origin,
            assets_dir.as_deref(),
            "/assets/maps/index.json",
            "maps/index.json",
        )
        .await;
        if let Some(raw) = index_bytes {
            if let Ok(entries) = serde_json::from_slice::<Vec<MapIndexEntry>>(&raw) {
                for e in entries {
                    if let Some(mid) = e.map_id {
                        if e.teams.red > 0 && e.teams.blue > 0 {
                            map_slugs.entry(mid).or_insert(e.id);
                        }
                    }
                }
            }
        }

        let mut bombs_by_map_id = HashMap::new();
        if let Some(p) = match_data_path {
            if let Ok(raw) = std::fs::read(p) {
                if let Ok(doc) = serde_json::from_slice::<MatchDataDoc>(&raw) {
                    for (k, entry) in doc.maps {
                        if let Ok(mid) = k.parse::<i32>() {
                            let sites: Vec<BombSite> = entry
                                .bombs
                                .into_iter()
                                .enumerate()
                                .filter(|(_, pos)| {
                                    !(pos[0] == 0.0 && pos[1] == 0.0 && pos[2] == 0.0)
                                })
                                .map(|(area, pos)| BombSite {
                                    area: area as u8,
                                    pos,
                                })
                                .collect();
                            if !sites.is_empty() {
                                bombs_by_map_id.insert(mid, sites);
                            }
                        }
                    }
                }
            }
        }

        Self {
            assets_origin: assets_origin.trim_end_matches('/').to_string(),
            assets_dir,
            map_slugs,
            bombs_by_map_id,
        }
    }

    pub fn slug_for_map_id(&self, map_id: i32) -> Option<&str> {
        self.map_slugs.get(&map_id).map(|s| s.as_str())
    }

    pub fn supports_bot_room(
        &self,
        map_id: i32,
        room_type: u8,
        stage: u8,
        flag: u32,
    ) -> Option<String> {
        // Supports TDM (4) and Bomb Mission (2) non-AI/non-password rooms.
        if (room_type != 4 && room_type != 2) || stage == 2 || (flag & 4) != 0 {
            return None;
        }
        self.map_slugs.get(&map_id).cloned()
    }

    pub async fn load_map(&self, map_id: i32) -> Result<MapAssets, String> {
        let slug = self
            .slug_for_map_id(map_id)
            .unwrap_or("nstation")
            .to_string();

        let col_bytes = Self::fetch_or_read(
            &self.assets_origin,
            self.assets_dir.as_deref(),
            &format!("/assets/maps/{slug}/collision.json"),
            &format!("maps/{slug}/collision.json"),
        )
        .await
        .ok_or_else(|| format!("collision.json missing for {slug}"))?;

        let col: CollisionJson =
            serde_json::from_slice(&col_bytes).map_err(|e| format!("parse collision.json: {e}"))?;
        let spawns = assign_teams(&col.respawns);
        if !spawns.iter().any(|s| s.team == 0) || !spawns.iter().any(|s| s.team == 1) {
            return Err(format!("missing team spawns for {slug}"));
        }

        let bounds = NavBounds {
            min: col.bounds.min,
            max: col.bounds.max,
        };
        let mut graph = match Self::fetch_or_read(
            &self.assets_origin,
            self.assets_dir.as_deref(),
            &format!("/assets/maps/{slug}/navgraph.bin"),
            &format!("maps/{slug}/navgraph.bin"),
        )
        .await
        {
            Some(bin) => NavGraph::from_bytes(&bin).unwrap_or_else(|_| build_fallback_grid(bounds)),
            None => build_fallback_grid(bounds),
        };

        let bomb_sites = self
            .bombs_by_map_id
            .get(&map_id)
            .cloned()
            .unwrap_or_default();
        if !bomb_sites.is_empty() {
            graph.set_bomb_sites(bomb_sites.clone());
        }
        let red: Vec<[f32; 3]> = spawns
            .iter()
            .filter(|s| s.team == 0)
            .map(|s| s.feet)
            .collect();
        let blue: Vec<[f32; 3]> = spawns
            .iter()
            .filter(|s| s.team == 1)
            .map(|s| s.feet)
            .collect();
        graph.set_spawn_regions(&red, &blue);

        Ok(MapAssets {
            slug,
            map_id,
            graph,
            spawns,
            bomb_sites,
            min_y: bounds.min[1],
        })
    }

    async fn fetch_or_read(
        origin: &str,
        dir: Option<&Path>,
        url_path: &str,
        rel_path: &str,
    ) -> Option<Vec<u8>> {
        if let Some(base) = dir {
            let candidates = [base.join(rel_path), base.join("assets").join(rel_path)];
            for c in candidates {
                if let Ok(b) = tokio::fs::read(&c).await {
                    return Some(b);
                }
            }
        }
        http_get_bytes(origin, url_path).await
    }
}

fn build_fallback_grid(bounds: NavBounds) -> NavGraph {
    let spacing = 2.5f32;
    let floor_y = bounds.min[1] + 0.1;
    let nx = (((bounds.max[0] - bounds.min[0]) / spacing).ceil() as usize).clamp(4, 32);
    let nz = (((bounds.max[2] - bounds.min[2]) / spacing).ceil() as usize).clamp(4, 32);
    let mut positions = Vec::with_capacity(nx * nz);
    let mut edges = Vec::new();
    for iz in 0..nz {
        for ix in 0..nx {
            positions.push([
                bounds.min[0] + ix as f32 * spacing,
                floor_y,
                bounds.min[2] + iz as f32 * spacing,
            ]);
        }
    }
    for iz in 0..nz {
        for ix in 0..nx {
            let i = iz * nx + ix;
            if ix + 1 < nx {
                edges.push((i, i + 1));
            }
            if iz + 1 < nz {
                edges.push((i, i + nx));
            }
            if ix + 1 < nx && iz + 1 < nz {
                edges.push((i, i + nx + 1));
            }
            if ix + 1 < nx && iz > 0 {
                edges.push((i, i - nx + 1));
            }
        }
    }
    NavGraph::from_waypoints(spacing as f64, bounds, positions, &edges)
}

fn parse_team(v: Option<&serde_json::Value>) -> Option<u8> {
    let val = v?;
    if let Some(n) = val.as_i64() {
        return Some((n.rem_euclid(2)) as u8);
    }
    if let Some(s) = val.as_str() {
        let lower = s.to_ascii_lowercase();
        if lower.starts_with('r') || lower == "0" {
            return Some(0);
        }
        if lower.starts_with('b') || lower == "1" {
            return Some(1);
        }
    }
    None
}

fn spawn_yaw(r: &RawRespawn) -> f32 {
    if r.name.ends_with("_generated") {
        (-r.yaw_deg).to_radians()
    } else {
        r.yaw_deg.to_radians() + std::f32::consts::PI
    }
}

fn assign_teams(raw: &[RawRespawn]) -> Vec<SpawnPoint> {
    let mut pts: Vec<(SpawnPoint, Option<u8>)> = raw
        .iter()
        .map(|r| {
            (
                SpawnPoint {
                    feet: [r.pos[0], r.floor_y.unwrap_or(r.pos[1]), r.pos[2]],
                    yaw: spawn_yaw(r),
                    team: 0,
                },
                parse_team(r.team.as_ref()),
            )
        })
        .collect();

    if !pts.is_empty() && pts.iter().all(|(_, t)| t.is_some()) {
        for (sp, t) in &mut pts {
            sp.team = t.unwrap_or(0);
        }
        return pts.into_iter().map(|(sp, _)| sp).collect();
    }

    if pts.len() >= 2 {
        let dist2 = |a: [f32; 3], b: [f32; 3]| -> f32 {
            (a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)
        };
        let mut a = pts[0].0.feet;
        let mut b = pts
            .iter()
            .max_by(|x, y| dist2(x.0.feet, a).total_cmp(&dist2(y.0.feet, a)))
            .map(|x| x.0.feet)
            .unwrap_or(a);
        a = pts
            .iter()
            .max_by(|x, y| dist2(x.0.feet, b).total_cmp(&dist2(y.0.feet, b)))
            .map(|x| x.0.feet)
            .unwrap_or(b);

        for _ in 0..5 {
            let mut ca = [0.0f32; 3];
            let mut cb = [0.0f32; 3];
            let mut na = 0usize;
            let mut nb = 0usize;
            for (sp, _) in &mut pts {
                if dist2(sp.feet, a) <= dist2(sp.feet, b) {
                    ca[0] += sp.feet[0];
                    ca[1] += sp.feet[1];
                    ca[2] += sp.feet[2];
                    na += 1;
                    sp.team = 0;
                } else {
                    cb[0] += sp.feet[0];
                    cb[1] += sp.feet[1];
                    cb[2] += sp.feet[2];
                    nb += 1;
                    sp.team = 1;
                }
            }
            if na == 0 || nb == 0 {
                break;
            }
            a = [ca[0] / na as f32, ca[1] / na as f32, ca[2] / na as f32];
            b = [cb[0] / nb as f32, cb[1] / nb as f32, cb[2] / nb as f32];
        }
        let reds = pts.iter().filter(|(sp, _)| sp.team == 0).count();
        if reds > 0 && reds < pts.len() {
            return pts.into_iter().map(|(sp, _)| sp).collect();
        }
    }

    for (i, (sp, _)) in pts.iter_mut().enumerate() {
        sp.team = (i % 2) as u8;
    }
    pts.into_iter().map(|(sp, _)| sp).collect()
}

async fn http_get_bytes(origin: &str, path: &str) -> Option<Vec<u8>> {
    let rest = origin.strip_prefix("http://")?;
    let host_port = rest.split('/').next()?;
    let addr = if host_port.contains(':') {
        host_port.to_string()
    } else {
        format!("{host_port}:80")
    };
    let mut stream = TcpStream::connect(&addr).await.ok()?;
    let req = format!(
        "GET {path} HTTP/1.1\r\nHost: {host_port}\r\nConnection: close\r\n\r\n"
    );
    stream.write_all(req.as_bytes()).await.ok()?;
    let mut raw = Vec::new();
    stream.read_to_end(&mut raw).await.ok()?;
    let hdr_end = raw.windows(4).position(|w| w == b"\r\n\r\n")?;
    let hdr = std::str::from_utf8(&raw[..hdr_end]).ok()?;
    let status_line = hdr.lines().next()?;
    if !status_line.contains(" 200 ") {
        return None;
    }
    Some(raw[hdr_end + 4..].to_vec())
}
