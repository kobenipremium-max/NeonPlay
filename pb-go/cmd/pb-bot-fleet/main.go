package main

import (
	"context"
	"crypto/rand"
	"encoding/base64"
	"encoding/json"
	"errors"
	"fmt"
	"log"
	"net/mail"
	"os"
	"path/filepath"
	"sort"
	"sync"
	"time"

	"pb-go/internal/config"
	"pb-go/internal/db"
)

type profile struct {
	Password string         `json:"password"`
	Token    string         `json:"token,omitempty"`
	Nickname string         `json:"nickname"`
	Skill    float64        `json:"skill"`
	Gear     map[string]int `json:"gear"`
}

func read(path string, into any) error {
	b, err := os.ReadFile(path)
	if err != nil {
		return err
	}
	return json.Unmarshal(b, into)
}

func save(path string, v any) error {
	b, err := json.Marshal(v)
	if err != nil {
		return err
	}
	if err = os.WriteFile(path+".new", b, 0600); err != nil {
		return err
	}
	return os.Rename(path+".new", path)
}

func main() {
	if len(os.Args) != 2 {
		log.Fatal("pass a private fleet staging directory")
	}
	if err := run(os.Args[1]); err != nil {
		log.Fatal(err)
	}
}

func run(dir string) error {
	var counts []int
	if err := read(filepath.Join(dir, "targets.json"), &counts); err != nil {
		return err
	}
	if len(counts) != 11 {
		return errors.New("expected eleven channel targets")
	}
	var donors map[string]profile
	if err := read(filepath.Join(dir, "donors.json"), &donors); err != nil {
		return err
	}
	if len(donors) != 100 {
		return errors.New("expected the 100 approved donors")
	}
	names := make([]string, 0, len(donors))
	for name := range donors {
		names = append(names, name)
	}
	sort.Strings(names)
	cfg, err := config.Load()
	if err != nil {
		return err
	}
	ctx, cancel := context.WithTimeout(context.Background(), 20*time.Minute)
	defer cancel()
	database, err := db.Open(ctx, cfg)
	if err != nil {
		return err
	}
	defer database.Close()
	for channelIndex, target := range counts {
		if target < 50 || target > 150 {
			return fmt.Errorf("invalid target for channel %d", channelIndex+1)
		}
		channel := channelIndex + 1
		path := filepath.Join(dir, fmt.Sprintf("channel-%02d.json", channel))
		accounts := make(map[string]profile, target)
		if err = read(path, &accounts); err != nil && !os.IsNotExist(err) {
			return err
		}
		for i := 0; i < target; i++ {
			donor := donors[names[i%len(names)]]
			if channel == 1 && i < len(names) {
				accounts[names[i]] = donor
				continue
			}
			user := fmt.Sprintf("NeonBot%02d%03d", channel, i+1)
			if _, found := accounts[user]; found {
				continue
			}
			random := make([]byte, 24)
			if _, err = rand.Read(random); err != nil {
				return err
			}
			donor.Password = base64.RawURLEncoding.EncodeToString(random)
			donor.Token = ""
			donor.Nickname = fmt.Sprintf("%s%02d%d", donor.Nickname, channel, i/len(names))
			if len(donor.Nickname) > 16 {
				return fmt.Errorf("nickname exceeds the protocol limit for %s", user)
			}
			accounts[user] = donor
		}
		if len(accounts) != target {
			return fmt.Errorf("channel %d has unexpected staged account count", channel)
		}
		if err = save(path, accounts); err != nil {
			return err
		}
		if err = provision(ctx, database, accounts); err != nil {
			return fmt.Errorf("channel %d: %w", channel, err)
		}
		if err = save(path, accounts); err != nil {
			return err
		}
		fmt.Printf("Channel %02d ready: %d profiles\n", channel, len(accounts))
	}
	return nil
}

