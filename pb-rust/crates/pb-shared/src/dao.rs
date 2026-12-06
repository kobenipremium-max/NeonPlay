use crate::account::{Account, ClanModel};
use crate::items::ItemsModel;
use crate::models::{
    CharacterModel, FriendModel, MissionSlot, PlayerBattlepass, PlayerBonus, PlayerCompetitive,
    PlayerConfig, PlayerEquipment, PlayerEvent, PlayerMessage, PlayerMissions, PlayerReport,
    PlayerTitles, QuickstartModel, StatKind, MISSION_SLOTS,
};
use bytes::BytesMut;
use chrono::{DateTime, NaiveDateTime, Utc};
use deadpool_postgres::Pool;
use std::collections::HashMap;
use std::error::Error as StdError;
use tokio_postgres::types::{to_sql_checked, FromSql, IsNull, ToSql, Type};
use tokio_postgres::Row;
use tracing::warn;

/// Permanent VIP expiration timestamp fitting in `u32` (`yyMMddHHmm`: `2042-12-31 23:59`).
pub const PERMANENT_VIP_EXPIRATE: u32 = 4_212_312_359;

#[derive(Debug, Clone, PartialEq)]
pub enum DbVal {
    Null,
    Bool(bool),
    I16(i16),
    I32(i32),
    I64(i64),
    F32(f32),
    F64(f64),
    Str(String),
    Bytes(Vec<u8>),
}

pub type RowMap = HashMap<String, DbVal>;

#[derive(Debug, Clone)]
struct PgAny(DbVal);

fn decode_pg_numeric(raw: &[u8]) -> Option<f64> {
    if raw.len() < 8 {
        return None;
    }
    let ndigits = u16::from_be_bytes([raw[0], raw[1]]) as usize;
    let weight = i16::from_be_bytes([raw[2], raw[3]]) as i32;
    let sign = u16::from_be_bytes([raw[4], raw[5]]);
    if sign == 0xC000 {
        return Some(f64::NAN);
    }
    if raw.len() < 8 + ndigits * 2 {
        return None;
    }
    let mut val = 0.0f64;
    for i in 0..ndigits {
        let d = i16::from_be_bytes([raw[8 + i * 2], raw[9 + i * 2]]) as f64;
        let exp = weight - (i as i32);
        val += d * 10000.0f64.powi(exp);
    }
    if sign == 0x4000 {
        val = -val;
    }
    Some(val)
}

impl<'a> FromSql<'a> for PgAny {
    fn from_sql(ty: &Type, raw: &'a [u8]) -> Result<Self, Box<dyn StdError + Sync + Send>> {
        let val = match *ty {
            Type::BOOL => DbVal::Bool(<bool as FromSql>::from_sql(ty, raw)?),
            Type::INT2 => DbVal::I16(<i16 as FromSql>::from_sql(ty, raw)?),
            Type::INT4 => DbVal::I32(<i32 as FromSql>::from_sql(ty, raw)?),
            Type::INT8 => DbVal::I64(<i64 as FromSql>::from_sql(ty, raw)?),
            Type::FLOAT4 => DbVal::F32(<f32 as FromSql>::from_sql(ty, raw)?),
            Type::FLOAT8 => DbVal::F64(<f64 as FromSql>::from_sql(ty, raw)?),
            Type::BYTEA => DbVal::Bytes(<Vec<u8> as FromSql>::from_sql(ty, raw)?),
            Type::TIMESTAMP => {
                let dt = <NaiveDateTime as FromSql>::from_sql(ty, raw)?;
                DbVal::Str(dt.to_string())
            }
            Type::TIMESTAMPTZ => {
                let dt = <DateTime<Utc> as FromSql>::from_sql(ty, raw)?;
                DbVal::Str(dt.to_rfc3339())
            }
            Type::NUMERIC => match decode_pg_numeric(raw) {
                Some(f) => DbVal::F64(f),
                None => DbVal::Null,
            },
            Type::JSONB => {
                let slice = if raw.first() == Some(&1) { &raw[1..] } else { raw };
                DbVal::Str(String::from_utf8_lossy(slice).into_owned())
            }
            _ if ty.name() == "macaddr" && raw.len() == 6 => DbVal::Str(format!(
                "{:02x}:{:02x}:{:02x}:{:02x}:{:02x}:{:02x}",
                raw[0], raw[1], raw[2], raw[3], raw[4], raw[5]
            )),
            _ if <&str as FromSql>::accepts(ty) => {
                DbVal::Str(<&str as FromSql>::from_sql(ty, raw)?.to_string())
            }
            _ => DbVal::Bytes(raw.to_vec()),
        };
        Ok(PgAny(val))
    }

    fn from_sql_null(_ty: &Type) -> Result<Self, Box<dyn StdError + Sync + Send>> {
        Ok(PgAny(DbVal::Null))
    }

    fn accepts(_ty: &Type) -> bool {
        true
    }
}

#[derive(Debug, Clone)]
pub enum SqlParam {
    Bool(bool),
    I32(i32),
    I64(i64),
    Text(String),
    Bytes(Vec<u8>),
}

impl SqlParam {
    #[allow(non_snake_case)]
    pub fn Str(s: impl Into<String>) -> Self {
        Self::Text(s.into())
    }
}

impl From<bool> for SqlParam {
    fn from(v: bool) -> Self {
        Self::Bool(v)
    }
}

impl From<i32> for SqlParam {
    fn from(v: i32) -> Self {
        Self::I32(v)
    }
}

impl From<i64> for SqlParam {
    fn from(v: i64) -> Self {
        Self::I64(v)
    }
}

impl From<u32> for SqlParam {
    fn from(v: u32) -> Self {
        Self::I64(i64::from(v))
    }
}

impl From<String> for SqlParam {
    fn from(v: String) -> Self {
        Self::Text(v)
    }
}

impl From<&str> for SqlParam {
    fn from(v: &str) -> Self {
        Self::Text(v.to_string())
    }
}

impl From<Vec<u8>> for SqlParam {
    fn from(v: Vec<u8>) -> Self {
        Self::Bytes(v)
    }
}

impl ToSql for SqlParam {
    fn to_sql(
        &self,
        ty: &Type,
        out: &mut BytesMut,
    ) -> Result<IsNull, Box<dyn StdError + Sync + Send>> {
        match (self, ty) {
            (SqlParam::I64(v), &Type::INT4) => (*v as i32).to_sql(ty, out),
            (SqlParam::I64(v), &Type::INT2) => (*v as i16).to_sql(ty, out),
            (SqlParam::I32(v), &Type::INT8) => i64::from(*v).to_sql(ty, out),
            (SqlParam::I32(v), &Type::INT2) => (*v as i16).to_sql(ty, out),
            (SqlParam::Text(s), &Type::INT8) => {
                let n = s.trim().parse::<i64>().unwrap_or(0);
                n.to_sql(ty, out)
            }
            (SqlParam::Text(s), &Type::INT4) => {
                let n = s.trim().parse::<i32>().unwrap_or(0);
                n.to_sql(ty, out)
            }
            (SqlParam::Bool(v), _) => v.to_sql(ty, out),
            (SqlParam::I32(v), _) => v.to_sql(ty, out),
            (SqlParam::I64(v), _) => v.to_sql(ty, out),
            (SqlParam::Text(v), _) => v.to_sql(ty, out),
            (SqlParam::Bytes(v), _) => v.to_sql(ty, out),
        }
    }

