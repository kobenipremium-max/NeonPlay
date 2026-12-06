package core

import (
	"fmt"
	"math"
	"sort"
	"strconv"
	"strings"
)

func (c *Core) screenHit(room *RoomModel, player *PlayerModel, pk *packetModel, hit hitDataInfo, propBreak, singleHit bool) bool {
	if c.noEffectObject(room, hit.hitIndex, int(hit.objectID)) {
		return true
	}
	w := c.loadoutWeapon(room, player, int(hit.weaponID), pk)
	if w == nil {
		return false
	}
	resolved := *w
	st, ok := c.statsOf(resolved)
	raw := int(hit.hitIndex >> 21)
	if c.Cfg.AntiScript {
		if !ok {
			return c.reject(room, pk, "stats", fmt.Sprintf("The Item Statistic was not found. Please add: %d to config!", hit.weaponID), true)
		}
		var blast float64
		if propBreak && c.data.PropBlast != nil {
			blast = c.data.PropBlast[room.MapID]
		}
		if _, valid := c.validateHitDataOpts(raw, hit, st, resolved, blast, singleHit); !valid {
			part := int((hit.hitIndex >> 11) & 63)
			return c.reject(room, pk, "damage", fmt.Sprintf("hit %d part %d with %d on %d", raw, part, hit.weaponID, hit.objectID), true)
		}
	}
	victim := fmt.Sprintf("u%d", hit.objectID)
	if int(hit.hitIndex&3) == objTypeObject {
		victim = fmt.Sprintf("o%d", hit.objectID)
	}
	return c.underFireRate(room, player, pk, resolved, st, ok, victim)
}

func (c *Core) screenGrenadeHit(room *RoomModel, player *PlayerModel, pk *packetModel, hit grenadeHitInfo) (int, bool) {
	w := c.loadoutWeapon(room, player, int(hit.weaponID), pk)
	if w == nil {
		return 0, false
	}
	resolved := *w
	v, ok := c.validateGrenadeHit(int(hit.hitInfo>>21), hit, resolved)
	if !ok {
		c.reject(room, pk, "damage", fmt.Sprintf("grenade hit %d with %d", hit.hitInfo>>21, hit.weaponID), true)
		return 0, false
	}
	victim := fmt.Sprintf("u%d", hit.objectID)
	if int(hit.hitInfo&3) == objTypeObject {
		victim = fmt.Sprintf("o%d", hit.objectID)
	}
	st, hasSt := c.statsOf(resolved)
	if !c.underFireRate(room, player, pk, resolved, st, hasSt, victim) {
		return 0, false
	}
	return v, true
}

func (c *Core) validateHitData(raw int, hit hitDataInfo, st ItemStat, w int, blast float64) (int, bool) {
	return c.validateHitDataOpts(raw, hit, st, w, blast, false)
}

func (c *Core) validateHitDataOpts(raw int, hit hitDataInfo, st ItemStat, w int, blast float64, singleHit bool) (int, bool) {
	cls := itemClassified(IDStatics(w, 2))
	d := dist3(vecOf(hit.startBullet), vecOf(hit.endBullet))
	if cls == 3 || d <= st.Range {
		if cls == 3 && d > st.Range {
			return 0, false
		}
		part := int((hit.hitIndex >> 11) & 63)
		ht := int(hit.hitIndex & 3)
		if ht == objTypeUserObject {
			part &= 31 // web helmet-drop flag in the high bit
		}
		if part != hitPartHEAD || ht == objTypeObject {
			num2 := st.Damage
			if cls != 3 {
				num2 = st.Damage + float64(int(st.Damage*30)/100)
			}
			dmgMax := st.DamageMax
			if dmgMax == 0 {
				dmgMax = st.Damage
			}
			partRate := partRateMax
			if ht == objTypeUserObject && (hit.hitIndex>>17)&7 == hitTypeWebFinalDamage {
				partRate = webPartRateMax
			}
			honest := float64(int(dmgMax*partRate*(1+damageUpMax) + 0.5))
			capVal := math.Max(num2, math.Max(honest, blast))
			if singleHit && st.Hits >= 6 && cls == 1 {
				// Coalesced single-ray shotgun shot (e.g. bots firing M1887 106005).
				capVal = math.Max(capVal, math.Floor(st.Damage*3.6))
			}
			if float64(raw) > capVal {
				return 0, false
			}
		} else if raw > headDamageMax {
			return 0, false
		}
		return raw, true
	}
	return 0, false
}

func (c *Core) validateGrenadeHit(raw int, hit grenadeHitInfo, w int) (int, bool) {
	if !c.Cfg.AntiScript {
		return raw * 2, true
	}
	st, ok := c.statsOf(w)
	if !ok {
		c.log(fmt.Sprintf("The Item Statistic was not found. Please add: %d to config!", hit.weaponID))
		return 0, false
	}
	if itemClassified(IDStatics(w, 2)) == 4 {
		if dist3(vecOf(hit.firePos), vecOf(hit.hitPos)) > st.Range || float64(raw) > st.Damage {
			return 0, false
		}
	}
	return raw * 2, true
}

