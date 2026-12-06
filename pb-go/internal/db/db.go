package db

import (
	"context"
	"crypto/tls"
	"errors"
	"fmt"
	"net/url"
	"strings"
	"time"

	"github.com/jackc/pgx/v5"
	"github.com/jackc/pgx/v5/pgxpool"

	"pb-go/internal/config"
)

type DB struct {
	Pool *pgxpool.Pool
}

type AccountRow struct {
	PlayerID    int64
	Username    string
	Password    string
	Nickname    string
	Rank        int
	Gold        int
	Cash        int
	Tags        int
	Access      int
	Online      bool
	ClanID      int
	BanObjectID int64
	Status      uint32
	CafePC      int
}

type ServerRow struct {
	ID             int
	State          bool
	Host           string
	Port           int
	Type           string
	IsMobile       bool
	MaxPlayers     int
	ChannelPlayers int
	Gateway        string
	Name           string
	Category       string
}

type ChannelRow struct {
	ServerID int
	ID       int
	Type     string
	MaxRooms int
}

type BanInfo struct {
	ObjectID int64
	Expire   time.Time
}

func Open(ctx context.Context, cfg *config.Config) (*DB, error) {
	connStr := cfg.DBURL
	if connStr == "" {
		connStr = fmt.Sprintf("postgres://%s:%s@%s:%d/%s",
			url.QueryEscape(cfg.DBUser), url.QueryEscape(cfg.DBPass),
			cfg.DBHost, cfg.DBPort, url.PathEscape(cfg.DBName))
	} else if cfg.DBSSL {
		if u, err := url.Parse(connStr); err == nil {
			q := u.Query()
			q.Del("sslmode")
			u.RawQuery = q.Encode()
			connStr = u.String()
		}
	}
	pc, err := pgxpool.ParseConfig(connStr)
	if err != nil {
		return nil, err
	}
	pc.MaxConns = 12
	if cfg.DBSSL {
		pc.ConnConfig.TLSConfig = &tls.Config{
			InsecureSkipVerify: !cfg.DBSSLStrict,
		}
	}
	pool, err := pgxpool.NewWithConfig(ctx, pc)
	if err != nil {
		return nil, err
	}
	if err := pool.Ping(ctx); err != nil {
		pool.Close()
		return nil, err
	}
	return &DB{Pool: pool}, nil
}

func (d *DB) Close() {
	if d != nil && d.Pool != nil {
		d.Pool.Close()
	}
}

func (d *DB) EnsureSchemas(ctx context.Context) error {
	stmts := []string{
		`ALTER TABLE system_servers ADD COLUMN IF NOT EXISTS gateway text NOT NULL DEFAULT ''`,
		`ALTER TABLE system_servers ADD COLUMN IF NOT EXISTS name text NOT NULL DEFAULT ''`,
		`ALTER TABLE system_servers ADD COLUMN IF NOT EXISTS category text NOT NULL DEFAULT ''`,
		`CREATE TABLE IF NOT EXISTS account_api_credentials (
			username varchar(16) PRIMARY KEY,
			password_hash text NOT NULL,
			created_at timestamptz NOT NULL DEFAULT now(),
			updated_at timestamptz NOT NULL DEFAULT now()
		)`,
		`CREATE TABLE IF NOT EXISTS pb_private_claims (
			player_id bigint NOT NULL,
			claim_key text NOT NULL,
			claimed_at timestamptz NOT NULL DEFAULT now(),
			PRIMARY KEY (player_id, claim_key)
		)`,
		`CREATE TABLE IF NOT EXISTS pb_gm_audit_log (
			id bigserial PRIMARY KEY,
			actor_id bigint NOT NULL,
			actor_nick text NOT NULL,
			actor_level int NOT NULL,
			action text NOT NULL,
			target text NOT NULL,
			detail text NOT NULL DEFAULT '',
			created_at timestamptz NOT NULL DEFAULT now()
		)`,
		`CREATE TABLE IF NOT EXISTS pb_gm_redeem_codes (
			code text PRIMARY KEY,
			label text NOT NULL,
			gold int NOT NULL DEFAULT 0,
			cash int NOT NULL DEFAULT 0,
			vip_tier int NOT NULL DEFAULT 0,
			item_id int NOT NULL DEFAULT 0,
			item_name text NOT NULL DEFAULT '',
			item_days int NOT NULL DEFAULT 0,
			max_uses int NOT NULL DEFAULT 0,
			active boolean NOT NULL DEFAULT true,
			created_at timestamptz NOT NULL DEFAULT now()
		)`,
		`CREATE TABLE IF NOT EXISTS pb_gm_vip_items (
			item_id int PRIMARY KEY,
			name text NOT NULL,
			category text NOT NULL,
			days int NOT NULL DEFAULT 3,
			cash int NOT NULL DEFAULT 3000,
			min_vip int NOT NULL DEFAULT 0,
			note text NOT NULL DEFAULT '',
			active boolean NOT NULL DEFAULT true,
			sort_order int NOT NULL DEFAULT 100
		)`,
		`CREATE TABLE IF NOT EXISTS pb_player_devices (
			player_id bigint NOT NULL,
			device_id text NOT NULL,
			ip_address text NOT NULL DEFAULT '',
			user_agent text NOT NULL DEFAULT '',
			first_seen timestamptz NOT NULL DEFAULT now(),
			last_seen timestamptz NOT NULL DEFAULT now(),
			PRIMARY KEY (player_id, device_id)
		)`,
		`CREATE TABLE IF NOT EXISTS pb_player_hud_configs (
			player_id bigint PRIMARY KEY,
			config_json text NOT NULL,
			updated_at bigint NOT NULL DEFAULT 0
		)`,
		`CREATE TABLE IF NOT EXISTS banned_hwid (
			id serial PRIMARY KEY,
			hwid varchar(255) NOT NULL,
			reason varchar(255),
			banned_by varchar(50),
			banned_at timestamp(6) without time zone DEFAULT CURRENT_TIMESTAMP,
			expires_at timestamp(6) without time zone
		)`,
		`CREATE INDEX IF NOT EXISTS idx_banned_hwid_hwid ON banned_hwid(hwid)`,
		`CREATE TABLE IF NOT EXISTS anticheat_detections (
			id serial PRIMARY KEY,
			player_id integer,
			hwid varchar(255),
			ip_address varchar(64),
			detection_type varchar(50) NOT NULL,
			detected_item varchar(255) NOT NULL,
			action_taken varchar(50) NOT NULL,
			detected_at timestamp(6) without time zone DEFAULT CURRENT_TIMESTAMP,
			details text
		)`,
		`ALTER TABLE anticheat_detections ALTER COLUMN ip_address TYPE varchar(64)`,
	}
	for _, s := range stmts {
		if _, err := d.Pool.Exec(ctx, s); err != nil {
			return err
		}
	}
	return nil
}