    fn accepts(ty: &Type) -> bool {
        <bool as ToSql>::accepts(ty)
            || <i16 as ToSql>::accepts(ty)
            || <i32 as ToSql>::accepts(ty)
            || <i64 as ToSql>::accepts(ty)
            || <String as ToSql>::accepts(ty)
            || <Vec<u8> as ToSql>::accepts(ty)
    }

    to_sql_checked!();
}

fn row_to_map(row: &Row) -> Result<RowMap, tokio_postgres::Error> {
    let cols = row.columns();
    let mut m = HashMap::with_capacity(cols.len());
    for (i, c) in cols.iter().enumerate() {
        let PgAny(val) = row.try_get(i)?;
        m.insert(c.name().to_string(), val);
    }
    Ok(m)
}

pub async fn query_maps(
    pool: &Pool,
    sql: &str,
    params: &[&(dyn ToSql + Sync)],
) -> Result<Vec<RowMap>, pb_db::DbError> {
    let client = pool.get().await?;
    let rows = client.query(sql, params).await?;
    let mut out = Vec::with_capacity(rows.len());
    for r in rows {
        out.push(row_to_map(&r)?);
    }
    Ok(out)
}

pub async fn query_one_map(
    pool: &Pool,
    sql: &str,
    params: &[&(dyn ToSql + Sync)],
) -> Result<Option<RowMap>, pb_db::DbError> {
    let client = pool.get().await?;
    let row = client.query_opt(sql, params).await?;
    match row {
        Some(r) => Ok(Some(row_to_map(&r)?)),
        None => Ok(None),
    }
}

pub fn col<'a>(row: &'a RowMap, name: &str) -> Option<&'a DbVal> {
    if let Some(v) = row.get(name) {
        return Some(v);
    }
    row.iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(name))
        .map(|(_, v)| v)
}

pub fn col_named<'a>(row: &'a RowMap, name: &str) -> DbVal {
    col(row, name).cloned().unwrap_or(DbVal::Null)
}

pub fn as_int(v: Option<&DbVal>) -> i32 {
    as_int64(v) as i32
}

pub fn as_u32(v: Option<&DbVal>) -> u32 {
    as_int64(v) as u32
}

pub fn as_int64(v: Option<&DbVal>) -> i64 {
    match v {
        None | Some(DbVal::Null) => 0,
        Some(DbVal::Bool(b)) => i64::from(*b),
        Some(DbVal::I16(n)) => i64::from(*n),
        Some(DbVal::I32(n)) => i64::from(*n),
        Some(DbVal::I64(n)) => *n,
        Some(DbVal::F32(f)) => *f as i64,
        Some(DbVal::F64(f)) => *f as i64,
        Some(DbVal::Str(s)) => {
            let trimmed = s.trim();
            if trimmed.is_empty() {
                return 0;
            }
            if let Ok(n) = trimmed.parse::<i64>() {
                return n;
            }
            if let Ok(f) = trimmed.parse::<f64>() {
                return f as i64;
            }
            0
        }
        Some(DbVal::Bytes(_)) => 0,
    }
}

pub fn as_uint64(v: Option<&DbVal>) -> u64 {
    match v {
        None | Some(DbVal::Null) => 0,
        Some(DbVal::I64(n)) => *n as u64,
        Some(DbVal::Str(s)) => {
            let trimmed = s.trim();
            if trimmed.is_empty() {
                return 0;
            }
            if trimmed.starts_with('-') {
                trimmed.parse::<i64>().map(|n| n as u64).unwrap_or(0)
            } else {
                trimmed.parse::<u64>().unwrap_or(0)
            }
        }
        other => as_int64(other) as u64,
    }
}

pub fn as_str(v: Option<&DbVal>) -> String {
    match v {
        None | Some(DbVal::Null) => String::new(),
        Some(DbVal::Str(s)) => s.clone(),
        Some(DbVal::Bytes(b)) => String::from_utf8_lossy(b).into_owned(),
        Some(DbVal::Bool(b)) => b.to_string(),
        Some(DbVal::I16(n)) => n.to_string(),
        Some(DbVal::I32(n)) => n.to_string(),
        Some(DbVal::I64(n)) => n.to_string(),
        Some(DbVal::F32(f)) => f.to_string(),
        Some(DbVal::F64(f)) => f.to_string(),
    }
}

pub fn as_bool(v: Option<&DbVal>) -> bool {
    match v {
        None | Some(DbVal::Null) => false,
        Some(DbVal::Bool(b)) => *b,
        Some(DbVal::I16(n)) => *n != 0,
        Some(DbVal::I32(n)) => *n != 0,
        Some(DbVal::I64(n)) => *n != 0,
        Some(DbVal::Str(s)) => {
            let t = s.trim();
            t.eq_ignore_ascii_case("true") || t == "1"
        }
        other => as_str(other).eq_ignore_ascii_case("true"),
    }
}

pub fn as_bytes(v: Option<&DbVal>) -> Vec<u8> {
    match v {
        Some(DbVal::Bytes(b)) => b.clone(),
        _ => Vec::new(),
    }
}

pub async fn update_db(
    pool: &Pool,
    table: &str,
    key_col: &str,
    key_val: SqlParam,
    cols: &[&str],
    vals: &[SqlParam],
) -> bool {
    if cols.is_empty() || cols.len() != vals.len() {
        return false;
    }
    let mut parts = Vec::with_capacity(cols.len());
    for (i, c) in cols.iter().enumerate() {
        parts.push(format!("{c}=${}", i + 1));
    }
    let sql = format!(
        "UPDATE {table} SET {} WHERE {key_col}=${}",
        parts.join(", "),
        vals.len() + 1
    );
    let mut refs: Vec<&(dyn ToSql + Sync)> = Vec::with_capacity(vals.len() + 1);
    for v in vals {
        refs.push(v);
    }
    refs.push(&key_val);

    let Ok(client) = pool.get().await else {
        warn!("[dao] UpdateDB {table}: pool error");
        return false;
    };
    if let Err(e) = client.execute(&sql, &refs).await {
        warn!("[dao] UpdateDB {table}: {e}");
        return false;
    }
    true
}

pub async fn update1(
    pool: &Pool,
    table: &str,
    col_name: &str,
    val: impl Into<SqlParam>,
    key_col: &str,
    key_val: impl Into<SqlParam>,
) -> bool {
    update_db(pool, table, key_col, key_val.into(), &[col_name], &[val.into()]).await
}

