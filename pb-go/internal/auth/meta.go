package auth

import (
	"context"
	"log"
	"sync"

	"pb-go/internal/config"
	"pb-go/internal/db"
	"pb-go/internal/proto/pb"
	"pb-go/internal/shared"
)

const enableBlood = true

type MetaSocialCallbacks struct {
	FriendInfoAck  func(ctx context.Context, friends []shared.FriendModel, notifyOnline bool) ([]byte, error)
	NoteListAck    func(ctx context.Context, playerID int64) ([]byte, error)
	ClanMemberInfo func(ctx context.Context, acc *shared.Account) []byte
	RefreshAccount func(ctx context.Context, acc *shared.Account, online bool)
}

type MetaHandler struct {
	cfg        *config.Config
	db         *db.DB
	data       *shared.DataStore
	shop       *shared.ShopStore
	translator *shared.Translator
	social     MetaSocialCallbacks

	mu       sync.Mutex
	accounts map[uint32]*shared.Account
}

func NewMetaHandler(cfg *config.Config, database *db.DB, data *shared.DataStore, shop *shared.ShopStore, tr *shared.Translator, social MetaSocialCallbacks) *MetaHandler {
	return &MetaHandler{
		cfg:        cfg,
		db:         database,
		data:       data,
		shop:       shop,
		translator: tr,
		social:     social,
		accounts:   make(map[uint32]*shared.Account),
	}
}

func (m *MetaHandler) SetSocialCallbacks(social MetaSocialCallbacks) {
	m.mu.Lock()
	m.social = social
	m.mu.Unlock()
}

func (m *MetaHandler) getOrLoadAccount(ctx context.Context, sessID uint32, playerID int64) (*shared.Account, error) {
	m.mu.Lock()
	acc := m.accounts[sessID]
	m.mu.Unlock()
	if acc != nil && acc.PlayerID == playerID {
		return acc, nil
	}
	now := m.cfg.Now()
	acc, err := shared.GetAccountDB(ctx, m.db.Pool, "player_id", playerID, 95|8159|16, true, now)
	if err != nil || acc == nil {
		return nil, err
	}
	m.mu.Lock()
	m.accounts[sessID] = acc
	m.mu.Unlock()
	return acc, nil
}

func (m *MetaHandler) OnSessionClose(sessID uint32) {
	m.mu.Lock()
	delete(m.accounts, sessID)
	m.mu.Unlock()
}

func (m *MetaHandler) OnGetUserInfo(ctx context.Context, sess *pb.Session, playerID int64) {
	p, err := m.getOrLoadAccount(ctx, sess.SessionID, playerID)
	if err != nil || p == nil {
		log.Printf("[auth-go] OnGetUserInfo load player %d failed: %v", playerID, err)
		return
	}
	if len(p.Inventory.Items) != 0 {
		return
	}
	now := m.cfg.Now()
	shared.ValidateAuthLevel(ctx, m.db.Pool, p)
	shared.LoadPlayerInventory(ctx, m.db.Pool, p)
	shared.LoadPlayerMissions(ctx, m.db.Pool, m.data, now, p)
	shared.ValidatePlayerInventoryStatus(ctx, m.db.Pool, m.data, now, p)
	shared.DiscountPlayerItems(ctx, m.db.Pool, m.data, now, p)
	if shared.CheckGameEvents(ctx, m.db.Pool, m.cfg, m.data, m.shop, now, p) {
		msg := "LoginGiftMessage"
		if m.translator != nil {
			msg = m.translator.GetLabel("LoginGiftMessage")
		}
		sess.Send(AnnounceAck(msg))
	}
	clan := shared.GetClanDB(ctx, m.db.Pool, p.ClanID)
	pkt, err := GetUserInfoAck(p, clan, m.data, m.shop, m.data.RunningVisitEvent(now), enableBlood, now)
	if err != nil {
		log.Printf("[auth-go] GetUserInfoAck err: %v", err)
		return
	}
	sess.Send(pkt)
	if !p.MyConfigsLoaded {
		sess.Send(GetOptionAck(p.Config))
	}
	sess.Send(GetCharaInfoAck(p))
	shared.ProcessBattlepass(ctx, m.db.Pool, m.data, now, p)
	sess.Send(SeasonChangeAck())
	sess.Send(SeasonChallengeInfoAck(m.data, p))

	m.mu.Lock()
	ref := m.social.RefreshAccount
	m.mu.Unlock()
	if ref != nil {
		ref(ctx, p, true)
	}
}

func (m *MetaHandler) OnGetInvenInfo(ctx context.Context, sess *pb.Session, playerID int64) {
	p, err := m.getOrLoadAccount(ctx, sess.SessionID, playerID)
	if err != nil || p == nil {
		return
	}
	items := shared.LimitationIndex(p, p.Inventory.Items)
	if len(items) <= 0 {
		return
	}
	m.data.Mu.RLock()
	count := len(m.data.Basics)
	m.data.Mu.RUnlock()
	if m.data.GetPCCafe(p.CafePC) != nil {
		count += len(m.data.GetPCCafeRewards(p.CafePC))
	}
	sess.Send(GetInvenInfoAck(items, count))
}

func (m *MetaHandler) OnGetOption(ctx context.Context, sess *pb.Session, playerID int64) {
	p, err := m.getOrLoadAccount(ctx, sess.SessionID, playerID)
	if err != nil || p == nil {
		return
	}
	m.mu.Lock()
	social := m.social
	m.mu.Unlock()
	if !p.MyConfigsLoaded && len(p.Friends) > 0 && social.FriendInfoAck != nil {
		if pkt, err := social.FriendInfoAck(ctx, p.Friends, true); err == nil && len(pkt) > 0 {
			sess.Send(pkt)
		}
	}
	if social.NoteListAck != nil {
		if notes, err := social.NoteListAck(ctx, p.PlayerID); err == nil && len(notes) > 0 {
			sess.Send(notes)
		}
	}
}

func (m *MetaHandler) OnClanMemberInfo(ctx context.Context, sess *pb.Session, playerID int64, clanID int) {
	if clanID <= 0 {
		return
	}
	m.mu.Lock()
	fn := m.social.ClanMemberInfo
	m.mu.Unlock()
	if fn == nil {
		return
	}
	p, err := m.getOrLoadAccount(ctx, sess.SessionID, playerID)
	if err != nil || p == nil {
		return
	}
	if pkt := fn(ctx, p); len(pkt) > 0 {
		sess.Send(pkt)
	}
}
