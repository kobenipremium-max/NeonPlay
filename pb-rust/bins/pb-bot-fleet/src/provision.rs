use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine as _;
use pb_db::Db;
use rand::RngCore;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use thiserror::Error;
use tokio::sync::Semaphore;

#[derive(Debug, Error)]
pub enum ProvisionError {
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("json error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("db error: {0}")]
    Db(String),
    #[error("postgres error: {0}")]
    Pg(#[from] tokio_postgres::Error),
    #[error("validation error: {0}")]
    Validation(String),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BotProfile {
    pub password: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub token: String,
    pub nickname: String,
    pub skill: f64,
    #[serde(default)]
    pub gear: HashMap<String, i32>,
}

fn read_json<T: for<'de> Deserialize<'de>>(path: &Path) -> Result<T, ProvisionError> {
    let raw = std::fs::read(path)?;
    Ok(serde_json::from_slice(&raw)?)
}

fn save_json_atomic<T: Serialize>(path: &Path, val: &T) -> Result<(), ProvisionError> {
    let bytes = serde_json::to_vec(val)?;
    let tmp = PathBuf::from(format!("{}.new", path.display()));
    std::fs::write(&tmp, &bytes)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600));
    }
    std::fs::rename(&tmp, path)?;
    Ok(())
}

pub async fn run_provision(dir: &Path) -> Result<(), ProvisionError> {
    let counts: Vec<usize> = read_json(&dir.join("targets.json"))?;
    if counts.len() != 11 {
        return Err(ProvisionError::Validation(
            "expected eleven channel targets".to_string(),
        ));
    }
    let donors: BTreeMap<String, BotProfile> = read_json(&dir.join("donors.json"))?;
    if donors.len() != 100 {
        return Err(ProvisionError::Validation(
            "expected the 100 approved donors".to_string(),
        ));
    }
    let names: Vec<String> = donors.keys().cloned().collect();

    let cfg = pb_config::load().map_err(|e| ProvisionError::Validation(e.to_string()))?;
    let db = Arc::new(
        Db::open(&cfg)
            .await
            .map_err(|e| ProvisionError::Db(e.to_string()))?,
    );

    for (channel_idx, &target) in counts.iter().enumerate() {
        if !(50..=150).contains(&target) {
            return Err(ProvisionError::Validation(format!(
                "invalid target for channel {}",
                channel_idx + 1
            )));
        }
        let channel = channel_idx + 1;
        let path = dir.join(format!("channel-{channel:02}.json"));
        let mut accounts: BTreeMap<String, BotProfile> = match read_json(&path) {
            Ok(a) => a,
            Err(ProvisionError::Io(e)) if e.kind() == std::io::ErrorKind::NotFound => {
                BTreeMap::new()
            }
            Err(e) => return Err(e),
        };

        for i in 0..target {
            let donor_name = &names[i % names.len()];
            let mut donor = donors[donor_name].clone();
            if channel == 1 && i < names.len() {
                accounts.insert(donor_name.clone(), donor);
                continue;
            }
            let user = format!("NeonBot{channel:02}{:03}", i + 1);
            if accounts.contains_key(&user) {
                continue;
            }
            let mut rnd = [0u8; 24];
            rand::thread_rng().fill_bytes(&mut rnd);
            donor.password = URL_SAFE_NO_PAD.encode(rnd);
            donor.token.clear();
            donor.nickname = format!("{}{channel:02}{}", donor.nickname, i / names.len());
            if donor.nickname.len() > 16 {
                return Err(ProvisionError::Validation(format!(
                    "nickname exceeds the protocol limit for {user}"
                )));
            }
            accounts.insert(user, donor);
        }

        if accounts.len() != target {
            return Err(ProvisionError::Validation(format!(
                "channel {channel} has unexpected staged account count ({} != {target})",
                accounts.len()
            )));
        }
        save_json_atomic(&path, &accounts)?;
        provision_channel(Arc::clone(&db), &mut accounts).await?;
        save_json_atomic(&path, &accounts)?;
        println!("Channel {channel:02} ready: {} profiles", accounts.len());
    }

    Ok(())
}