pub async fn add_money(pool: &Pool, a: &mut Account, gold: i32, cash: i32, tags: i32) -> bool {
    if gold == 0 && cash == 0 && tags == 0 {
        return true;
    }
    let Ok(client) = pool.get().await else {
        return false;
    };
    match client
        .query_opt(
            "UPDATE accounts SET gold = gold + $1::int, cash = cash + $2::int, tags = tags + $3::int
             WHERE player_id = $4 AND ($1::int >= 0 OR gold >= -$1::int) AND ($2::int >= 0 OR cash >= -$2::int) AND ($3::int >= 0 OR tags >= -$3::int)
             RETURNING gold, cash, tags",
            &[&gold, &cash, &tags, &a.player_id],
        )
        .await
    {
        Ok(Some(row)) => {
            a.gold = row.get(0);
            a.cash = row.get(1);
            a.tags = row.get(2);
            true
        }
        Ok(None) => {
            if let Ok(Some(r2)) = client
                .query_opt(
                    "SELECT gold, cash, tags FROM accounts WHERE player_id = $1",
                    &[&a.player_id],
                )
                .await
            {
                a.gold = r2.get(0);
                a.cash = r2.get(1);
                a.tags = r2.get(2);
            }
            false
        }
        Err(e) => {
            warn!("[dao] addMoney {} ({gold}/{cash}/{tags}): {e}", a.player_id);
            false
        }
    }
}

pub async fn delete_db(
    pool: &Pool,
    table: &str,
    col_name: &str,
    values: &[i64],
    col2: &str,
    val2: impl Into<SqlParam>,
) -> bool {
    if values.is_empty() {
        return true;
    }
    let sql = format!("DELETE FROM {table} WHERE {col_name} = ANY($1) AND {col2}=$2");
    let v2 = val2.into();
    let Ok(client) = pool.get().await else {
        return false;
    };
    if let Err(e) = client.execute(&sql, &[&values, &v2]).await {
        warn!("[dao] DeleteDB {table}: {e}");
        return false;
    }
    true
}

pub async fn try_exec(
    pool: &Pool,
    what: &str,
    sql: &str,
    params: &[&(dyn ToSql + Sync)],
) -> bool {
    let Ok(client) = pool.get().await else {
        warn!("[dao] {what}: pool unavailable");
        return false;
    };
    if let Err(e) = client.execute(sql, params).await {
        warn!("[dao] {what}: {e}");
        return false;
    }
    true
}

pub fn apply_account_row(a: &mut Account, x: &RowMap) {
    a.player_id = as_int64(x.get("player_id"));
    a.username = as_str(x.get("username"));
    a.password = as_str(x.get("password"));
    a.email = as_str(x.get("email"));
    a.age = as_int(x.get("age"));
    a.ip4_address = as_str(x.get("ip4_address"));
    a.mac_address = as_str(x.get("mac_address"));
    a.nickname = as_str(x.get("nickname"));
    a.nick_color = as_int(x.get("nick_color"));
    a.rank = as_int(x.get("rank"));
    a.exp = as_int(x.get("experience"));
    a.gold = as_int(x.get("gold"));
    a.cash = as_int(x.get("cash"));
    a.cafe_pc = as_int(x.get("pc_cafe"));
    a.access = as_int(x.get("access_level"));
    a.is_online = as_bool(x.get("online"));
    a.clan_id = as_int(x.get("clan_id"));
    a.clan_access = as_int(x.get("clan_access"));
    a.clan_date = as_u32(x.get("clan_date"));
    a.effects = as_uint64(x.get("coupon_effect"));
    a.status.set_data(as_u32(x.get("status")));
    a.last_rank_up_date = as_u32(x.get("last_rank_update"));
    a.ban_object_id = as_int64(x.get("ban_object_id"));
    a.ribbon = as_int(x.get("ribbon"));
    a.ensign = as_int(x.get("ensign"));
    a.medal = as_int(x.get("medal"));
    a.master_medal = as_int(x.get("master_medal"));
    a.tags = as_int(x.get("tags"));
    a.inventory_plus = as_int(x.get("inventory_plus"));
    a.country_flags = as_int(x.get("country_flags"));
    a.token = as_str(x.get("token"));
}

pub async fn get_account_db(
    pool: &Pool,
    by: &str,
    val: SqlParam,
    search_flag: i32,
    auth_side: bool,
    now: DateTime<Utc>,
) -> Result<Option<Account>, pb_db::DbError> {
    match by {
        "player_id" => {
            if matches!(val, SqlParam::I64(0) | SqlParam::I32(0)) {
                return Ok(None);
            }
        }
        "token" | "nickname" => {
            if matches!(&val, SqlParam::Text(s) if s.is_empty()) {
                return Ok(None);
            }
        }
        _ => {
            return Err(pb_db::DbError::Message(format!(
                "invalid lookup column: {by}"
            )));
        }
    }
    let sql = format!("SELECT * FROM accounts WHERE {by}=$1 LIMIT 1");
    let Some(x) = query_one_map(pool, &sql, &[&val]).await? else {
        return Ok(None);
    };
    let mut a = Account::new(now);
    a.auth_side = auth_side;
    a.player_id = as_int64(x.get("player_id"));
    get_account_infos(pool, &mut a, search_flag).await?;
    apply_account_row(&mut a, &x);
    Ok(Some(a))
}

pub async fn load_account(
    pool: &Pool,
    player_id: i64,
    search_flag: i32,
    auth_side: bool,
    now: DateTime<Utc>,
) -> Result<Option<Account>, pb_db::DbError> {
    let Some(mut acc) =
        get_account_db(pool, "player_id", SqlParam::I64(player_id), search_flag, auth_side, now)
            .await?
    else {
        return Ok(None);
    };
    if let Ok(items) = get_player_inventory_items(pool, acc.player_id).await {
        acc.inventory.items.extend(items);
    }
    if acc.clan_id > 0 {
        acc.clan = get_clan_db(pool, acc.clan_id).await;
    }
    Ok(Some(acc))
}

pub async fn create_player(
    pool: &Pool,
    player_id: i64,
    nickname: &str,
) -> Result<bool, pb_db::DbError> {
    if player_id <= 0 || nickname.trim().is_empty() {
        return Ok(false);
    }
    let client = pool.get().await?;
    let updated = client
        .execute(
            "UPDATE accounts SET nickname=$1 WHERE player_id=$2",
            &[&nickname, &player_id],
        )
        .await?;
    if updated == 0 {
        return Ok(false);
    }
    let mut acc = Account::new(Utc::now());
    acc.player_id = player_id;
    let _ = get_account_infos(pool, &mut acc, 0x1fff).await;
    let _ = create_player_missions_db(pool, player_id).await;
    Ok(true)
}

pub async fn get_account_infos(
    pool: &Pool,
    a: &mut Account,
    load_type: i32,
) -> Result<(), pb_db::DbError> {
    if !(load_type > 0 || a.player_id > 0) {
        return Ok(());
    }
    if load_type & 1 != 0 {
        load_player_equipments(pool, a).await;
    }
    if load_type & 2 != 0 {
        load_player_characters(pool, a).await;
    }
    if load_type & 4 != 0 {
        load_player_statistic(pool, a).await;
    }
    if load_type & 8 != 0 {
        load_player_titles(pool, a).await;
    }
    if load_type & 16 != 0 {
        load_player_bonus(pool, a).await;
    }
    if load_type & 32 != 0 || load_type & 256 != 0 {
        load_player_friend(pool, a).await;
    }
    if load_type & 64 != 0 {
        load_player_event(pool, a).await;
    }
    if load_type & 128 != 0 {
        load_player_config(pool, a).await;
    }
    if load_type & 512 != 0 {
        load_player_quickstarts(pool, a).await;
    }
    if load_type & 1024 != 0 {
        load_player_report(pool, a).await;
    }
    if load_type & 2048 != 0 {
        load_player_battlepass(pool, a).await;
    }
    if (load_type & 4096) != 4096 {
        load_player_competitive(pool, a).await;
    }
    Ok(())
}

