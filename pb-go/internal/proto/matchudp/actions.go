package matchudp

import "math"

// UdpGameEvent bitflags in wire order.
const (
	EvActionState          uint32 = 0x00000100
	EvAnimation            uint32 = 0x00000002
	EvPosRotation          uint32 = 0x08000000
	EvSoundPosRotation     uint32 = 0x00800000
	EvUseObject            uint32 = 0x00000004
	EvActionForObjectSync  uint32 = 0x00000010
	EvRadioChat            uint32 = 0x00000020
	EvWeaponSync           uint32 = 0x04000000
	EvWeaponRecoil         uint32 = 0x00000080
	EvHpSync               uint32 = 0x00000008
	EvSuicide              uint32 = 0x00100000
	EvMissionData          uint32 = 0x00000800
	EvRetriveDataForClient uint32 = 0x00001000
	EvSeizeDataForClient   uint32 = 0x00008000
	EvDropWeapon           uint32 = 0x00400000
	EvGetWeaponForClient   uint32 = 0x01000000
	EvFireData             uint32 = 0x02000000
	EvCharaFireNHitData    uint32 = 0x00000400
	EvHitData              uint32 = 0x00020000
	EvGrenadeHit           uint32 = 0x10000000
	EvGetWeaponForHost     uint32 = 0x00000200
	EvFireDataOnObject     uint32 = 0x40000000
	EvFireNHitDataOnObject uint32 = 0x00002000
	EvBattleRoyalItem      uint32 = 0x00000040
	EvDirectPickUp         uint32 = 0x00004000
)

const (
	SubUser                   uint8 = 0
	SubGrenade                uint8 = 1
	SubDroppedWeapon          uint8 = 2
	SubObjectStatic           uint8 = 3
	SubObjectMove             uint8 = 4
	SubObjectAnim             uint8 = 6
	SubStageInfoChara         uint8 = 8
	SubStageInfoObjectStatic  uint8 = 9
	SubStageInfoObjectAnim    uint8 = 12
	SubStageInfoObjectControl uint8 = 13
)

func AngleToU16(a float64) uint16 {
	twoPi := 2.0 * math.Pi
	norm := math.Mod(math.Mod(a, twoPi)+twoPi, twoPi)
	return uint16(math.Round((norm / twoPi) * 65535.0))
}

func U16ToAngle(v uint16) float64 {
	return (float64(v) / 65535.0) * 2.0 * math.Pi
}

type ActionState struct {
	Action     uint16
	Value      uint8
	WeaponFlag uint8
}

type PosRot struct {
	X, Y, Z    float32
	Yaw, Pitch float64
	Area       uint16
}

type FireInfo struct {
	Effect   uint8
	Part     uint8
	Index    uint16
	WeaponID uint32
	X, Y, Z  float32
}

type HitInfo struct {
	Start      [3]float32
	End        [3]float32
	VictimSlot uint16
	Damage     uint32
	Part       uint32
	ObjectType uint32
	WeaponID   uint32
}

type WeaponDropInfo struct {
	Ammo       uint16
	Extra      uint16
	Reserve    uint16
	Flags      uint8
	WeaponID   uint32
	Accessory  uint8
	Extensions uint8
}

type RadioInfo struct {
	ID   uint8
	Area uint8
}

type DeathEvent struct {
	KillerSlot uint8
	DeathType  uint8
	HitPart    uint8
}

type GrenadeSyncInfo struct {
	State      uint8
	Owner      uint8
	WeaponID   uint32
	Accessory  uint8
	Extensions uint8
	Pos        [3]float32
	Vel        [3]float32
	BoomInfo   uint16
}

type DroppedWeaponInfo struct {
	Pos      [3]float32
	Ammo     uint16
	Extra    uint16
	Reserve  uint16
	Resting  bool
	Flags    uint8
	WeaponID uint32
	Owner    uint8
}

type ActionOut struct {
	ActionState *ActionState
	PosRot      *PosRot
	HP          *uint16
	Weapon      *struct {
		WeaponID   uint32
		Accessory  uint8
		Extensions uint8
	}
	Fire   *FireInfo
	Hits   []HitInfo
	Radio  *RadioInfo
	Drop   *WeaponDropInfo
	Pickup *WeaponDropInfo
}

type ActionIn struct {
	Slot        uint16
	Sub         uint8
	Flags       uint32
	ActionState *ActionState
	PosRot      *PosRot
	SoundTime   *float32
	WeaponID    *uint32
	HP          *uint16
	Fire        *FireInfo
	Hits        []HitInfo
	Death       *DeathEvent
	Radio       *RadioInfo
	Drop        *WeaponDropInfo
	Pickup      *WeaponDropInfo
	Grenade     *GrenadeSyncInfo
	Dropped     *DroppedWeaponInfo
}

