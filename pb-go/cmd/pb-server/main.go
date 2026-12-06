package main

import (
	"context"
	"fmt"
	"log"
	"net/http"
	"os"
	"os/signal"
	"strings"
	"syscall"
	"time"

	"pb-go/internal/auth"
	"pb-go/internal/config"
	"pb-go/internal/db"
	"pb-go/internal/game"
	"pb-go/internal/match/core"
	matchsrv "pb-go/internal/match/server"
	"pb-go/internal/shared"
	"pb-go/internal/ticket"
	"pb-go/internal/web"
)

func main() {
	cfg, err := config.Load()
	if err != nil {
		log.Fatalf("[pb-server] config load failed: %v", err)
	}
	sec := ticket.SecretFromEnv(cfg.TicketSecretRaw)
	if len(sec) == 0 {
		log.Println("[pb-server] WARNING: PB_TICKET_SECRET not set; using ephemeral secret")
		sec = ticket.RandomSecret()
	}

	ctx, cancel := context.WithCancel(context.Background())
	defer cancel()

	database, err := db.Open(ctx, cfg)
	if err != nil {
		log.Fatalf("[pb-server] postgres connect failed: %v", err)
	}
	defer database.Close()
	if err := database.EnsureSchemas(ctx); err != nil {
		log.Fatalf("[pb-server] schema ensure failed: %v", err)
	}

	tr := shared.LoadTranslator(cfg.ConfigDir)
	data := shared.NewDataStore()
	if err := data.LoadStaticData(ctx, database.Pool, cfg); err != nil {
		log.Fatalf("[pb-server] load static data failed: %v", err)
	}
	shop := shared.NewShopStore()
	shop.LoadShop(ctx, database.Pool, cfg.Now())

	mData, err := core.LoadMatchData(cfg.MatchDataPath)
	if err != nil {
		log.Fatalf("[pb-server] load matchData (%s) failed: %v", cfg.MatchDataPath, err)
	}
	mSrv := matchsrv.New(matchsrv.Config{
		TicketSecretRaw: cfg.TicketSecretRaw,
		WebOrigins:      cfg.WebOrigins,
		TrustProxy:      cfg.TrustProxy,
		Data:            mData,
	})

	var matchBridge game.MatchBridge = mSrv
	if remoteURL := strings.TrimSpace(os.Getenv("PB_MATCH_INTERNAL_URL")); remoteURL != "" {
		matchBridge = game.NewRemoteMatchClient(remoteURL, cfg.TicketSecretRaw, log.Default())
		log.Printf("[pb-server] remote pb-match bridge enabled -> %s", remoteURL)
	}

	gameMgr := game.NewManager(ctx, cfg, database, data, shop, tr, matchBridge, sec, log.Default())
	if err := gameMgr.Start(ctx); err != nil {
		log.Fatalf("[pb-server] game manager start failed: %v", err)
	}
	handleAC := func(playerID int64, roomKey string, slot int, reason string) {
		if playerID <= 0 {
			return
		}
		var accessLevel int
		var nick string
		if err := database.Pool.QueryRow(ctx, `SELECT COALESCE(access_level,0), COALESCE(nickname,'') FROM accounts WHERE player_id=$1`, playerID).Scan(&accessLevel, &nick); err != nil {
			return
		}
		if accessLevel >= 50 {
			return
		}
		devID, ip := database.LatestPlayerDevice(ctx, playerID)
		detID, _ := database.RecordACDetection(ctx, playerID, devID, ip, "match_ac", fmt.Sprintf("room=%s slot=%d", roomKey, slot), "KICK", reason)
		gameMgr.KickPlayer(playerID)
		cnt, _ := database.RecentACKickCount(ctx, playerID, 24*time.Hour)
		if cnt >= 2 {
			banReason := "Auto Anti-Cheat: " + reason
			if devID != "" {
				_, _ = database.BanDevice(ctx, playerID, devID, banReason, "ANTI-CHEAT", 0)
			}
			now := time.Now().UTC()
			var oid int64
			if err := database.Pool.QueryRow(ctx, `
				INSERT INTO base_ban_history(owner_id, player_id, type, value, reason, start_date, expire_date)
				VALUES($1, $1, 'PERMANENT', $2, $3, $4, $5)
				RETURNING object_id`,
				playerID, fmt.Sprintf("%d", playerID), banReason, now, now.Add(36500*24*time.Hour)).Scan(&oid); err == nil {
				_, _ = database.Pool.Exec(ctx, `UPDATE accounts SET ban_object_id=$1 WHERE player_id=$2`, oid, playerID)
			}
			if detID > 0 {
				_, _ = database.Pool.Exec(ctx, `UPDATE anticheat_detections SET action_taken='DEVICE_BAN' WHERE id=$1`, detID)
			}
			if nick != "" {
				gameMgr.BroadcastAnnouncement(fmt.Sprintf("[Anti-Cheat] %s telah di-ban permanen (Device Ban).", nick))
			}
		}
	}
	mSrv.SetACCallback(handleAC)

	authSrv := auth.NewServer(cfg, database, sec, log.Default())
	metaHandler := auth.NewMetaHandler(cfg, database, data, shop, tr, gameMgr.SocialCallbacks())
	authSrv.SetGameHooks(gameMgr.KickPlayer, gameMgr.HostsGameServer, metaHandler)
	if err := authSrv.Start(ctx); err != nil {
		log.Fatalf("[pb-server] auth start failed: %v", err)
	}

	gw := web.NewGateway(cfg, database, mSrv, log.Default())
	gw.RegisterTarget("auth", authSrv.AcceptWebSocket)
	authSrv.SetBotAccounts(gameMgr.IsExternalBotUsername)
	gw.RegisterTarget("auth-bot", authSrv.AcceptBotWebSocket)
	for _, sid := range gameMgr.HostedServerIDs() {
		gw.RegisterTarget(fmt.Sprintf("game%d", sid), gameMgr.AcceptWebSocketFor(sid))
	}
	gw.SetGameCallbacks(gameMgr.KickPlayer, gameMgr.SyncWallet)
	gw.SetProfileSyncCallback(gameMgr.SyncProfile)
	gw.SetItemGrantCallback(gameMgr.GrantItemLive)
	gw.SetACReportCallback(handleAC)
	gw.SetGMHooks(web.GMHooks{
		SyncAccount:   gameMgr.SyncAccountLive,
		GrantItem:     gameMgr.GrantPermanentOrTimedItemLive,
		RemoveItem:    gameMgr.RemoveItemLive,
		ReloadShop:    gameMgr.ReloadShopLive,
		Broadcast:     gameMgr.BroadcastAnnouncement,
		OnlinePlayers: gameMgr.OnlinePlayerIDs,
	})
	gw.SetLiveMatchesFn(func() ([]web.LiveMatchDTO, int) {
		matches, online := gameMgr.LiveMatches()
		out := make([]web.LiveMatchDTO, len(matches))
		for i, m := range matches {
			out[i] = web.LiveMatchDTO{
				ServerID:    m.ServerID,
				ChannelID:   m.ChannelID,
				RoomID:      m.RoomID,
				RoomKey:     m.RoomKey,
				Name:        m.Name,
				MapID:       m.MapID,
				MapName:     m.MapName,
				Mode:        m.Mode,
				Players:     m.Players,
				MaxPlayers:  m.MaxPlayers,
				RedScore:    m.RedScore,
				BlueScore:   m.BlueScore,
				State:       m.State,
				IsBot:       m.IsBot,
				HasPassword: m.HasPassword,
			}
		}
		return out, online
	})
	gw.SetSimStatsFn(func() any { return gameMgr.SimStats() })

	addr := fmt.Sprintf("%s:%d", cfg.WebHost, cfg.WebPort)
	httpSrv := &http.Server{
		Addr:              addr,
		Handler:           gw.Handler(),
		ReadHeaderTimeout: 10 * time.Second,
	}

	go func() {
		log.Printf("[pb-server] pure Go server listening on %s (auth + game + match + api)", addr)
		if err := httpSrv.ListenAndServe(); err != nil && err != http.ErrServerClosed {
			log.Fatalf("[pb-server] listen error: %v", err)
		}
	}()

	stop := make(chan os.Signal, 1)
	signal.Notify(stop, syscall.SIGINT, syscall.SIGTERM)
	<-stop
	cancel()
	shCtx, shCancel := context.WithTimeout(context.Background(), 5*time.Second)
	defer shCancel()
	_ = httpSrv.Shutdown(shCtx)
	log.Println("[pb-server] stopped")
}