async fn get_or_create(
    pool: &Pool,
    table: &str,
    owner: i64,
    what: &str,
    insert_sql: Option<&str>,
) -> Option<RowMap> {
    let sql = format!("SELECT * FROM {table} WHERE owner_id=$1");
    let x = match query_one_map(pool, &sql, &[&owner]).await {
        Ok(x) => x,
        Err(e) => {
            warn!("[dao] SELECT {table}: {e}");
            return None;
        }
    };
    if x.is_some() {
        return x;
    }
    let ins = insert_sql
        .map(str::to_string)
        .unwrap_or_else(|| format!("INSERT INTO {table}(owner_id) VALUES($1)"));
    let create_label = format!("Create {table}");
    if !try_exec(pool, &create_label, &ins, &[&owner]).await {
        warn!("[dao] There was an error when creating {what}!");
    }
    None
}

pub async fn load_player_equipments(pool: &Pool, a: &mut Account) {
    let Some(x) = get_or_create(pool, "player_equipments", a.player_id, "Player Equipment", None).await else {
        return;
    };
    let mut e = PlayerEquipment {
        weapon_primary: as_int(x.get("weapon_primary")),
        weapon_secondary: as_int(x.get("weapon_secondary")),
        weapon_melee: as_int(x.get("weapon_melee")),
        weapon_explosive: as_int(x.get("weapon_explosive")),
        weapon_special: as_int(x.get("weapon_special")),
        chara_red_id: as_int(x.get("chara_red_side")),
        chara_blue_id: as_int(x.get("chara_blue_side")),
        dino_item: as_int(x.get("dino_item_chara")),
        part_head: as_int(x.get("part_head")),
        part_face: as_int(x.get("part_face")),
        part_jacket: as_int(x.get("part_jacket")),
        part_pocket: as_int(x.get("part_pocket")),
        part_glove: as_int(x.get("part_glove")),
        part_belt: as_int(x.get("part_belt")),
        part_holster: as_int(x.get("part_holster")),
        part_skin: as_int(x.get("part_skin")),
        beret_item: as_int(x.get("beret_item_part")),
        accessory_id: as_int(x.get("accesory_id")),
        spray_id: as_int(x.get("spray_id")),
        name_card_id: as_int(x.get("namecard_id")),
        emoticons: [0; 6],
    };
    for i in 0..6 {
        e.emoticons[i] = as_int(x.get(&format!("emoticon_{i}")));
    }
    a.equipment = e;
}

pub async fn update_player_equipments(pool: &Pool, owner: i64, e: &PlayerEquipment) -> bool {
    let cols = [
        "weapon_primary",
        "weapon_secondary",
        "weapon_melee",
        "weapon_explosive",
        "weapon_special",
        "chara_red_side",
        "chara_blue_side",
        "part_head",
        "part_face",
        "part_jacket",
        "part_pocket",
        "part_glove",
        "part_belt",
        "part_holster",
        "part_skin",
        "beret_item_part",
        "dino_item_chara",
        "accesory_id",
        "spray_id",
        "namecard_id",
    ];
    let vals = [
        SqlParam::I32(e.weapon_primary),
        SqlParam::I32(e.weapon_secondary),
        SqlParam::I32(e.weapon_melee),
        SqlParam::I32(e.weapon_explosive),
        SqlParam::I32(e.weapon_special),
        SqlParam::I32(e.chara_red_id),
        SqlParam::I32(e.chara_blue_id),
        SqlParam::I32(e.part_head),
        SqlParam::I32(e.part_face),
        SqlParam::I32(e.part_jacket),
        SqlParam::I32(e.part_pocket),
        SqlParam::I32(e.part_glove),
        SqlParam::I32(e.part_belt),
        SqlParam::I32(e.part_holster),
        SqlParam::I32(e.part_skin),
        SqlParam::I32(e.beret_item),
        SqlParam::I32(e.dino_item),
        SqlParam::I32(e.accessory_id),
        SqlParam::I32(e.spray_id),
        SqlParam::I32(e.name_card_id),
    ];
    update_db(
        pool,
        "player_equipments",
        "owner_id",
        SqlParam::I64(owner),
        &cols,
        &vals,
    )
    .await
}

pub async fn load_player_characters(pool: &Pool, a: &mut Account) {
    let Ok(rows) = query_maps(
        pool,
        "SELECT * FROM player_characters WHERE owner_id=$1 ORDER BY slot ASC",
        &[&a.player_id],
    )
    .await
    else {
        return;
    };
    if rows.is_empty() {
        return;
    }
    let mut chars = Vec::with_capacity(rows.len());
    for x in rows {
        chars.push(CharacterModel {
            object_id: as_int64(x.get("object_id")),
            id: as_int(x.get("id")),
            slot: as_int(x.get("slot")),
            name: as_str(x.get("name")),
            create_date: as_u32(x.get("create_date")),
            play_time: as_u32(x.get("playtime")),
        });
    }
    a.character.characters = chars;
}

pub fn stat_table(k: StatKind) -> &'static str {
    match k {
        StatKind::Basic => "player_stat_basics",
        StatKind::Season => "player_stat_seasons",
        StatKind::Clan => "player_stat_clans",
        StatKind::Daily => "player_stat_dailies",
        StatKind::Weapon => "player_stat_weapons",
        StatKind::Acemode => "player_stat_acemodes",
        StatKind::Battlecup => "player_stat_battlecups",
        StatKind::Mercenary => "player_stat_mercenaries",
    }
}