func MakeHitIndex(victimSlot, damage, part, objectType uint32) uint32 {
	if objectType == 0 {
		objectType = 1
	}
	return ((damage & 0x7ff) << 21) | ((part & 63) << 11) | ((victimSlot & 0x1ff) << 2) | (objectType & 3)
}

func EncodeUserAction(slot uint16, a ActionOut) []byte {
	body := NewWriter(64)
	var flags uint32
	if a.ActionState != nil {
		flags |= EvActionState
		body.WriteH(a.ActionState.Action).WriteC(a.ActionState.Value).WriteC(a.ActionState.WeaponFlag)
	}
	if a.PosRot != nil {
		flags |= EvPosRotation
		p := a.PosRot
		body.WriteH(AngleToU16(p.Yaw)).WriteH(AngleToU16(p.Pitch)).WriteH(p.Area).
			WriteH(ToHalf(p.Z)).WriteH(ToHalf(p.X)).WriteH(ToHalf(p.Y))
	}
	if a.Radio != nil {
		flags |= EvRadioChat
		body.WriteC(a.Radio.ID).WriteC(a.Radio.Area)
	}
	if a.Weapon != nil && a.Drop == nil && a.Pickup == nil {
		flags |= EvWeaponSync
		body.WriteD(a.Weapon.WeaponID).WriteC(a.Weapon.Accessory).WriteC(a.Weapon.Extensions)
	}
	if a.HP != nil {
		flags |= EvHpSync
		body.WriteH(*a.HP)
	}
	if a.Drop != nil {
		flags |= EvDropWeapon
		writeDropInfo(body, *a.Drop)
	}
	if a.Pickup != nil {
		flags |= EvGetWeaponForClient
		writeDropInfo(body, *a.Pickup)
	}
	if a.Fire != nil {
		flags |= EvFireData
		f := a.Fire
		body.WriteC(f.Effect).WriteC(f.Part).WriteH(f.Index).WriteD(f.WeaponID).WriteC(0).WriteC(0).
			WriteH(ToHalf(f.X)).WriteH(ToHalf(f.Y)).WriteH(ToHalf(f.Z))
	}
	if len(a.Hits) > 0 {
		flags |= EvHitData
		body.WriteC(uint8(len(a.Hits)))
		for _, h := range a.Hits {
			body.WriteT(h.Start[0]).WriteT(h.Start[1]).WriteT(h.Start[2])
			body.WriteT(h.End[0]).WriteT(h.End[1]).WriteT(h.End[2])
			body.WriteT(h.End[0]).WriteT(h.End[1]).WriteT(h.End[2])
			ot := h.ObjectType
			if ot == 0 {
				ot = 1
			}
			body.WriteH(0).WriteH(h.VictimSlot).WriteD(MakeHitIndex(uint32(h.VictimSlot), h.Damage, h.Part, ot)).
				WriteD(h.WeaponID).WriteC(0).WriteC(0)
		}
	}
	data := body.Bytes()
	out := NewWriter(9 + len(data))
	out.WriteH(uint16(9 + len(data))).WriteH(slot).WriteC(0).WriteD(flags).WriteB(data)
	return out.Bytes()
}

func writeDropInfo(w *Writer, d WeaponDropInfo) {
	w.WriteH(d.Ammo).WriteH(d.Extra).WriteH(d.Reserve).WriteH(0).WriteH(0).WriteH(0).
		WriteC(d.Flags).WriteD(d.WeaponID).WriteC(d.Accessory).WriteC(d.Extensions)
}

func readDropInfo(r *Reader) (WeaponDropInfo, error) {
	ammo, err := r.ReadH()
	if err != nil {
		return WeaponDropInfo{}, err
	}
	extra, err := r.ReadH()
	if err != nil {
		return WeaponDropInfo{}, err
	}
	reserve, err := r.ReadH()
	if err != nil {
		return WeaponDropInfo{}, err
	}
	if err := r.Skip(6); err != nil {
		return WeaponDropInfo{}, err
	}
	flags, err := r.ReadC()
	if err != nil {
		return WeaponDropInfo{}, err
	}
	wid, err := r.ReadD()
	if err != nil {
		return WeaponDropInfo{}, err
	}
	acc, err := r.ReadC()
	if err != nil {
		return WeaponDropInfo{}, err
	}
	ext, err := r.ReadC()
	if err != nil {
		return WeaponDropInfo{}, err
	}
	return WeaponDropInfo{Ammo: ammo, Extra: extra, Reserve: reserve, Flags: flags, WeaponID: wid, Accessory: acc, Extensions: ext}, nil
}

