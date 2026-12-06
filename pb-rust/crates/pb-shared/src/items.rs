use serde::{Deserialize, Serialize};

pub const ITEM_CAT_NONE: i32 = 0;
pub const ITEM_CAT_WEAPON: i32 = 1;
pub const ITEM_CAT_CHARACTER: i32 = 2;
pub const ITEM_CAT_COUPON: i32 = 3;
pub const ITEM_CAT_NEW_ITEM: i32 = 4;
pub const ITEM_CAT_EMOTICON: i32 = 5;

pub const ITEM_EQUIP_DURABLE: i32 = 1;
pub const ITEM_EQUIP_TEMPORARY: i32 = 2;
pub const ITEM_EQUIP_PERMANENT: i32 = 3;
pub const ITEM_EQUIP_CAFE_PC: i32 = 4;

/// Implements `ComDiv.GetIdStatics(Id, Type)`.
pub fn get_id_statics(id: i32, typ: i32) -> i32 {
    match typ {
        1 => id / 100_000,
        2 => (id % 100_000) / 1_000,
        3 => id % 1_000,
        4 => (id % 10_000_000) / 100_000,
        5 => id / 1_000,
        _ => 0,
    }
}

/// Implements `ComDiv.GetItemCategory`.
pub fn get_item_category(item_id: i32) -> i32 {
    let s1 = get_id_statics(item_id, 1);
    let s4 = get_id_statics(item_id, 4);
    if (1..=5).contains(&s1) {
        return ITEM_CAT_WEAPON;
    }
    if (6..=14).contains(&s1) || s1 == 27 || (7..=14).contains(&s4) {
        return ITEM_CAT_CHARACTER;
    }
    if (16..=20).contains(&s1)
        || s1 == 22
        || s1 == 26
        || (28..=29).contains(&s1)
        || (36..=40).contains(&s1)
        || s1 == 42
        || s1 == 91
        || s1 == 92
        || s1 == 99
    {
        return ITEM_CAT_COUPON;
    }
    if s1 == 15 || (30..=35).contains(&s1) {
        return ITEM_CAT_NEW_ITEM;
    }
    if s1 == 41 {
        return ITEM_CAT_EMOTICON;
    }
    ITEM_CAT_NONE
}

/// Returns `(item_id & 0x00ff_ffff) | 0x4000_0000`.
pub fn gen_stock_id(item_id: i32) -> u32 {
    ((item_id as u32) & 0x00ff_ffff) | 0x4000_0000
}

/// Implements `ComDiv.ValidateStockId`.
pub fn validate_stock_id(item_id: i32) -> u32 {
    let s4 = get_id_statics(item_id, 4);
    if (7..=14).contains(&s4) {
        gen_stock_id(s4)
    } else {
        gen_stock_id(item_id)
    }
}

/// Checks if `object_id` is within `[0x4000_0000, 0x40ff_ffff]`.
pub fn is_stock_id(object_id: i64) -> bool {
    (0x4000_0000..=0x40ff_ffff).contains(&object_id)
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct ItemsModel {
    pub id: i32,
    pub name: String,
    pub category: i32,
    pub equip: i32,
    pub object_id: i64,
    pub count: u32,
}

impl ItemsModel {
    pub fn new(id: i32, name: impl Into<String>, equip: i32, count: u32) -> Self {
        let mut m = Self {
            id: 0,
            name: name.into(),
            category: ITEM_CAT_NONE,
            equip,
            object_id: 0,
            count,
        };
        if id != 0 {
            m.set_item_id(id);
        }
        m
    }

    pub fn set_item_id(&mut self, id: i32) {
        self.id = id;
        self.category = get_item_category(id);
    }
}