pub fn stat_cols(k: StatKind) -> &'static [(&'static str, &'static str)] {
    match k {
        StatKind::Basic | StatKind::Season => &[
            ("matches", "matches"),
            ("matchWins", "match_wins"),
            ("matchLoses", "match_loses"),
            ("matchDraws", "match_draws"),
            ("killsCount", "kills_count"),
            ("deathsCount", "deaths_count"),
            ("headshotsCount", "headshots_count"),
            ("assistsCount", "assists_count"),
            ("escapesCount", "escapes_count"),
            ("mvpCount", "mvp_count"),
            ("totalMatchesCount", "total_matches"),
            ("totalKillsCount", "total_kills"),
        ],
        StatKind::Clan => &[
            ("matches", "clan_matches"),
            ("matchWins", "clan_match_wins"),
            ("matchLoses", "clan_match_loses"),
        ],
        StatKind::Daily => &[
            ("matches", "matches"),
            ("matchWins", "match_wins"),
            ("matchLoses", "match_loses"),
            ("matchDraws", "match_draws"),
            ("killsCount", "kills_count"),
            ("deathsCount", "deaths_count"),
            ("headshotsCount", "headshots_count"),
            ("expGained", "exp_gained"),
            ("pointGained", "point_gained"),
            ("playtime", "playtime"),
        ],
        StatKind::Weapon => &[
            ("assaultKills", "assault_rifle_kills"),
            ("assaultDeaths", "assault_rifle_deaths"),
            ("smgKills", "sub_machine_gun_kills"),
            ("smgDeaths", "sub_machine_gun_deaths"),
            ("sniperKills", "sniper_rifle_kills"),
            ("sniperDeaths", "sniper_rifle_deaths"),
            ("machinegunKills", "machine_gun_kills"),
            ("machinegunDeaths", "machine_gun_deaths"),
            ("shotgunKills", "shot_gun_kills"),
            ("shotgunDeaths", "shot_gun_deaths"),
        ],
        StatKind::Acemode => &[
            ("matches", "matches"),
            ("matchWins", "match_wins"),
            ("matchLoses", "match_loses"),
            ("kills", "kills_count"),
            ("deaths", "deaths_count"),
            ("headshots", "headshots_count"),
            ("assists", "assists_count"),
            ("escapes", "escapes_count"),
            ("winstreaks", "winstreaks_count"),
        ],
        StatKind::Battlecup => &[
            ("matches", "matches"),
            ("matchWins", "match_wins"),
            ("matchLoses", "match_loses"),
            ("killsCount", "kills_count"),
            ("deathsCount", "deaths_count"),
            ("headshotsCount", "headshots_count"),
            ("assistsCount", "assists_count"),
            ("escapesCount", "escapes_count"),
        ],
        StatKind::Mercenary => &[
            ("matches", "matches"),
            ("matchWins", "match_wins"),
            ("matchLoses", "match_loses"),
            ("dropsCount", "drops_count"),
            ("killsCount", "kills_count"),
            ("deathsCount", "deaths_count"),
            ("headshotsCount", "headshots_count"),
            ("assistsCount", "assists_count"),
        ],
    }
}

pub fn stat_column(k: StatKind, field: &str) -> &'static str {
    stat_cols(k)
        .iter()
        .find(|(f, _)| *f == field)
        .map(|(_, c)| *c)
        .unwrap_or("")
}

pub async fn load_player_statistic(pool: &Pool, a: &mut Account) {
    for k in StatKind::ALL {
        let table = stat_table(k);
        let what = format!("Player {} Statistic", k.as_str());
        let Some(x) = get_or_create(pool, table, a.player_id, &what, None).await else {
            continue;
        };
        let mut s = crate::models::new_stat(k);
        for &(field, col_name) in stat_cols(k) {
            s.insert(field.to_string(), as_int(x.get(col_name)));
        }
        if k == StatKind::Daily {
            s.insert("playtime".to_string(), as_u32(x.get("playtime")) as i32);
        }
        a.statistic.set_by_kind(k, s);
    }
}

pub async fn save_account_stats(pool: &Pool, a: &Account) -> bool {
    let mut ok = true;
    ok &= update_db(
        pool,
        "accounts",
        "player_id",
        SqlParam::I64(a.player_id),
        &["rank", "experience", "gold", "cash", "last_rank_update"],
        &[
            SqlParam::I32(a.rank),
            SqlParam::I32(a.exp),
            SqlParam::I32(a.gold),
            SqlParam::I32(a.cash),
            SqlParam::I64(i64::from(a.last_rank_up_date)),
        ],
    )
    .await;

    for k in StatKind::ALL {
        let stat = a.statistic.by_kind(k);
        if stat.is_empty() {
            continue;
        }
        let table = stat_table(k);
        let mapping = stat_cols(k);
        let mut cols = Vec::with_capacity(mapping.len());
        let mut vals = Vec::with_capacity(mapping.len());
        for &(field, col_name) in mapping {
            if let Some(&v) = stat.get(field) {
                cols.push(col_name);
                if k == StatKind::Daily && field == "playtime" {
                    vals.push(SqlParam::I64(i64::from(v as u32)));
                } else {
                    vals.push(SqlParam::I32(v));
                }
            }
        }
        if !cols.is_empty() {
            ok &= update_db(
                pool,
                table,
                "owner_id",
                SqlParam::I64(a.player_id),
                &cols,
                &vals,
            )
            .await;
        }
    }
    ok
}

pub async fn load_player_titles(pool: &Pool, a: &mut Account) {
    let Some(x) = get_or_create(pool, "player_titles", a.player_id, "Player Title", None).await else {
        return;
    };
    a.title = PlayerTitles {
        equiped1: as_int(x.get("equip_slot1")),
        equiped2: as_int(x.get("equip_slot2")),
        equiped3: as_int(x.get("equip_slot3")),
        flags: as_uint64(x.get("flags")),
        slots: as_int(x.get("slots")),
    };
}

pub async fn update_player_titles(pool: &Pool, owner: i64, t: &PlayerTitles) -> bool {
    update_db(
        pool,
        "player_titles",
        "owner_id",
        SqlParam::I64(owner),
        &["equip_slot1", "equip_slot2", "equip_slot3", "flags", "slots"],
        &[
            SqlParam::I32(t.equiped1),
            SqlParam::I32(t.equiped2),
            SqlParam::I32(t.equiped3),
            SqlParam::I64(t.flags as i64),
            SqlParam::I32(t.slots),
        ],
    )
    .await
}

pub async fn load_player_bonus(pool: &Pool, a: &mut Account) {
    let Some(x) = get_or_create(pool, "player_bonus", a.player_id, "Player Bonus", None).await else {
        return;
    };
    a.bonus = PlayerBonus {
        bonuses: as_int(x.get("bonuses")),
        crosshair_color: as_int(x.get("crosshair_color")),
        free_pass: as_int(x.get("free_pass")),
        fake_rank: as_int(x.get("fake_rank")),
        fake_nick: as_str(x.get("fake_nick")),
        muzzle_color: as_int(x.get("muzzle_color")),
        nick_border_color: as_int(x.get("nick_border_color")),
    };
}

pub async fn load_player_friend(pool: &Pool, a: &mut Account) {
    let Ok(rows) = query_maps(
        pool,
        "SELECT * FROM player_friends WHERE owner_id=$1 ORDER BY id",
        &[&a.player_id],
    )
    .await
    else {
        return;
    };
    if rows.is_empty() {
        return;
    }
    let mut out = Vec::with_capacity(rows.len());
    for x in rows {
        out.push(FriendModel {
            player_id: as_int64(x.get("id")),
            object_id: as_int64(x.get("object_id")),
            state: as_int(x.get("state")),
            removed: as_bool(x.get("removed")),
        });
    }
    a.friends = out;
}

pub async fn upsert_player_friend(
    pool: &Pool,
    owner: i64,
    friend_id: i64,
    state: i32,
    removed: bool,
) -> bool {
    try_exec(
        pool,
        "UpsertPlayerFriend",
        "INSERT INTO player_friends(owner_id, id, state, removed) VALUES($1, $2, $3, $4)
         ON CONFLICT (owner_id, id) DO UPDATE SET state=EXCLUDED.state, removed=EXCLUDED.removed",
        &[&owner, &friend_id, &state, &removed],
    )
    .await
}