func (d *DB) AccountByToken(ctx context.Context, token string) (*AccountRow, error) {
	if token == "" || IsStoredToken(token) {
		return nil, nil
	}
	hashed := StoredToken(token)
	row := d.Pool.QueryRow(ctx, `
		SELECT player_id, COALESCE(username,''), COALESCE(password,''), COALESCE(nickname,''),
		       COALESCE(rank,0), COALESCE(gold,0), COALESCE(cash,0), COALESCE(tags,0),
		       COALESCE(access_level,0), COALESCE(online,false), COALESCE(clan_id,0),
		       COALESCE(ban_object_id,0), COALESCE(status,0), COALESCE(pc_cafe,0), COALESCE(token,'')
		  FROM accounts
		 WHERE token = $1 OR token = $2
		 LIMIT 1`, hashed, token)
	var a AccountRow
	var status64 int64
	var curTok string
	if err := row.Scan(&a.PlayerID, &a.Username, &a.Password, &a.Nickname, &a.Rank, &a.Gold, &a.Cash, &a.Tags,
		&a.Access, &a.Online, &a.ClanID, &a.BanObjectID, &status64, &a.CafePC, &curTok); err != nil {
		if strings.Contains(err.Error(), "no rows") {
			return nil, nil
		}
		return nil, err
	}
	a.Status = uint32(status64)
	if curTok != hashed {
		_, _ = d.Pool.Exec(ctx, `UPDATE accounts SET token=$1 WHERE player_id=$2 AND token=$3`, hashed, a.PlayerID, token)
	}
	return &a, nil
}

func (d *DB) UpdateAccountCol(ctx context.Context, playerID int64, col string, val any) error {
	switch col {
	case "online", "status", "mac_address", "ban_object_id":
	default:
		return fmt.Errorf("invalid account column: %s", col)
	}
	_, err := d.Pool.Exec(ctx, fmt.Sprintf(`UPDATE accounts SET %s=$1 WHERE player_id=$2`, col), val, playerID)
	return err
}

func (d *DB) ActiveBanForPlayer(ctx context.Context, playerID int64) (*BanInfo, error) {
	row := d.Pool.QueryRow(ctx, `
		SELECT object_id, expire_date FROM base_ban_history
		 WHERE (owner_id=$1 OR player_id=$1) AND expire_date > $2 AND type <> 'MUTE'
		 ORDER BY object_id DESC LIMIT 1`, playerID, time.Now().UTC())
	var b BanInfo
	if err := row.Scan(&b.ObjectID, &b.Expire); err != nil {
		if strings.Contains(err.Error(), "no rows") {
			return nil, nil
		}
		return nil, err
	}
	return &b, nil
}

func (d *DB) AccountBanExpire(ctx context.Context, objectID int64) (*time.Time, error) {
	row := d.Pool.QueryRow(ctx, `SELECT expire_date FROM base_ban_history WHERE object_id=$1`, objectID)
	var exp time.Time
	if err := row.Scan(&exp); err != nil {
		if strings.Contains(err.Error(), "no rows") {
			return nil, nil
		}
		return nil, err
	}
	return &exp, nil
}

