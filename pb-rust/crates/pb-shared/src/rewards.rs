pub const MATCH_EXP_MULTIPLIER: i32 = 25;
pub const MATCH_GOLD_MULTIPLIER: i32 = 25;
pub const ITEM_PRICE_MULTIPLIER: i32 = 1;

/// Keeps zero and the shop's unsellable-price sentinel (`1`) intact.
pub fn item_price(price: i32) -> i32 {
    if price <= 1 {
        price
    } else {
        price * ITEM_PRICE_MULTIPLIER
    }
}