pub async fn delete_player_friend(pool: &Pool, owner: i64, friend_id: i64) -> bool {
    try_exec(
        pool,
        "DeletePlayerFriend",
        "DELETE FROM player_friends WHERE owner_id=$1 AND id=$2",
        &[&owner, &friend_id],
    )
    .await
}

pub async fn load_player_event(pool: &Pool, a: &mut Account) {
    let x = match query_one_map(
        pool,
        "SELECT owner_id, last_visit_check_day, last_visit_seq_type, last_visit_date, last_xmas_date, last_playtime_date, last_playtime_value,
                last_playtime_finish, last_login_date, last_quest_date, last_quest_finish, current_playtime_event_id, playtime_completed_levels,
                last_visit_reward_day FROM player_events WHERE owner_id = $1",
        &[&a.player_id],
    )
    .await
    {
        Ok(r) => r,
        Err(e) => {
            warn!("[dao] LoadPlayerEvent: {e}");
            return;
        }
    };
    let Some(x) = x else {
        if !try_exec(
            pool,
            "CreatePlayerEventDB",
            "INSERT INTO player_events (owner_id) VALUES ($1)",
            &[&a.player_id],
        )
        .await
        {
            warn!("[dao] There was an error when creating Player Event!");
        }
        return;
    };
    a.event = PlayerEvent {
        last_visit_check_day: as_int(x.get("last_visit_check_day")),
        last_visit_seq_type: as_int(x.get("last_visit_seq_type")),
        last_visit_date: as_u32(x.get("last_visit_date")),
        last_xmas_date: as_u32(x.get("last_xmas_date")),
        last_playtime_date: as_u32(x.get("last_playtime_date")),
        last_playtime_value: as_int(x.get("last_playtime_value")),
        last_playtime_finish: as_int(x.get("last_playtime_finish")),
        last_login_date: as_u32(x.get("last_login_date")),
        last_quest_date: as_u32(x.get("last_quest_date")),
        last_quest_finish: as_int(x.get("last_quest_finish")),
        current_playtime_event_id: as_int(x.get("current_playtime_event_id")),
        playtime_completed_levels: as_str(x.get("playtime_completed_levels")),
        last_visit_reward_day: as_int(x.get("last_visit_reward_day")),
    };
}

pub async fn load_player_config(pool: &Pool, a: &mut Account) {
    let Some(x) = get_or_create(pool, "player_configs", a.player_id, "Player Config", None).await else {
        return;
    };
    let mut c = PlayerConfig {
        config: as_int(x.get("configs")),
        show_blood: as_int(x.get("show_blood")),
        crosshair: as_int(x.get("crosshair")),
        hand_position: as_int(x.get("hand_pos")),
        audio_sfx: as_int(x.get("audio_sfx")),
        audio_bgm: as_int(x.get("audio_bgm")),
        audio_enable: as_int(x.get("audio_enable")),
        sensitivity: as_int(x.get("sensitivity")),
        point_of_view: as_int(x.get("pov_size")),
        invert_mouse: as_int(x.get("invert_mouse")),
        enable_invite_msg: as_int(x.get("enable_invite")),
        enable_whisper_msg: as_int(x.get("enable_whisper")),
        macro_flags: as_int(x.get("macro_enable")),
        macro1: as_str(x.get("macro1")),
        macro2: as_str(x.get("macro2")),
        macro3: as_str(x.get("macro3")),
        macro4: as_str(x.get("macro4")),
        macro5: as_str(x.get("macro5")),
        nations: as_int(x.get("nations")),
        keyboard_keys: [0u8; 240],
    };
    let keys = as_bytes(x.get("keyboard_keys"));
    if !keys.is_empty() {
        let take = keys.len().min(c.keyboard_keys.len());
        c.keyboard_keys[..take].copy_from_slice(&keys[..take]);
    }
    a.config = c;
}

pub async fn update_player_config(pool: &Pool, owner: i64, c: &PlayerConfig) -> bool {
    update_db(
        pool,
        "player_configs",
        "owner_id",
        SqlParam::I64(owner),
        &[
            "configs",
            "show_blood",
            "crosshair",
            "hand_pos",
            "audio_sfx",
            "audio_bgm",
            "audio_enable",
            "sensitivity",
            "pov_size",
            "invert_mouse",
            "enable_invite",
            "enable_whisper",
            "macro_enable",
            "macro1",
            "macro2",
            "macro3",
            "macro4",
            "macro5",
            "nations",
            "keyboard_keys",
        ],
        &[
            SqlParam::I32(c.config),
            SqlParam::I32(c.show_blood),
            SqlParam::I32(c.crosshair),
            SqlParam::I32(c.hand_position),
            SqlParam::I32(c.audio_sfx),
            SqlParam::I32(c.audio_bgm),
            SqlParam::I32(c.audio_enable),
            SqlParam::I32(c.sensitivity),
            SqlParam::I32(c.point_of_view),
            SqlParam::I32(c.invert_mouse),
            SqlParam::I32(c.enable_invite_msg),
            SqlParam::I32(c.enable_whisper_msg),
            SqlParam::I32(c.macro_flags),
            SqlParam::Text(c.macro1.clone()),
            SqlParam::Text(c.macro2.clone()),
            SqlParam::Text(c.macro3.clone()),
            SqlParam::Text(c.macro4.clone()),
            SqlParam::Text(c.macro5.clone()),
            SqlParam::I32(c.nations),
            SqlParam::Bytes(c.keyboard_keys.to_vec()),
        ],
    )
    .await
}

pub async fn load_player_quickstarts(pool: &Pool, a: &mut Account) {
    let Some(x) = get_or_create(pool, "player_quickstarts", a.player_id, "Player Quickstarts", None).await else {
        return;
    };
    let mut q = Vec::with_capacity(3);
    for i in 0..3 {
        q.push(QuickstartModel {
            map_id: as_int(x.get(&format!("list{i}_map_id"))) & 0xff,
            rule: as_int(x.get(&format!("list{i}_map_rule"))) & 0xff,
            stage_options: as_int(x.get(&format!("list{i}_map_stage"))) & 0xff,
            match_type: as_int(x.get(&format!("list{i}_map_type"))) & 0xff,
        });
    }
    a.quickjoins = q;
}

pub async fn load_player_report(pool: &Pool, a: &mut Account) {
    let Some(x) = get_or_create(pool, "player_reports", a.player_id, "Player Report", None).await else {
        return;
    };
    a.report = PlayerReport {
        ticket_count: as_int(x.get("ticket_count")),
        reported_count: as_int(x.get("reported_count")),
    };
}

pub async fn consume_report_ticket(pool: &Pool, reporter_id: i64, remaining: i32) -> bool {
    try_exec(
        pool,
        "ConsumeReportTicket",
        "UPDATE player_reports SET ticket_count=$1 WHERE owner_id=$2",
        &[&remaining, &reporter_id],
    )
    .await
}