async fn provision_channel(
    db: Arc<Db>,
    accounts: &mut BTreeMap<String, BotProfile>,
) -> Result<(), ProvisionError> {
    let sem = Arc::new(Semaphore::new(6));
    let mut handles = Vec::new();
    for (name, profile) in accounts.iter() {
        if !profile.token.is_empty() {
            continue;
        }
        let permit = Arc::clone(&sem).acquire_owned().await.unwrap();
        let db = Arc::clone(&db);
        let name = name.clone();
        let profile = profile.clone();
        handles.push(tokio::spawn(async move {
            let _permit = permit;
            let res = provision_one(&db, &name, &profile).await;
            (name, res)
        }));
    }

    let mut first_err: Option<ProvisionError> = None;
    for h in handles {
        match h.await {
            Ok((name, Ok(token))) => {
                if let Some(p) = accounts.get_mut(&name) {
                    p.token = token;
                }
            }
            Ok((name, Err(e))) => {
                if first_err.is_none() {
                    first_err = Some(ProvisionError::Db(format!("{name}: {e}")));
                }
            }
            Err(e) => {
                if first_err.is_none() {
                    first_err = Some(ProvisionError::Db(format!("task join error: {e}")));
                }
            }
        }
    }
    if let Some(err) = first_err {
        return Err(err);
    }
    Ok(())
}

async fn provision_one(
    db: &Db,
    username: &str,
    p: &BotProfile,
) -> Result<String, ProvisionError> {
    let email = format!("{username}@webclient.local");
    let res = match db.register_account(username, &p.password, &email).await {
        Ok(r) => r,
        Err(e) if e.api_status() == Some(409) => db
            .login_account(username, &p.password)
            .await
            .map_err(|le| ProvisionError::Db(le.to_string()))?,
        Err(e) => return Err(ProvisionError::Db(e.to_string())),
    };

    let mut client = db
        .pool()
        .get()
        .await
        .map_err(|e| ProvisionError::Db(e.to_string()))?;
    let tx = client.transaction().await?;

    let rank_row = tx
        .query_one(
            "SELECT id FROM system_player_ranks WHERE id BETWEEN 25 AND 46 ORDER BY random() LIMIT 1",
            &[],
        )
        .await?;
    let rank: i32 = rank_row.get(0);

    let username_s: &str = username;
    let nick_s: &str = &p.nickname;
    let email_s: &str = &email;
    let pid_row = tx
        .query_one(
            "UPDATE accounts a SET nickname=$2, gold=5000000, cash=5000000, rank=r.id, experience=r.on_all_exp
             FROM system_player_ranks r WHERE a.username=$1 AND a.email=$3 AND a.access_level=0 AND r.id=$4
             RETURNING a.player_id",
            &[&username_s, &nick_s, &email_s, &rank],
        )
        .await?;
    let pid: i64 = pid_row.get(0);

    let g = |k: &str| -> i32 { p.gear.get(k).copied().unwrap_or(0) };
    let primary = g("primary");
    let secondary = g("secondary");
    let melee = g("melee");
    let grenade = g("grenade");
    let special = g("special");
    let red = g("red");
    let blue = g("blue");
    let head = g("head");
    let beret = g("beret");

    tx.execute(
        "INSERT INTO player_equipments(owner_id,weapon_primary,weapon_secondary,weapon_melee,weapon_explosive,weapon_special,chara_red_side,chara_blue_side,part_head,beret_item_part)
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10)
         ON CONFLICT(owner_id) DO UPDATE SET
         weapon_primary=excluded.weapon_primary,weapon_secondary=excluded.weapon_secondary,weapon_melee=excluded.weapon_melee,weapon_explosive=excluded.weapon_explosive,weapon_special=excluded.weapon_special,
         chara_red_side=excluded.chara_red_side,chara_blue_side=excluded.chara_blue_side,part_head=excluded.part_head,beret_item_part=excluded.beret_item_part",
        &[&pid, &primary, &secondary, &melee, &grenade, &special, &red, &blue, &head, &beret],
    )
    .await?;

    let item_ids: Vec<i32> = p.gear.values().copied().filter(|&id| id > 0).collect();
    tx.execute(
        "INSERT INTO player_items(owner_id,id,name,count,equip)
         SELECT $1, item.id, 'Pro loadout',31536000,1 FROM (SELECT DISTINCT UNNEST($2::int[]) AS id) item
         WHERE NOT EXISTS (SELECT 1 FROM player_items i WHERE i.owner_id=$1 AND i.id=item.id AND i.count>0)",
        &[&pid, &item_ids],
    )
    .await?;

    tx.execute(
        "INSERT INTO player_characters(owner_id,id,slot,name,create_date)
         SELECT $1, v.id, COALESCE((SELECT max(slot) FROM player_characters WHERE owner_id=$1 AND slot<255),-1)+v.slot_add,
         'Pro character',extract(epoch FROM now())::bigint
         FROM (VALUES ($2::int,1),($3::int,2)) v(id,slot_add)
         WHERE NOT EXISTS (SELECT 1 FROM player_characters c WHERE c.owner_id=$1 AND c.id=v.id)",
        &[&pid, &red, &blue],
    )
    .await?;

    tx.commit().await?;
    Ok(res.token)
}