func provision(ctx context.Context, database *db.DB, accounts map[string]profile) error {
	type job struct {
		name  string
		setup profile
	}
	type result struct {
		job
		err error
	}
	jobs := make(chan job, len(accounts))
	results := make(chan result, len(accounts))
	for name, account := range accounts {
		if account.Token == "" {
			jobs <- job{name, account}
		}
	}
	close(jobs)
	var workers sync.WaitGroup
	for i := 0; i < 6; i++ {
		workers.Add(1)
		go func() {
			defer workers.Done()
			for j := range jobs {
				token, err := provisionOne(ctx, database, j.name, j.setup)
				j.setup.Token = token
				results <- result{j, err}
			}
		}()
	}
	workers.Wait()
	close(results)
	var first error
	for r := range results {
		if r.err != nil && first == nil {
			first = fmt.Errorf("%s: %w", r.name, r.err)
		}
		if r.err == nil {
			accounts[r.name] = r.setup
		}
	}
	return first
}

func provisionOne(ctx context.Context, database *db.DB, username string, p profile) (string, error) {
	email := (&mail.Address{Address: username + "@webclient.local"}).Address
	res, err := database.RegisterAccount(ctx, username, p.Password, email)
	var apiErr *db.APIError
	if errors.As(err, &apiErr) && apiErr.Status == 409 {
		res, err = database.LoginAccount(ctx, username, p.Password)
	}
	if err != nil {
		return "", err
	}
	tx, err := database.Pool.Begin(ctx)
	if err != nil {
		return "", err
	}
	defer tx.Rollback(ctx)
	var pid int64
	var rank int
	if err = tx.QueryRow(ctx, `SELECT id FROM system_player_ranks WHERE id BETWEEN 25 AND 46 ORDER BY random() LIMIT 1`).Scan(&rank); err != nil {
		return "", err
	}
	err = tx.QueryRow(ctx, `UPDATE accounts a SET nickname=$2, gold=5000000, cash=5000000, rank=r.id, experience=r.on_all_exp
		FROM system_player_ranks r WHERE a.username=$1 AND a.email=$3 AND a.access_level=0 AND r.id=$4 RETURNING a.player_id`, username, p.Nickname, email, rank).Scan(&pid)
	if err != nil {
		return "", err
	}
	g := p.Gear
	_, err = tx.Exec(ctx, `INSERT INTO player_equipments(owner_id,weapon_primary,weapon_secondary,weapon_melee,weapon_explosive,weapon_special,chara_red_side,chara_blue_side,part_head,beret_item_part)
		VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10) ON CONFLICT(owner_id) DO UPDATE SET
		weapon_primary=excluded.weapon_primary,weapon_secondary=excluded.weapon_secondary,weapon_melee=excluded.weapon_melee,weapon_explosive=excluded.weapon_explosive,weapon_special=excluded.weapon_special,
		chara_red_side=excluded.chara_red_side,chara_blue_side=excluded.chara_blue_side,part_head=excluded.part_head,beret_item_part=excluded.beret_item_part`,
		pid, g["primary"], g["secondary"], g["melee"], g["grenade"], g["special"], g["red"], g["blue"], g["head"], g["beret"])
	if err != nil {
		return "", err
	}
	itemIDs := make([]int32, 0, len(g))
	for _, id := range g {
		if id > 0 {
			itemIDs = append(itemIDs, int32(id))
		}
	}
	_, err = tx.Exec(ctx, `INSERT INTO player_items(owner_id,id,name,count,equip)
		SELECT $1, item.id, 'Pro loadout',31536000,1 FROM (SELECT DISTINCT UNNEST($2::int[]) AS id) item
		WHERE NOT EXISTS (SELECT 1 FROM player_items i WHERE i.owner_id=$1 AND i.id=item.id AND i.count>0)`, pid, itemIDs)
	if err != nil {
		return "", err
	}
	_, err = tx.Exec(ctx, `INSERT INTO player_characters(owner_id,id,slot,name,create_date)
		SELECT $1, v.id, COALESCE((SELECT max(slot) FROM player_characters WHERE owner_id=$1 AND slot<255),-1)+v.slot_add,
		'Pro character',extract(epoch FROM now())::bigint
		FROM (VALUES ($2::int,1),($3::int,2)) v(id,slot_add)
		WHERE NOT EXISTS (SELECT 1 FROM player_characters c WHERE c.owner_id=$1 AND c.id=v.id)`, pid, g["red"], g["blue"])
	if err != nil {
		return "", err
	}
	if err = tx.Commit(ctx); err != nil {
		return "", err
	}
	return res.Token, nil
}
