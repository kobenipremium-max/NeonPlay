package db

import (
	"context"
	"fmt"
	"strconv"
	"strings"
	"time"
)

type PlayerDevice struct {
	PlayerID  int64     `json:"playerId"`
	DeviceID  string    `json:"deviceId"`
	IPAddress string    `json:"ipAddress"`
	UserAgent string    `json:"userAgent"`
	FirstSeen time.Time `json:"firstSeen"`
	LastSeen  time.Time `json:"lastSeen"`
}

func SanitizeDeviceID(raw string) string {
	s := strings.TrimSpace(raw)
	if len(s) > 128 {
		s = s[:128]
	}
	return s
}

func (d *DB) RecordPlayerDevice(ctx context.Context, playerID int64, deviceID, ip, ua string) error {
	if d == nil || d.Pool == nil || playerID <= 0 {
		return nil
	}
	dev := SanitizeDeviceID(deviceID)
	if dev == "" {
		return nil
	}
	if len(ip) > 64 {
		ip = ip[:64]
	}
	if len(ua) > 255 {
		ua = ua[:255]
	}
	_, err := d.Pool.Exec(ctx, `
		INSERT INTO pb_player_devices (player_id, device_id, ip_address, user_agent, first_seen, last_seen)
		VALUES ($1, $2, $3, $4, now(), now())
		ON CONFLICT (player_id, device_id) DO UPDATE
		SET ip_address = CASE WHEN EXCLUDED.ip_address <> '' THEN EXCLUDED.ip_address ELSE pb_player_devices.ip_address END,
		    user_agent = CASE WHEN EXCLUDED.user_agent <> '' THEN EXCLUDED.user_agent ELSE pb_player_devices.user_agent END,
		    last_seen = now()`,
		playerID, dev, ip, ua)
	return err
}

func (d *DB) PlayerDevices(ctx context.Context, playerID int64) ([]PlayerDevice, error) {
	if d == nil || d.Pool == nil || playerID <= 0 {
		return nil, nil
	}
	rows, err := d.Pool.Query(ctx, `
		SELECT player_id, device_id, COALESCE(ip_address,''), COALESCE(user_agent,''), first_seen, last_seen
		  FROM pb_player_devices
		 WHERE player_id = $1
		 ORDER BY last_seen DESC
		 LIMIT 20`, playerID)
	if err != nil {
		return nil, err
	}
	defer rows.Close()
	out := []PlayerDevice{}
	for rows.Next() {
		var pd PlayerDevice
		if rows.Scan(&pd.PlayerID, &pd.DeviceID, &pd.IPAddress, &pd.UserAgent, &pd.FirstSeen, &pd.LastSeen) == nil {
			out = append(out, pd)
		}
	}
	return out, nil
}

func (d *DB) LatestPlayerDevice(ctx context.Context, playerID int64) (deviceID string, ip string) {
	if d == nil || d.Pool == nil || playerID <= 0 {
		return "", ""
	}
	_ = d.Pool.QueryRow(ctx, `
		SELECT device_id, COALESCE(ip_address,'')
		  FROM pb_player_devices
		 WHERE player_id = $1
		 ORDER BY last_seen DESC
		 LIMIT 1`, playerID).Scan(&deviceID, &ip)
	return deviceID, ip
}

func (d *DB) IsDeviceBanned(ctx context.Context, deviceID, ip string) (bool, string, error) {
	if d == nil || d.Pool == nil {
		return false, "", nil
	}
	dev := SanitizeDeviceID(deviceID)
	ip = strings.TrimSpace(ip)
	if dev != "" {
		var reason string
		err := d.Pool.QueryRow(ctx, `
			SELECT COALESCE(reason, '')
			  FROM banned_hwid
			 WHERE hwid = $1
			   AND (expires_at IS NULL OR expires_at > now())
			 ORDER BY id DESC
			 LIMIT 1`, dev).Scan(&reason)
		if err == nil {
			if reason == "" {
				reason = "Perangkat diblokir"
			}
			return true, reason, nil
		}
	}
	vals := []string{}
	if dev != "" {
		vals = append(vals, dev)
	}
	if ip != "" && ip != "unknown" {
		vals = append(vals, ip)
	}
	for _, v := range vals {
		var reason string
		err := d.Pool.QueryRow(ctx, `
			SELECT COALESCE(reason, '')
			  FROM base_ban_history
			 WHERE type IN ('DEVICE', 'IP4', 'MAC')
			   AND value = $1
			   AND expire_date > now()
			 ORDER BY object_id DESC
			 LIMIT 1`, v).Scan(&reason)
		if err == nil {
			if reason == "" {
				reason = "Perangkat/IP diblokir"
			}
			return true, reason, nil
		}
	}
	return false, "", nil
}

