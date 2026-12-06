-- Hide unported / basic-fallback weapon skins from system_shop
-- Safe & idempotent: hides only items whose 3D GLB model shares a byte-identical basic texture or points to a basic/wrong weapon model.

BEGIN;

UPDATE system_shop
SET item_visible = false
WHERE item_id IN (
  -- Fake/duplicate-texture skins (GLB diffuse texture SHA-256 matches basic/base model)
  103187, 103234, 103235,
  106050, 106006, 106009, 106016, 106024,
  106008, 106014,
  105124,
  202056,
  301078,
  103145,
  103029, 103031, 103034,
  105009, 105042,
  104183, 118051,
  110002,
  104014, 104041, 104067,
  104022, 104037,
  213002, 213004,
  104020, 104042, 104074,
  105010, 105040,
  105077,
  -- Unported skin aliases sharing a basic/different weapon model
  103860, 103894, 103952, 103953,
  103237, 103239,
  104221, 118067,
  106054, 106057,
  202069,
  103051,
  103028,
  110009,
  407025
);

COMMIT;
