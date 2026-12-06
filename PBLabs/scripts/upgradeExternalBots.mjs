import { randomInt } from "node:crypto";
import { readFile, writeFile } from "node:fs/promises";
import { join } from "node:path";

const [source, output] = process.argv.slice(2);
if (!source || !output) throw new Error("Pass the managed account file and staging directory");
const accounts = JSON.parse(await readFile(source, "utf8"));
const profiles = Object.entries(accounts);
if (profiles.length !== 100) throw new Error("Expected exactly 100 managed accounts");

const squads = { Volt: "VOLT", Vanta: "ONYX", Komet: "RIFT", Awan: "NOVA", Badai: "FANG" };
const primaries = [103063, 103147, 103148, 103251, 103279, 103226, 118065, 104227, 105118, 105123, 106005];
const red = [601005, 601007, 601024, 601038, 601068, 601032];
const blue = [602009, 602008, 602011, 602034, 602039, 602067, 602035];
const masks = [700197, 700168, 700167, 700154, 700153, 700152, 700180, 700206, 700122, 700128];
const berets = [2700008, 2700012, 2700001, 2700024, 2700020, 2700021];
const rows = [];
for (const [i, [username, account]] of profiles.entries()) {
  const name = /^([A-Z][a-z]+)(Volt|Vanta|Komet|Awan|Badai)_AI$/.exec(username);
  if (!name || !account.token) throw new Error("Unexpected managed account");
  const nickname = `${squads[name[2]]}_${name[1]}`;
  const gear = {
    primary: primaries[i % primaries.length], secondary: 214004, melee: 301017, grenade: 407007, special: 508004,
    red: red[i % red.length], blue: blue[i % blue.length], head: masks[i % masks.length], beret: berets[i % berets.length],
  };
  const rank = randomInt(25, 47);
  Object.assign(account, { nickname, gear, skill: i % 5 === 0 ? 0.8 : 0.9 });
  rows.push(`('${username}', '${nickname}', ${rank}, ${Object.values(gear).join(", ")})`);
}
const sql = `BEGIN;
CREATE TEMP TABLE bot_profile(username text, nickname text, rank int, primary_item int, secondary_item int, melee int, grenade int, special int, red int, blue int, head int, beret int);
INSERT INTO bot_profile VALUES
${rows.join(",\n")};
CREATE TEMP TABLE managed AS
SELECT a.player_id, p.*
FROM accounts a JOIN bot_profile p USING(username)
JOIN account_api_credentials c USING(username)
WHERE a.access_level = 0 AND a.email = a.username || '@webclient.local';
DO $$ BEGIN
  IF (SELECT count(*) FROM managed) <> 100 THEN RAISE EXCEPTION 'Bot account scope mismatch'; END IF;
  IF EXISTS (SELECT 1 FROM accounts a JOIN managed m ON a.nickname=m.nickname AND a.player_id<>m.player_id) THEN
    RAISE EXCEPTION 'Bot nickname collides with another account';
  END IF;
END $$;
SELECT jsonb_build_object(
  'accounts', (SELECT jsonb_agg(jsonb_build_object('player_id',a.player_id,'nickname',a.nickname,'rank',a.rank,'experience',a.experience,'gold',a.gold,'cash',a.cash)) FROM accounts a JOIN managed m USING(player_id)),
  'gear', (SELECT jsonb_agg(to_jsonb(e)) FROM player_equipments e JOIN managed m ON m.player_id=e.owner_id),
  'items', (SELECT jsonb_agg(to_jsonb(i)) FROM player_items i JOIN managed m ON m.player_id=i.owner_id),
  'characters', (SELECT jsonb_agg(to_jsonb(c)) FROM player_characters c JOIN managed m ON m.player_id=c.owner_id));
UPDATE accounts a SET nickname=m.nickname, rank=m.rank, experience=r.on_all_exp, gold=5000000, cash=5000000
FROM managed m JOIN system_player_ranks r ON r.id=m.rank WHERE a.player_id=m.player_id;
INSERT INTO player_equipments(owner_id,weapon_primary,weapon_secondary,weapon_melee,weapon_explosive,weapon_special,chara_red_side,chara_blue_side,part_head,beret_item_part)
SELECT player_id,primary_item,secondary_item,melee,grenade,special,red,blue,head,beret FROM managed
ON CONFLICT(owner_id) DO UPDATE SET weapon_primary=excluded.weapon_primary, weapon_secondary=excluded.weapon_secondary,
  weapon_melee=excluded.weapon_melee, weapon_explosive=excluded.weapon_explosive, weapon_special=excluded.weapon_special,
  chara_red_side=excluded.chara_red_side, chara_blue_side=excluded.chara_blue_side,
  part_head=excluded.part_head, beret_item_part=excluded.beret_item_part;
INSERT INTO player_items(owner_id,id,name,count,equip)
SELECT m.player_id, item.id, 'Pro loadout', 31536000, 1
FROM managed m CROSS JOIN LATERAL unnest(ARRAY[m.primary_item,m.secondary_item,m.melee,m.grenade,m.special,m.head,m.beret,m.red,m.blue]) AS item(id)
WHERE NOT EXISTS (SELECT 1 FROM player_items i WHERE i.owner_id=m.player_id AND i.id=item.id AND i.count>0);
INSERT INTO player_characters(owner_id,id,slot,name,create_date)
SELECT m.player_id, pick.id, COALESCE((SELECT max(c.slot) FROM player_characters c WHERE c.owner_id=m.player_id AND c.slot<255),-1) + pick.slot_add,
  'Pro character', (extract(epoch from now()))::bigint
FROM managed m CROSS JOIN LATERAL (VALUES(m.red,1),(m.blue,2)) AS pick(id,slot_add)
WHERE NOT EXISTS (SELECT 1 FROM player_characters c WHERE c.owner_id=m.player_id AND c.id=pick.id);
COMMIT;
`;
await writeFile(join(output, "upgrade.sql"), sql, { mode: 0o600 });
await writeFile(join(output, "accounts.next.json"), JSON.stringify(accounts), { mode: 0o600 });