func (d *DB) IsBanned(ctx context.Context, a *AccountRow) (bool, error) {
	if a.Access == -1 {
		return true, nil
	}
	var n int64
	err := d.Pool.QueryRow(ctx, `
		SELECT (SELECT count(*) FROM base_auto_ban WHERE owner_id=$1)
		     + (SELECT count(*) FROM base_ban_history WHERE owner_id=$1 AND type <> 'MUTE')`, a.PlayerID).Scan(&n)
	return n > 0, err
}

func (d *DB) BanStatus(ctx context.Context, mac, ip string) (macBanned bool, ipBanned bool, err error) {
	rows, err := d.Pool.Query(ctx, `SELECT type, value, expire_date FROM base_ban_history WHERE value IN ($1, $2)`, mac, ip)
	if err != nil {
		return false, false, err
	}
	defer rows.Close()
	now := time.Now()
	for rows.Next() {
		var typ, val string
		var exp time.Time
		if err := rows.Scan(&typ, &val, &exp); err != nil {
			return false, false, err
		}
		if exp.Before(now) {
			continue
		}
		if typ == "MAC" && val == mac {
			macBanned = true
		} else if typ == "IP4" && val == ip {
			ipBanned = true
		}
	}
	return macBanned, ipBanned, rows.Err()
}

func (d *DB) SystemServers(ctx context.Context) ([]ServerRow, error) {
	rows, err := d.Pool.Query(ctx, `
		SELECT id, state, host, port, type, is_mobile, max_players, channel_players,
		       COALESCE(gateway,''), COALESCE(name,''), COALESCE(category,'')
		  FROM system_servers ORDER BY id ASC`)
	if err != nil {
		return nil, err
	}
	defer rows.Close()
	var out []ServerRow
	for rows.Next() {
		var s ServerRow
		if err := rows.Scan(&s.ID, &s.State, &s.Host, &s.Port, &s.Type, &s.IsMobile, &s.MaxPlayers, &s.ChannelPlayers, &s.Gateway, &s.Name, &s.Category); err != nil {
			return nil, err
		}
		out = append(out, s)
	}
	return out, rows.Err()
}

func (d *DB) SystemChannels(ctx context.Context) ([]ChannelRow, error) {
	rows, err := d.Pool.Query(ctx, `SELECT server_id, id, type, max_rooms FROM system_channels ORDER BY server_id ASC, id ASC`)
	if err != nil {
		return nil, err
	}
	defer rows.Close()
	var out []ChannelRow
	for rows.Next() {
		var c ChannelRow
		if err := rows.Scan(&c.ServerID, &c.ID, &c.Type, &c.MaxRooms); err != nil {
			return nil, err
		}
		out = append(out, c)
	}
	return out, rows.Err()
}

func (d *DB) OnlineCounts(ctx context.Context) (servers map[int]int, channels map[string]int, err error) {
	servers = make(map[int]int)
	channels = make(map[string]int)
	rows, err := d.Pool.Query(ctx, `SELECT (status >> 16) & 255 AS srv, status & 255 AS ch, count(*) AS n FROM accounts WHERE online GROUP BY 1, 2`)
	if err != nil {
		return nil, nil, err
	}
	defer rows.Close()
	for rows.Next() {
		var srv, ch, n int
		if err := rows.Scan(&srv, &ch, &n); err != nil {
			return nil, nil, err
		}
		if srv == 255 {
			continue
		}
		servers[srv] += n
		if ch != 255 {
			channels[fmt.Sprintf("%d:%d", srv, ch)] = n
		}
	}
	return servers, channels, rows.Err()
}

func (d *DB) GetPlayerHudConfig(ctx context.Context, playerID int64) (string, int64, error) {
	var cfgJSON string
	var updatedAt int64
	err := d.Pool.QueryRow(ctx, `SELECT config_json, updated_at FROM pb_player_hud_configs WHERE player_id = $1`, playerID).
		Scan(&cfgJSON, &updatedAt)
	if err != nil {
		if errors.Is(err, pgx.ErrNoRows) {
			return "", 0, nil
		}
		return "", 0, err
	}
	return cfgJSON, updatedAt, nil
}

func (d *DB) SavePlayerHudConfig(ctx context.Context, playerID int64, configJSON string, updatedAt int64) error {
	_, err := d.Pool.Exec(ctx, `
		INSERT INTO pb_player_hud_configs (player_id, config_json, updated_at)
		VALUES ($1, $2, $3)
		ON CONFLICT (player_id) DO UPDATE
		SET config_json = EXCLUDED.config_json,
		    updated_at = EXCLUDED.updated_at
		WHERE EXCLUDED.updated_at >= pb_player_hud_configs.updated_at`,
		playerID, configJSON, updatedAt)
	return err
}
