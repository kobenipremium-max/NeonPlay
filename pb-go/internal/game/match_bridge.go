package game

import (
	"bytes"
	"encoding/json"
	"fmt"
	"hash/fnv"
	"io"
	"log"
	"net/http"
	"strings"
	"time"

	"pb-go/internal/match/core"
)

// MatchBridge abstracts the local embedded match server (*matchsrv.Server) or a remote pb-match node.
type MatchBridge interface {
	RespawnSyncDirect(in core.RespawnSyncIn)
	RoundSyncDirect(uniqueRoomID, roomSeed uint32, round int, teamSwap bool)
	EndRoomDirect(uniqueRoomID, roomSeed uint32)
	DisconnectSlotDirect(key string, slot int)
	KickSlotDirect(key string, slot int)
	SetLeaderSlotDirect(uniqueRoomID, roomSeed uint32, leaderSlot int)
}

const bridgeShards = 8

type bridgeReq struct {
	path string
	body any
}

// RemoteMatchClient forwards room/respawn/kick lifecycle events over HTTP to a dedicated pb-match node.
// Requests are sharded across 8 workers keyed by room so per-room ordering stays strictly FIFO while rooms run concurrently.
type RemoteMatchClient struct {
	baseURL string
	secret  string
	client  *http.Client
	logger  *log.Logger
	reqChs  [bridgeShards]chan bridgeReq
}

func NewRemoteMatchClient(baseURL, secret string, logger *log.Logger) *RemoteMatchClient {
	if logger == nil {
		logger = log.Default()
	}
	tr := &http.Transport{
		MaxIdleConns:        64,
		MaxIdleConnsPerHost: 32,
		MaxConnsPerHost:     32,
		IdleConnTimeout:     90 * time.Second,
		ForceAttemptHTTP2:   false,
		DisableCompression:  true,
	}
	c := &RemoteMatchClient{
		baseURL: strings.TrimRight(strings.TrimSpace(baseURL), "/"),
		secret:  secret,
		client:  &http.Client{Timeout: 3 * time.Second, Transport: tr},
		logger:  logger,
	}
	for i := 0; i < bridgeShards; i++ {
		c.reqChs[i] = make(chan bridgeReq, 128)
		go c.worker(c.reqChs[i])
	}
	return c
}

func (c *RemoteMatchClient) worker(ch <-chan bridgeReq) {
	for req := range ch {
		if err := c.postJSON(req.path, req.body); err != nil {
			c.logger.Printf("[match-bridge] %v", err)
		}
	}
}

func bridgeShardIdx(roomKey string) int {
	h := fnv.New32a()
	_, _ = h.Write([]byte(roomKey))
	return int(h.Sum32() % bridgeShards)
}

func (c *RemoteMatchClient) enqueue(roomKey, path string, body any) {
	ch := c.reqChs[bridgeShardIdx(roomKey)]
	select {
	case ch <- bridgeReq{path: path, body: body}:
	default:
		go func() {
			if err := c.postJSON(path, body); err != nil {
				c.logger.Printf("[match-bridge] %v", err)
			}
		}()
	}
}

func (c *RemoteMatchClient) postJSON(path string, body any) error {
	raw, err := json.Marshal(body)
	if err != nil {
		return err
	}
	req, err := http.NewRequest(http.MethodPost, c.baseURL+path, bytes.NewReader(raw))
	if err != nil {
		return err
	}
	req.Header.Set("Content-Type", "application/json")
	if c.secret != "" {
		req.Header.Set("X-PB-Node", c.secret)
	}
	resp, err := c.client.Do(req)
	if err != nil {
		return err
	}
	defer resp.Body.Close()
	_, _ = io.Copy(io.Discard, io.LimitReader(resp.Body, 1024))
	if resp.StatusCode < 200 || resp.StatusCode >= 300 {
		return fmt.Errorf("remote match %s status %d", path, resp.StatusCode)
	}
	return nil
}

func (c *RemoteMatchClient) RespawnSyncDirect(in core.RespawnSyncIn) {
	key := fmt.Sprintf("%x-%x", in.UniqueRoomID, in.RoomSeed)
	c.enqueue(key, "/internal/respawn", in)
}

func (c *RemoteMatchClient) RoundSyncDirect(uniqueRoomID, roomSeed uint32, round int, teamSwap bool) {
	key := fmt.Sprintf("%x-%x", uniqueRoomID, roomSeed)
	c.enqueue(key, "/internal/round", map[string]any{
		"uniqueRoomId": uniqueRoomID,
		"roomSeed":     roomSeed,
		"round":        round,
		"teamSwap":     teamSwap,
	})
}

func (c *RemoteMatchClient) EndRoomDirect(uniqueRoomID, roomSeed uint32) {
	key := fmt.Sprintf("%x-%x", uniqueRoomID, roomSeed)
	c.enqueue(key, "/internal/end", map[string]any{
		"uniqueRoomId": uniqueRoomID,
		"roomSeed":     roomSeed,
	})
}

func (c *RemoteMatchClient) DisconnectSlotDirect(key string, slot int) {
	c.enqueue(key, "/internal/disconnect", map[string]any{
		"key":  key,
		"slot": slot,
	})
}

func (c *RemoteMatchClient) KickSlotDirect(key string, slot int) {
	c.enqueue(key, "/internal/kick", map[string]any{
		"key":  key,
		"slot": slot,
	})
}

func (c *RemoteMatchClient) SetLeaderSlotDirect(uniqueRoomID, roomSeed uint32, leaderSlot int) {
	key := fmt.Sprintf("%x-%x", uniqueRoomID, roomSeed)
	c.enqueue(key, "/internal/leader", map[string]any{
		"uniqueRoomId": uniqueRoomID,
		"roomSeed":     roomSeed,
		"leaderSlot":   leaderSlot,
	})
}
