-- PB Neon Xmas Special: Glacier Series Weapons
-- Safe & idempotent: adds the 8 Glacier Series shop items as Limited/New & Hot offers.

BEGIN;

INSERT INTO system_shop (
  item_id, item_name, item_consume, "Item_count_list",
  price_cash_list, price_gold_list, title_requi, shop_tag,
  item_visible, discount_percent, sale_type
) VALUES
  (105991, 'Kar98k TSR Glacier',         2, '86400,259200,604800,2592000', '1500,3200,6500,19000', '0,0,0,0', 0, 1, true, 0, 2),
  (103913, 'Pindad SS3 Silence Glacier', 2, '86400,259200,604800,2592000', '1500,3200,6500,19000', '0,0,0,0', 0, 1, true, 0, 2),
  (104744, 'T77 Glacier (Dual Mode)',    2, '86400,259200,604800,2592000', '1600,3400,6800,20000', '0,0,0,0', 0, 1, true, 0, 2),
  (103914, 'AUG A3 Glacier',             2, '86400,259200,604800,2592000', '1400,3000,6000,17500', '0,0,0,0', 0, 1, true, 0, 2),
  (104120, 'P90 Silence Glacier',        2, '86400,259200,604800,2592000', '1400,3000,6000,17500', '0,0,0,0', 0, 1, true, 0, 2),
  (105992, 'Tactilite T2 Glacier',       2, '86400,259200,604800,2592000', '1500,3200,6500,19000', '0,0,0,0', 0, 1, true, 0, 2),
  (301991, 'Butterfly Knife Glacier',    2, '86400,259200,604800,2592000', '1100,2400,5000,14500', '0,0,0,0', 0, 1, true, 0, 2),
  (106991, 'M1887 Glacier',              2, '86400,259200,604800,2592000', '1300,2800,5800,16800', '0,0,0,0', 0, 1, true, 0, 2)
ON CONFLICT (item_id) DO UPDATE SET
  item_name        = EXCLUDED.item_name,
  item_consume     = EXCLUDED.item_consume,
  "Item_count_list" = EXCLUDED."Item_count_list",
  price_cash_list  = EXCLUDED.price_cash_list,
  price_gold_list  = EXCLUDED.price_gold_list,
  shop_tag         = EXCLUDED.shop_tag,
  item_visible     = EXCLUDED.item_visible,
  sale_type        = EXCLUDED.sale_type;

COMMIT;