pub async fn increment_reported_count(pool: &Pool, target_id: i64) -> bool {
    try_exec(
        pool,
        "IncrementReportedCount",
        "UPDATE player_reports SET reported_count = reported_count + 1 WHERE owner_id=$1",
        &[&target_id],
    )
    .await
}

pub async fn load_player_battlepass(pool: &Pool, a: &mut Account) {
    let Some(x) = get_or_create(
        pool,
        "player_battlepass",
        a.player_id,
        "Player Battlepass",
        Some("INSERT INTO player_battlepass VALUES($1)"),
    )
    .await
    else {
        return;
    };
    a.battlepass = PlayerBattlepass {
        battlepass_id: as_int(x.get("battlepass_id")),
        battlepass_premium_level: as_int(x.get("battlepass_premium_levels")),
        battlepass_normal_level: as_int(x.get("battlepass_normal_levels")),
        have_premium: as_bool(x.get("battlepass_premium")),
        earned_points: as_int(x.get("earned_points")),
        daily_points: as_int(x.get("points")),
        last_record: as_u32(x.get("last_record")),
    };
}

pub async fn load_player_competitive(pool: &Pool, a: &mut Account) {
    let Some(x) = get_or_create(
        pool,
        "player_competitive",
        a.player_id,
        "Player Competitive",
        Some("INSERT INTO player_competitive VALUES($1)"),
    )
    .await
    else {
        return;
    };
    a.competitive = PlayerCompetitive {
        level: as_int(x.get("level")),
        points: as_int(x.get("points")),
    };
}

pub async fn get_player_inventory_items(
    pool: &Pool,
    owner: i64,
) -> Result<Vec<ItemsModel>, pb_db::DbError> {
    if owner == 0 {
        return Ok(Vec::new());
    }
    let rows = query_maps(
        pool,
        "SELECT * FROM player_items WHERE owner_id=$1 ORDER BY object_id ASC",
        &[&owner],
    )
    .await?;
    let mut out = Vec::with_capacity(rows.len());
    for x in rows {
        let mut it = ItemsModel::new(
            as_int(x.get("id")),
            as_str(x.get("name")),
            as_int(x.get("equip")),
            as_u32(x.get("count")),
        );
        it.object_id = as_int64(x.get("object_id"));
        out.push(it);
    }
    Ok(out)
}

pub async fn create_player_character(
    pool: &Pool,
    c: &mut CharacterModel,
    owner: i64,
) -> bool {
    if owner == 0 {
        return false;
    }
    let Ok(client) = pool.get().await else {
        return false;
    };
    let create_date = i64::from(c.create_date);
    let play_time = i64::from(c.play_time);
    match client
        .query_one(
            "INSERT INTO player_characters(owner_id, id, slot, name, create_date, playtime) VALUES($1, $2, $3, $4, $5, $6) RETURNING object_id",
            &[&owner, &c.id, &c.slot, &c.name, &create_date, &play_time],
        )
        .await
    {
        Ok(row) => {
            c.object_id = row.get(0);
            true
        }
        Err(e) => {
            warn!("[dao] CreatePlayerCharacter: {e}");
            false
        }
    }
}

pub async fn update_player_character(pool: &Pool, slot: i32, object_id: i64, owner: i64) -> bool {
    try_exec(
        pool,
        "UpdatePlayerCharacter",
        "UPDATE player_characters SET slot=$1 WHERE object_id=$2 AND owner_id=$3",
        &[&slot, &object_id, &owner],
    )
    .await
}

pub async fn delete_player_character(pool: &Pool, object_id: i64, owner: i64) -> bool {
    try_exec(
        pool,
        "DeletePlayerCharacter",
        "DELETE FROM player_characters WHERE object_id=$1 AND owner_id=$2",
        &[&object_id, &owner],
    )
    .await
}

pub async fn get_player_missions_db(pool: &Pool, owner: i64) -> Option<PlayerMissions> {
    if owner == 0 {
        return None;
    }
    let head = query_one_map(
        pool,
        "SELECT current_mission FROM player_missions WHERE owner_id=$1",
        &[&owner],
    )
    .await
    .ok()
    .flatten()?;

    let mut m = PlayerMissions {
        actual_mission: as_int(head.get("current_mission")).max(0) as usize,
        selected_card: false,
        slots: [
            MissionSlot::default(),
            MissionSlot::default(),
            MissionSlot::default(),
            MissionSlot::default(),
        ],
    };

    if let Ok(rows) = query_maps(
        pool,
        "SELECT slot, card_set_id, current_card, progress FROM player_mission_slots WHERE owner_id=$1",
        &[&owner],
    )
    .await
    {
        for x in rows {
            let slot = as_int(x.get("slot"));
            if slot < 0 || (slot as usize) >= MISSION_SLOTS {
                continue;
            }
            let t = m.at_mut(slot as usize);
            t.card_set_id = as_int(x.get("card_set_id"));
            t.current_card = as_int(x.get("current_card"));
            let prog = as_bytes(x.get("progress"));
            if !prog.is_empty() {
                let take = prog.len().min(t.progress.len());
                t.progress[..take].copy_from_slice(&prog[..take]);
            }
        }
    }
    if m.current().is_empty() {
        m.actual_mission = m.first_owned_slot();
    }
    Some(m)
}

pub async fn update_player_mission_slot_progress(
    pool: &Pool,
    owner: i64,
    slot: i32,
    progress: &[u8],
    current_card: i32,
    card_set_id: i32,
) -> bool {
    let slot_i16 = slot as i16;
    let prog_vec = progress.to_vec();
    try_exec(
        pool,
        "UpdatePlayerMissionSlotProgress",
        "INSERT INTO player_mission_slots(owner_id, slot, card_set_id, current_card, progress) VALUES($3, $4, $5, $2, $1)
         ON CONFLICT (owner_id, slot) DO UPDATE SET progress=EXCLUDED.progress, current_card=EXCLUDED.current_card, card_set_id=EXCLUDED.card_set_id",
        &[&prog_vec, &current_card, &owner, &slot_i16, &card_set_id],
    )
    .await
}