func (c *Core) noEffectObject(room *RoomModel, hitIndex uint32, objectID int) bool {
	if int(hitIndex&3) != objTypeObject {
		return false
	}
	oi := room.GetObject(objectID)
	return oi == nil || oi.Model == nil
}

func (c *Core) groupOf(id int) int {
	if c.data.WeaponGroup != nil {
		if g, ok := c.data.WeaponGroup[id]; ok {
			return g
		}
	}
	return id
}

func (c *Core) statsOf(id int) (ItemStat, bool) {
	if c.data.ItemStats == nil {
		return fallbackWeaponStat(id)
	}
	if s, ok := c.data.ItemStats[id]; ok {
		return s, true
	}
	if s, ok := c.data.ItemStats[c.groupOf(id)]; ok {
		return s, true
	}
	return fallbackWeaponStat(id)
}

// fallbackWeaponStat provides safe per-class ceilings for post-2017 / Box / Event weapons
// absent from legacy matchData.json so owned shop/redeem weapons never false-reject shots.
func fallbackWeaponStat(id int) (ItemStat, bool) {
	if id < 100000 || id > 599999 {
		return ItemStat{}, false
	}
	cls := (id / 1000) % 100
	switch cls {
	case 3: // Assault Rifle
		return ItemStat{Damage: 38, DamageMax: 42, Range: 180, FireDelay: 0.068, Hits: 1}, true
	case 4: // Single SMG
		return ItemStat{Damage: 30, DamageMax: 32, Range: 100, FireDelay: 0.055, Hits: 2}, true
	case 18: // Dual SMG
		return ItemStat{Damage: 26, DamageMax: 28, Range: 100, FireDelay: 0.055, Hits: 2}, true
	case 5: // Sniper Rifle
		return ItemStat{Damage: 145, DamageMax: 200, Range: 250, FireDelay: 0.20, Hits: 1}, true
	case 6: // Shotgun
		return ItemStat{Damage: 30, DamageMax: 34, Range: 70, FireDelay: 0.22, Hits: 9, Multi: true}, true
	case 10: // Machine Gun
		return ItemStat{Damage: 38, DamageMax: 42, Range: 160, FireDelay: 0.075, Hits: 1}, true
	case 2, 14: // Handgun / Dual Handgun
		return ItemStat{Damage: 65, DamageMax: 75, Range: 90, FireDelay: 0.065, Hits: 2}, true
	case 1, 15, 23: // Knife / Dual Knife / Knuckle
		return ItemStat{Damage: 120, DamageMax: 140, Range: 5.0, FireDelay: 0.25, Hits: 2}, true
	case 7: // Throwing Grenade
		return ItemStat{Damage: 140, DamageMax: 160, Range: 35, FireDelay: 0.5, Hits: 1}, true
	case 8, 27, 28: // Smoke / WP Smoke / MedKit
		return ItemStat{Damage: 50, DamageMax: 60, Range: 35, FireDelay: 0.5, Hits: 1}, true
	default:
		return ItemStat{}, false
	}
}

func (c *Core) addToLoadout(lo map[int]struct{}, id int) {
	if id <= 0 {
		return
	}
	lo[id] = struct{}{}
	if st, ok := c.statsOf(id); ok && st.Alt > 0 {
		lo[st.Alt] = struct{}{}
	}
}

func (c *Core) hasLoadoutWeapon(player *PlayerModel, id int) *int {
	if player == nil {
		return &id
	}
	lo := player.Loadout
	if !c.Cfg.CheckLoadout || lo == nil {
		return &id
	}
	if _, ok := lo[id]; ok {
		return &id
	}
	g := c.groupOf(id)
	for w := range lo {
		if c.groupOf(w) == g {
			res := w
			return &res
		}
	}
	return nil
}

func (c *Core) loadoutWeapon(room *RoomModel, player *PlayerModel, id int, pk *packetModel) *int {
	if res := c.hasLoadoutWeapon(player, id); res != nil {
		return res
	}
	lo := player.Loadout
	ids := make([]int, 0, len(lo))
	for w := range lo {
		ids = append(ids, w)
	}
	sort.Ints(ids)
	parts := make([]string, len(ids))
	for i, w := range ids {
		parts[i] = strconv.Itoa(w)
	}
	c.reject(room, pk, "loadout", fmt.Sprintf("weapon %d is not in slot %d's loadout [%s]", id, player.Slot, strings.Join(parts, ", ")), true)
	return nil
}