func DecodeActions(stream []byte) []ActionIn {
	var out []ActionIn
	r := NewReader(stream)
	for r.Remaining() >= 5 {
		length, _ := r.ReadH()
		slot, _ := r.ReadH()
		sub, _ := r.ReadC()
		if sub == 0xff || length < 5 || r.Pos()-5+int(length) > len(stream) {
			break
		}
		end := r.Pos() - 5 + int(length)
		if (sub == SubUser || sub == SubStageInfoChara) && length >= 9 {
			flags, _ := r.ReadD()
			a := ActionIn{Slot: slot, Sub: sub, Flags: flags}
			_ = decodeEvents(NewReader(stream[r.Pos():end]), flags, &a)
			out = append(out, a)
		} else if sub == SubGrenade && length >= 35 {
			if g, err := readGrenade(NewReader(stream[r.Pos():end])); err == nil {
				out = append(out, ActionIn{Slot: slot, Sub: sub, Grenade: &g})
			}
		} else if sub == SubDroppedWeapon && length >= 36 {
			if d, err := readDropped(NewReader(stream[r.Pos():end])); err == nil {
				out = append(out, ActionIn{Slot: slot, Sub: sub, Dropped: &d})
			}
		}
		r.SetPos(end)
	}
	return out
}

func readGrenade(r *Reader) (GrenadeSyncInfo, error) {
	st, err := r.ReadC()
	if err != nil {
		return GrenadeSyncInfo{}, err
	}
	owner, err := r.ReadC()
	if err != nil {
		return GrenadeSyncInfo{}, err
	}
	if err := r.Skip(2); err != nil {
		return GrenadeSyncInfo{}, err
	}
	boom, _ := r.ReadH()
	wid, _ := r.ReadD()
	acc, _ := r.ReadC()
	ext, _ := r.ReadC()
	px, _ := r.ReadH()
	py, _ := r.ReadH()
	pz, _ := r.ReadH()
	vx, _ := r.ReadT()
	vy, _ := r.ReadT()
	vz, err := r.ReadT()
	if err != nil {
		return GrenadeSyncInfo{}, err
	}
	return GrenadeSyncInfo{
		State: st, Owner: owner, BoomInfo: boom, WeaponID: wid, Accessory: acc, Extensions: ext,
		Pos: [3]float32{FromHalf(px), FromHalf(py), FromHalf(pz)},
		Vel: [3]float32{vx, vy, vz},
	}, nil
}

func readDropped(r *Reader) (DroppedWeaponInfo, error) {
	px, err := r.ReadH()
	if err != nil {
		return DroppedWeaponInfo{}, err
	}
	py, _ := r.ReadH()
	pz, _ := r.ReadH()
	ammo, _ := r.ReadH()
	extra, _ := r.ReadH()
	reserve, _ := r.ReadH()
	rest, _ := r.ReadH()
	flags, _ := r.ReadC()
	wid, _ := r.ReadD()
	owner, err := r.ReadC()
	if err != nil {
		return DroppedWeaponInfo{}, err
	}
	return DroppedWeaponInfo{
		Pos: [3]float32{FromHalf(px), FromHalf(py), FromHalf(pz)},
		Ammo: ammo, Extra: extra, Reserve: reserve, Resting: rest == 1, Flags: flags, WeaponID: wid, Owner: owner,
	}, nil
}

func readTV(r *Reader) ([3]float32, error) {
	x, err := r.ReadT()
	if err != nil {
		return [3]float32{}, err
	}
	y, err := r.ReadT()
	if err != nil {
		return [3]float32{}, err
	}
	z, err := r.ReadT()
	if err != nil {
		return [3]float32{}, err
	}
	return [3]float32{x, y, z}, nil
}