func (d *DB) BanDevice(ctx context.Context, playerID int64, deviceID, reason, bannedBy string, days int) (int, error) {
	if d == nil || d.Pool == nil {
		return 0, fmt.Errorf("db unavailable")
	}
	reason = strings.TrimSpace(reason)
	if reason == "" {
		reason = "Device Ban"
	}
	if len(reason) > 250 {
		reason = reason[:250]
	}
	bannedBy = strings.TrimSpace(bannedBy)
	if bannedBy == "" {
		bannedBy = "GM"
	}
	if len(bannedBy) > 50 {
		bannedBy = bannedBy[:50]
	}
	var exp *time.Time
	histExp := time.Now().UTC().Add(36500 * 24 * time.Hour)
	if days > 0 {
		t := time.Now().UTC().Add(time.Duration(days) * 24 * time.Hour)
		exp = &t
		histExp = t
	}

	seen := map[string]struct{}{}
	targets := []string{}
	if dev := SanitizeDeviceID(deviceID); dev != "" {
		seen[dev] = struct{}{}
		targets = append(targets, dev)
	}
	if playerID > 0 {
		devs, _ := d.PlayerDevices(ctx, playerID)
		for _, pd := range devs {
			if pd.DeviceID == "" {
				continue
			}
			if _, ok := seen[pd.DeviceID]; !ok {
				seen[pd.DeviceID] = struct{}{}
				targets = append(targets, pd.DeviceID)
			}
		}
	}

	bannedCount := 0
	for _, hwid := range targets {
		_, err := d.Pool.Exec(ctx, `
			INSERT INTO banned_hwid (hwid, reason, banned_by, banned_at, expires_at)
			VALUES ($1, $2, $3, now(), $4)`,
			hwid, reason, bannedBy, exp)
		if err != nil {
			return bannedCount, err
		}
		_, _ = d.Pool.Exec(ctx, `
			INSERT INTO base_ban_history (owner_id, player_id, type, value, reason, start_date, expire_date)
			VALUES ($1, $1, 'DEVICE', $2, $3, $4, $5)`,
			playerID, hwid, reason, time.Now().UTC(), histExp)
		bannedCount++
	}
	return bannedCount, nil
}

func (d *DB) UnbanPlayerDevices(ctx context.Context, playerID int64) error {
	if d == nil || d.Pool == nil || playerID <= 0 {
		return nil
	}
	devs, err := d.PlayerDevices(ctx, playerID)
	if err != nil {
		return err
	}
	for _, pd := range devs {
		if pd.DeviceID == "" {
			continue
		}
		_, _ = d.Pool.Exec(ctx, `UPDATE banned_hwid SET expires_at = now() WHERE hwid = $1 AND (expires_at IS NULL OR expires_at > now())`, pd.DeviceID)
		_, _ = d.Pool.Exec(ctx, `UPDATE base_ban_history SET expire_date = now() WHERE type = 'DEVICE' AND value = $1 AND expire_date > now()`, pd.DeviceID)
	}
	return nil
}

func (d *DB) UnbanHWIDByID(ctx context.Context, banID int64) error {
	if d == nil || d.Pool == nil || banID <= 0 {
		return nil
	}
	var hwid string
	_ = d.Pool.QueryRow(ctx, `SELECT hwid FROM banned_hwid WHERE id = $1`, banID).Scan(&hwid)
	_, err := d.Pool.Exec(ctx, `UPDATE banned_hwid SET expires_at = now() WHERE id = $1`, banID)
	if err == nil && hwid != "" {
		_, _ = d.Pool.Exec(ctx, `UPDATE base_ban_history SET expire_date = now() WHERE type = 'DEVICE' AND value = $1 AND expire_date > now()`, hwid)
	}
	return err
}

func (d *DB) RecordACDetection(ctx context.Context, playerID int64, hwid, ip, detType, item, action, details string) (int64, error) {
	if d == nil || d.Pool == nil {
		return 0, nil
	}
	hwid = SanitizeDeviceID(hwid)
	if len(ip) > 64 {
		ip = ip[:64]
	}
	if len(detType) > 50 {
		detType = detType[:50]
	}
	if len(item) > 255 {
		item = item[:255]
	}
	if len(action) > 50 {
		action = action[:50]
	}
	var id int64
	err := d.Pool.QueryRow(ctx, `
		INSERT INTO anticheat_detections (player_id, hwid, ip_address, detection_type, detected_item, action_taken, detected_at, details)
		VALUES ($1, $2, $3, $4, $5, $6, now(), $7)
		RETURNING id`,
		int(playerID), hwid, ip, detType, item, action, details).Scan(&id)
	return id, err
}

func (d *DB) RecentACKickCount(ctx context.Context, playerID int64, window time.Duration) (int, error) {
	if d == nil || d.Pool == nil || playerID <= 0 {
		return 0, nil
	}
	var cnt int
	since := time.Now().Add(-window)
	err := d.Pool.QueryRow(ctx, `
		SELECT count(*)
		  FROM anticheat_detections
		 WHERE player_id = $1
		   AND detected_at >= $2`,
		int(playerID), since).Scan(&cnt)
	return cnt, err
}

func ParsePIDString(s string) int64 {
	pid, _ := strconv.ParseInt(strings.TrimSpace(s), 10, 64)
	return pid
}