func (c *Core) underFireRate(room *RoomModel, player *PlayerModel, pk *packetModel, w int, st ItemStat, hasSt bool, victim string) bool {
	if !c.Cfg.FireRateCap || !hasSt {
		return true
	}
	hits := st.Hits
	if hits <= 0 {
		hits = 1
	}
	delay := math.Max(fireDelayMin, st.FireDelay-fireSpeedTitleMax)
	limit := int(math.Floor((float64(hits)*(float64(fireWindowMs)/1000.0)/delay)*(1+fireRateSlack))) + hits
	extra := ""
	if st.Multi || (len(victim) > 0 && victim[0] == 'o') {
		extra = ":" + victim
	}
	key := fmt.Sprintf("%d:%d:%d%s", room.UniqueRoomID, player.Slot, c.groupOf(w), extra)
	now := pk.receiveDate
	prev := c.fireLog[key]
	recent := prev[:0]
	for _, t := range prev {
		if now-t < fireWindowMs {
			recent = append(recent, t)
		}
	}
	if len(recent) >= limit {
		c.fireLog[key] = recent
		rk := fmt.Sprintf("%d:%d", room.UniqueRoomID, player.Slot)
		rPrev := c.rateStrikes[rk]
		rList := rPrev[:0]
		for _, t := range rPrev {
			if now-t < 5000 {
				rList = append(rList, t)
			}
		}
		rList = append(rList, now)
		c.rateStrikes[rk] = rList
		hard := len(rList) >= 3
		c.reject(room, pk, "rate", fmt.Sprintf("slot %d over %d hits / %d ms with %d", player.Slot, limit, fireWindowMs, w), hard)
		return false
	}
	recent = append(recent, now)
	c.fireLog[key] = recent
	if len(c.fireLog) > 4096 {
		for k, v := range c.fireLog {
			if len(v) == 0 || now-v[len(v)-1] >= fireWindowMs {
				delete(c.fireLog, k)
			}
		}
	}
	return true
}

func (c *Core) checkMoveSpeed(room *RoomModel, player *PlayerModel, pk *packetModel, newPos Half3) {
	if !c.Cfg.AntiScript || room == nil || player == nil || pk == nil || player.Dead || player.IsGM {
		return
	}
	now := pk.receiveDate
	if now <= 0 {
		now = c.now()
	}
	if now < player.RespawnGraceUntil || player.LastPosAt <= 0 {
		player.LastPos = newPos
		player.LastPosAt = now
		return
	}
	dtMs := now - player.LastPosAt
	if dtMs < 150 {
		return
	}
	prevV := vecOf(player.LastPos)
	nextV := vecOf(newPos)
	dx := float64(nextV[0] - prevV[0])
	dz := float64(nextV[2] - prevV[2])
	distXZ := math.Sqrt(dx*dx + dz*dz)
	speed := distXZ / (float64(dtMs) / 1000.0)
	player.LastPos = newPos
	player.LastPosAt = now
	if distXZ > 4.0 && speed > 18.5 {
		sk := fmt.Sprintf("%d:%d", room.UniqueRoomID, player.Slot)
		prev := c.speedStrikes[sk]
		list := prev[:0]
		for _, t := range prev {
			if now-t < 10000 {
				list = append(list, t)
			}
		}
		list = append(list, now)
		c.speedStrikes[sk] = list
		if len(list) >= 4 {
			delete(c.speedStrikes, sk)
			c.reject(room, pk, "speed", fmt.Sprintf("slot %d speed %.1f m/s (dist %.1f m)", player.Slot, speed, distXZ), true)
		}
	}
}

func (c *Core) reject(room *RoomModel, pk *packetModel, kind, detail string, hard bool) bool {
	c.Stats.Rejected++
	now := pk.receiveDate
	wk := fmt.Sprintf("%d:%s", pk.slot, kind)
	w := c.warned[wk]
	if w == nil || now-w.at >= warnEveryMs {
		extra := ""
		if w != nil && w.n > 0 {
			extra = fmt.Sprintf(" (+%d more since the last line)", w.n)
		}
		c.warned[wk] = &warnEntry{at: now, n: 0}
		line := fmt.Sprintf("[anti-cheat] slot %d: %s%s", pk.slot, detail, extra)
		if c.out != nil {
			c.out.Warn(line)
		}
	} else {
		w.n++
	}
	var actor *PlayerModel
	if room != nil {
		actor = room.GetPlayer(int(pk.slot))
	}
	isGM := actor != nil && actor.IsGM
	isProxiedBot := actor != nil && actor.Client != pk.peer && c.hostPeer != nil && c.hostPeer(room, pk.peer)
	if !hard || c.Cfg.StrikeLimit <= 0 || isGM || isProxiedBot {
		return false
	}
	if _, already := room.Kicked[int(pk.slot)]; already {
		return false
	}
	sk := fmt.Sprintf("%d:%d", room.UniqueRoomID, pk.slot)
	prev := c.strikes[sk]
	list := prev[:0]
	for _, t := range prev {
		if now-t < strikeWindowMs {
			list = append(list, t)
		}
	}
	list = append(list, now)
	c.strikes[sk] = list
	if len(list) >= c.Cfg.StrikeLimit {
		room.Kicked[int(pk.slot)] = struct{}{}
		delete(c.strikes, sk)
		why := fmt.Sprintf("%d anti-cheat strikes in %d s (last: %s)", len(list), strikeWindowMs/1000, kind)
		c.log(fmt.Sprintf("slot %d dropped: %s", pk.slot, why))
		if c.out != nil {
			c.out.Kick(pk.peer, why)
		}
	}
	return false
}