func decodeEvents(r *Reader, flags uint32, a *ActionIn) error {
	has := func(f uint32) bool { return (flags & f) != 0 }
	if flags == (EvHpSync|EvGetWeaponForHost) || flags == EvHpSync {
		hp, err := r.ReadH()
		if err != nil {
			return err
		}
		a.HP = &hp
		if has(EvGetWeaponForHost) {
			dt, err := r.ReadC()
			if err != nil {
				return err
			}
			ks, err := r.ReadC()
			if err != nil {
				return err
			}
			if err := r.Skip(10); err != nil {
				return err
			}
			hpPart, err := r.ReadC()
			if err != nil {
				return err
			}
			a.Death = &DeathEvent{KillerSlot: ks, DeathType: dt, HitPart: hpPart}
		}
		return nil
	}
	if has(EvActionState) {
		act, err := r.ReadH()
		if err != nil {
			return err
		}
		val, _ := r.ReadC()
		wf, err := r.ReadC()
		if err != nil {
			return err
		}
		a.ActionState = &ActionState{Action: act, Value: val, WeaponFlag: wf}
	}
	if has(EvAnimation) {
		if err := r.Skip(8); err != nil {
			return err
		}
	}
	if has(EvPosRotation) {
		yh, err := r.ReadH()
		if err != nil {
			return err
		}
		ph, _ := r.ReadH()
		area, _ := r.ReadH()
		zh, _ := r.ReadH()
		xh, _ := r.ReadH()
		yh2, err := r.ReadH()
		if err != nil {
			return err
		}
		pitch := U16ToAngle(ph)
		if pitch > math.Pi {
			pitch -= 2.0 * math.Pi
		}
		a.PosRot = &PosRot{
			X: FromHalf(xh), Y: FromHalf(yh2), Z: FromHalf(zh),
			Yaw: U16ToAngle(yh), Pitch: pitch, Area: area,
		}
	}
	if has(EvSoundPosRotation) {
		t, err := r.ReadT()
		if err != nil {
			return err
		}
		a.SoundTime = &t
	}
	if has(EvUseObject) {
		n, err := r.ReadC()
		if err != nil {
			return err
		}
		if err := r.Skip(int(n) * 4); err != nil {
			return err
		}
	}
	if has(EvActionForObjectSync) {
		if err := r.Skip(2); err != nil {
			return err
		}
	}
	if has(EvRadioChat) {
		id, err := r.ReadC()
		if err != nil {
			return err
		}
		area, err := r.ReadC()
		if err != nil {
			return err
		}
		a.Radio = &RadioInfo{ID: id, Area: area}
	}
	if has(EvWeaponSync) {
		wid, err := r.ReadD()
		if err != nil {
			return err
		}
		if err := r.Skip(2); err != nil {
			return err
		}
		a.WeaponID = &wid
	}
	if has(EvWeaponRecoil) {
		if err := r.Skip(27); err != nil {
			return err
		}
	}
	if has(EvHpSync) {
		hp, err := r.ReadH()
		if err != nil {
			return err
		}
		a.HP = &hp
	}
	if has(EvSuicide) {
		n, err := r.ReadC()
		if err != nil {
			return err
		}
		if err := r.Skip(int(n) * 16); err != nil {
			return err
		}
	}
	if has(EvMissionData) {
		return nil
	}
	if has(EvDropWeapon) {
		d, err := readDropInfo(r)
		if err != nil {
			return err
		}
		a.Drop = &d
	}
	if has(EvGetWeaponForClient) {
		d, err := readDropInfo(r)
		if err != nil {
			return err
		}
		a.Pickup = &d
	}
	if has(EvFireData) {
		eff, err := r.ReadC()
		if err != nil {
			return err
		}
		part, _ := r.ReadC()
		idx, _ := r.ReadH()
		wid, _ := r.ReadD()
		if err := r.Skip(2); err != nil {
			return err
		}
		fx, _ := r.ReadH()
		fy, _ := r.ReadH()
		fz, err := r.ReadH()
		if err != nil {
			return err
		}
		a.Fire = &FireInfo{Effect: eff, Part: part, Index: idx, WeaponID: wid, X: FromHalf(fx), Y: FromHalf(fy), Z: FromHalf(fz)}
	}
	if has(EvCharaFireNHitData) {
		return nil
	}
	if has(EvHitData) {
		n, err := r.ReadC()
		if err != nil {
			return err
		}
		a.Hits = make([]HitInfo, 0, n)
		for i := 0; i < int(n); i++ {
			start, err := readTV(r)
			if err != nil {
				return err
			}
			end, err := readTV(r)
			if err != nil {
				return err
			}
			if _, err := readTV(r); err != nil {
				return err
			}
			if _, err := r.ReadH(); err != nil {
				return err
			}
			objID, err := r.ReadH()
			if err != nil {
				return err
			}
			idx, err := r.ReadD()
			if err != nil {
				return err
			}
			wid, err := r.ReadD()
			if err != nil {
				return err
			}
			if err := r.Skip(2); err != nil {
				return err
			}
			a.Hits = append(a.Hits, HitInfo{
				Start: start, End: end, VictimSlot: objID,
				Damage: idx >> 21, Part: (idx >> 11) & 63, ObjectType: idx & 3, WeaponID: wid,
			})
		}
	}
	return nil
}
