package game

import (
	"context"
	"sort"
	"sync"
	"time"

	"github.com/jackc/pgx/v5/pgxpool"

	"pb-go/internal/auth"
	"pb-go/internal/shared"
)

type PlayerSession struct {
	SessionID uint32
	PlayerID  int64
}

type ChannelModel struct {
	Mu sync.Mutex

	ID                 int
	Type               int
	ServerID           int
	MaxRooms           int
	ExpBonus           int
	GoldBonus          int
	CashBonus          int
	Password           string
	Players            []PlayerSession
	LobbyPlayers       []*shared.Account
	Rooms              []*RoomModel
	LastEmptyRoomSweep time.Time
}

func (c *ChannelModel) AddPlayer(s *PlayerSession, a *shared.Account) bool {
	if s == nil || a == nil {
		return false
	}
	c.Mu.Lock()
	defer c.Mu.Unlock()
	for _, existing := range c.Players {
		if existing.SessionID == s.SessionID && existing.PlayerID == s.PlayerID {
			return false
		}
	}
	c.Players = append(c.Players, *s)
	foundLobby := false
	for _, lp := range c.LobbyPlayers {
		if lp == a {
			foundLobby = true
			break
		}
	}
	if !foundLobby {
		c.LobbyPlayers = append(c.LobbyPlayers, a)
	}
	return true
}

func (c *ChannelModel) RemovePlayer(a *shared.Account) bool {
	if a == nil {
		return false
	}
	sid := a.SessionID
	pid := a.PlayerID
	a.ChannelID = -1
	a.ServerID = -1

	c.Mu.Lock()
	defer c.Mu.Unlock()
	ok := false
	if sid != 0 {
		for i, ps := range c.Players {
			if ps.SessionID == sid && ps.PlayerID == pid {
				c.Players = append(c.Players[:i], c.Players[i+1:]...)
				ok = true
				break
			}
		}
		for i, lp := range c.LobbyPlayers {
			if lp == a {
				c.LobbyPlayers = append(c.LobbyPlayers[:i], c.LobbyPlayers[i+1:]...)
				break
			}
		}
	}
	return ok
}

func (c *ChannelModel) RemoveFromLobby(a *shared.Account) {
	c.Mu.Lock()
	defer c.Mu.Unlock()
	for i, lp := range c.LobbyPlayers {
		if lp == a {
			c.LobbyPlayers = append(c.LobbyPlayers[:i], c.LobbyPlayers[i+1:]...)
			return
		}
	}
}

func (c *ChannelModel) AddToLobby(a *shared.Account) {
	c.Mu.Lock()
	defer c.Mu.Unlock()
	for _, lp := range c.LobbyPlayers {
		if lp == a {
			return
		}
	}
	c.LobbyPlayers = append(c.LobbyPlayers, a)
}

func (c *ChannelModel) LobbySnapshot() []*shared.Account {
	c.Mu.Lock()
	defer c.Mu.Unlock()
	return append([]*shared.Account(nil), c.LobbyPlayers...)
}

func (c *ChannelModel) RoomsSnapshot() []*RoomModel {
	c.Mu.Lock()
	defer c.Mu.Unlock()
	out := append([]*RoomModel(nil), c.Rooms...)
	sort.Slice(out, func(i, j int) bool {
		if out[i] == nil {
			return false
		}
		if out[j] == nil {
			return true
		}
		return out[i].RoomID < out[j].RoomID
	})
	return out
}

func (c *ChannelModel) PlayersLen() int {
	c.Mu.Lock()
	defer c.Mu.Unlock()
	return len(c.Players)
}

func (c *ChannelModel) GetRoom(id int) *RoomModel {
	c.Mu.Lock()
	defer c.Mu.Unlock()
	for _, r := range c.Rooms {
		if r.RoomID == id {
			return r
		}
	}
	return nil
}

func (c *ChannelModel) NextFreeRoomIDLocked() int {
	return c.NextFreeRoomIDFromLocked(0)
}

func (c *ChannelModel) NextFreeRoomIDFromLocked(minID int) int {
	isUsed := func(id int) bool {
		for _, r := range c.Rooms {
			if r != nil && r.RoomID == id {
				return true
			}
		}
		return false
	}
	if minID < 0 {
		minID = 0
	}
	for id := minID; id < c.MaxRooms; id++ {
		if !isUsed(id) {
			return id
		}
	}
	for id := 0; id < minID && id < c.MaxRooms; id++ {
		if !isUsed(id) {
			return id
		}
	}
	return -1
}

func (c *ChannelModel) AddRoomLocked(r *RoomModel) {
	c.Rooms = append(c.Rooms, r)
}

func (c *ChannelModel) RemoveRoom(id int) {
	c.Mu.Lock()
	defer c.Mu.Unlock()
	for i, r := range c.Rooms {
		if r.RoomID == id {
			c.Rooms = append(c.Rooms[:i], c.Rooms[i+1:]...)
			return
		}
	}
}

func (c *ChannelModel) RemoveEmptyRooms(interval time.Duration) {
	c.Mu.Lock()
	defer c.Mu.Unlock()
	now := time.Now()
	if now.Sub(c.LastEmptyRoomSweep) < interval {
		return
	}
	c.LastEmptyRoomSweep = now
	kept := c.Rooms[:0]
	for _, r := range c.Rooms {
		if r.GetCountPlayers() >= 1 {
			kept = append(kept, r)
		}
	}
	c.Rooms = kept
}

type ServerInfo struct {
	ID             int
	ChannelPlayers int
	MaxPlayers     int
}

func LoadChannels(ctx context.Context, pool *pgxpool.Pool, serverID int) ([]*ChannelModel, error) {
	rows, err := pool.Query(ctx,
		`SELECT server_id, id, type, max_rooms, exp_bonus, gold_bonus, cash_bonus, COALESCE(password,'') FROM system_channels WHERE server_id=$1 ORDER BY server_id ASC, id ASC`,
		serverID)
	if err != nil {
		return nil, err
	}
	defer rows.Close()
	var out []*ChannelModel
	for rows.Next() {
		var sid, id, maxR, expB, goldB, cashB int
		var typ, pw string
		if err := rows.Scan(&sid, &id, &typ, &maxR, &expB, &goldB, &cashB, &pw); err != nil {
			return nil, err
		}
		chType, _ := auth.ParseEnum(auth.ChannelType, typ)
		out = append(out, &ChannelModel{
			ServerID:  sid,
			ID:        id,
			Type:      chType,
			MaxRooms:  maxR,
			ExpBonus:  expB,
			GoldBonus: goldB,
			CashBonus: cashB,
			Password:  pw,
		})
	}
	return out, rows.Err()
}