pub async fn create_player_missions_db(pool: &Pool, owner: i64) -> bool {
    try_exec(
        pool,
        "CreatePlayerMissionsDB",
        "INSERT INTO player_missions(owner_id) VALUES($1)",
        &[&owner],
    )
    .await
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct VIPInfo {
    pub address: String,
    pub benefit: String,
    pub expirate: u32,
}

pub async fn get_player_vip(pool: &Pool, owner: i64) -> Option<VIPInfo> {
    if owner <= 0 {
        return None;
    }
    let x = query_one_map(pool, "SELECT * FROM player_vip WHERE owner_id=$1", &[&owner])
        .await
        .ok()
        .flatten()?;
    Some(VIPInfo {
        address: as_str(x.get("registered_ip")),
        benefit: as_str(x.get("last_benefit")),
        expirate: as_u32(x.get("expirate")),
    })
}

pub async fn upsert_player_vip(
    pool: &Pool,
    owner: i64,
    benefit: &str,
    mut expirate: u32,
) -> bool {
    if owner <= 0 {
        return false;
    }
    if expirate == 0 {
        expirate = PERMANENT_VIP_EXPIRATE;
    }
    let exp64 = i64::from(expirate);
    try_exec(
        pool,
        "UpsertPlayerVIP",
        "INSERT INTO player_vip (owner_id, registered_ip, last_benefit, expirate)
         VALUES ($1, '', $2, $3)
         ON CONFLICT (owner_id) DO UPDATE
            SET last_benefit = CASE WHEN EXCLUDED.last_benefit <> '' THEN EXCLUDED.last_benefit ELSE player_vip.last_benefit END,
                expirate = GREATEST(player_vip.expirate, EXCLUDED.expirate)",
        &[&owner, &benefit, &exp64],
    )
    .await
}

pub async fn delete_player_vip(pool: &Pool, owner: i64) -> bool {
    if owner <= 0 {
        return false;
    }
    try_exec(
        pool,
        "DeletePlayerVIP",
        "DELETE FROM player_vip WHERE owner_id=$1",
        &[&owner],
    )
    .await
}

pub async fn update_player_bonus(pool: &Pool, owner: i64, bonuses: i32, free_pass: i32) -> bool {
    try_exec(
        pool,
        "UpdatePlayerBonus",
        "UPDATE player_bonus SET bonuses=$1, free_pass=$2 WHERE owner_id=$3",
        &[&bonuses, &free_pass, &owner],
    )
    .await
}

pub async fn get_clan_players(pool: &Pool, clan_id: i32) -> i32 {
    if clan_id == 0 {
        return 0;
    }
    let Ok(Some(x)) = query_one_map(
        pool,
        "SELECT COUNT(*) AS n FROM accounts WHERE clan_id=$1",
        &[&clan_id],
    )
    .await
    else {
        return 0;
    };
    as_int(x.get("n"))
}

pub async fn get_clan_db(pool: &Pool, clan_id: i32) -> ClanModel {
    if clan_id <= 0 {
        return ClanModel::default();
    }
    let Ok(Some(x)) = query_one_map(
        pool,
        "SELECT * FROM system_clan WHERE id=$1",
        &[&clan_id],
    )
    .await
    else {
        return ClanModel::default();
    };
    let cid = as_int(x.get("id"));
    if cid == 0 {
        return ClanModel::default();
    }
    let n = get_clan_players(pool, cid).await;
    let unit = match n {
        250.. => 7,
        200.. => 6,
        150.. => 5,
        100.. => 4,
        50.. => 3,
        30.. => 2,
        10.. => 1,
        _ => 0,
    };
    ClanModel {
        id: cid,
        rank: as_int(x.get("rank")) & 0xff,
        exp: as_int(x.get("exp")),
        name: as_str(x.get("name")),
        owner_id: as_int64(x.get("owner_id")),
        logo: as_u32(x.get("logo")),
        name_color: as_int(x.get("name_color")) & 0xff,
        effect: as_int(x.get("effects")) & 0xff,
        unit,
    }
}

pub async fn load_player_messages(
    pool: &Pool,
    owner_id: i64,
    now_num: i64,
) -> Result<Vec<PlayerMessage>, pb_db::DbError> {
    let client = pool.get().await?;
    let _ = client
        .execute(
            "DELETE FROM player_messages WHERE owner_id=$1 AND expire_date <= $2",
            &[&owner_id, &now_num],
        )
        .await;
    let rows = query_maps(
        pool,
        "SELECT * FROM player_messages WHERE owner_id=$1 ORDER BY object_id ASC",
        &[&owner_id],
    )
    .await?;
    let mut out = Vec::with_capacity(rows.len());
    for x in rows {
        out.push(PlayerMessage {
            object_id: as_int64(x.get("object_id")),
            owner_id: as_int64(x.get("owner_id")),
            sender_id: as_int64(x.get("sender_id")),
            sender_name: as_str(x.get("sender_name")),
            clan_id: as_int(x.get("clan_id")),
            clan_note: as_int(x.get("clan_note")),
            text: as_str(x.get("text")),
            msg_type: as_int(x.get("type")),
            state: as_int(x.get("state")),
            expire_date: as_int64(x.get("expire_date")),
        });
    }
    Ok(out)
}

pub async fn count_player_messages(pool: &Pool, owner_id: i64) -> i32 {
    query_one_map(
        pool,
        "SELECT COUNT(*) AS n FROM player_messages WHERE owner_id=$1",
        &[&owner_id],
    )
    .await
    .ok()
    .flatten()
    .map(|x| as_int(x.get("n")))
    .unwrap_or(0)
}

pub async fn create_player_message(pool: &Pool, msg: &PlayerMessage) -> Result<i64, pb_db::DbError> {
    let client = pool.get().await?;
    let row = client
        .query_one(
            "INSERT INTO player_messages(owner_id, sender_id, sender_name, clan_id, clan_note, text, type, state, expire_date)
             VALUES($1, $2, $3, $4, $5, $6, $7, $8, $9)
             RETURNING object_id",
            &[
                &msg.owner_id,
                &msg.sender_id,
                &msg.sender_name,
                &msg.clan_id,
                &msg.clan_note,
                &msg.text,
                &msg.msg_type,
                &msg.state,
                &msg.expire_date,
            ],
        )
        .await?;
    Ok(row.get(0))
}

pub async fn mark_messages_read(pool: &Pool, owner_id: i64, ids: &[i64], expire: i64) -> bool {
    if ids.is_empty() {
        return true;
    }
    try_exec(
        pool,
        "MarkMessagesRead",
        "UPDATE player_messages SET expire_date=$1, state=0 WHERE object_id = ANY($2) AND owner_id=$3",
        &[&expire, &ids, &owner_id],
    )
    .await
}

pub async fn delete_player_messages(pool: &Pool, owner_id: i64, ids: &[i64]) -> bool {
    delete_db(pool, "player_messages", "object_id", ids, "owner_id", owner_id).await
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RankingEntry {
    pub player_id: i64,
    pub nickname: String,
    pub rank: i32,
    pub exp: i32,
    pub clan_id: i32,
}

pub async fn top_player_rankings(pool: &Pool, limit: i64) -> Result<Vec<RankingEntry>, pb_db::DbError> {
    let lim = limit.clamp(1, 500);
    let rows = query_maps(
        pool,
        "SELECT player_id, COALESCE(nickname,'') AS nickname, COALESCE(rank,0) AS rank,
                COALESCE(experience,0) AS experience, COALESCE(clan_id,0) AS clan_id
           FROM accounts
          WHERE access_level >= 0 AND nickname <> ''
          ORDER BY experience DESC, player_id ASC
          LIMIT $1",
        &[&lim],
    )
    .await?;
    let mut out = Vec::with_capacity(rows.len());
    for x in rows {
        out.push(RankingEntry {
            player_id: as_int64(x.get("player_id")),
            nickname: as_str(x.get("nickname")),
            rank: as_int(x.get("rank")),
            exp: as_int(x.get("experience")),
            clan_id: as_int(x.get("clan_id")),
        });
    }
    Ok(out)
}
