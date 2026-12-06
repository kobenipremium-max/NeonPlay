package config

import (
	"encoding/json"
	"os"
	"path/filepath"
	"strconv"
	"strings"
	"time"
)

type ServerConfigJSON struct {
	ConfigID       int    `json:"ConfigId"`
	ClientVersion  string `json:"ClientVersion"`
	AccessUFL      bool   `json:"AccessUFL"`
	UserFileList   string `json:"UserFileList"`
	ChannelOnlyGM  bool   `json:"ChannelOnlyGM"`
	EnableClan     bool   `json:"EnableClan"`
	EnableTicket   bool   `json:"EnableTicket"`
	EnableTags     bool   `json:"EnableTags"`
	EnablePlaytime bool   `json:"EnablePlaytime"`
	EnableMissions bool   `json:"EnableMissions"`
}

type PlaytimeEvent struct {
	ID       int  `json:"Id"`
	Begin    int  `json:"Begin"`
	Ended    int  `json:"Ended"`
	Priority bool `json:"Priority"`
	Period   bool `json:"Period"`
}

type Config struct {
	RuntimeDir      string
	ConfigDir       string
	DataDir         string
	DBURL           string
	DBHost          string
	DBPort          int
	DBName          string
	DBUser          string
	DBPass          string
	DBSSL           bool
	DBSSLStrict     bool
	AuthHost        string
	AuthPort        int
	GameHost        string
	GamePortBase    int
	WebHost         string
	WebPort         int
	WebOrigins      []string
	TrustProxy      bool
	NoTCP           bool
	IdleKickMin     int
	WebMsgBurst     float64
	WebMsgPerSec    float64
	WebMaxConnPerIP int
	PktBurst        float64
	PktPerSec       float64
	AdvertiseHost   string
	TicketSecretRaw string
	GameServerIDs   []int
	NodeGateway     string
	NodeID          string
	MatchDataPath   string
	TestMode        bool
	ThrottleSeconds int
	MinUserSize                       int
	MaxUserSize                       int
	MinPassSize                       int
	UpdateInterval                    int
	IntervalEnterRoomAfterKickSeconds int
	Server                            ServerConfigJSON
	UDPType                           int
	MatchPort                         int
	MaxExpReward                      int
	MaxGoldReward                     int
	MaxCashReward                     int
	WinCashPerBattle                  bool
	ShowCashReceiveWarn               bool
	MaxLatency                        int
	MaxRepeatLatency                  int
	MaxBuyItemDays                    int
	MaxBuyItemUnits                   int
	MinCreateRank                     int
	MinCreateGold                     int
	MaxActiveClans                    int
	ReportMinRank                     int
	ReportTickets                     int
	VoteMinRank                       int
	DevOps                            bool
	BattleStrikes                     int
	TimeZone                          string
	Loc                               *time.Location
	PlaytimeEvents                    []PlaytimeEvent
}

func (c *Config) Now() time.Time {
	if c != nil && c.Loc != nil {
		return time.Now().In(c.Loc)
	}
	return time.Now().UTC()
}

func parseIni(text string) map[string]map[string]string {
	out := make(map[string]map[string]string)
	sec := ""
	for _, raw := range strings.Split(text, "\n") {
		line := strings.TrimSpace(strings.TrimSuffix(raw, "\r"))
		if line == "" || strings.HasPrefix(line, ";") || strings.HasPrefix(line, "#") {
			continue
		}
		if strings.HasPrefix(line, "[") && strings.HasSuffix(line, "]") {
			sec = line[1 : len(line)-1]
			if out[sec] == nil {
				out[sec] = make(map[string]string)
			}
			continue
		}
		if eq := strings.IndexByte(line, '='); eq > 0 {
			if out[sec] == nil {
				out[sec] = make(map[string]string)
			}
			k := strings.TrimSpace(line[:eq])
			v := strings.TrimSpace(line[eq+1:])
			out[sec][k] = v
		}
	}
	return out
}

func envOr(k, def string) string {
	if v, ok := os.LookupEnv(k); ok {
		return v
	}
	return def
}

func envInt(k string, def int) int {
	if v := strings.TrimSpace(os.Getenv(k)); v != "" {
		if n, err := strconv.Atoi(v); err == nil {
			return n
		}
	}
	return def
}

func envFloat(k string, def float64) float64 {
	if v := strings.TrimSpace(os.Getenv(k)); v != "" {
		if n, err := strconv.ParseFloat(v, 64); err == nil {
			return n
		}
	}
	return def
}

func Load() (*Config, error) {
	runtimeDir := envOr("PB_RUNTIME_DIR", filepath.Join("..", "PBLabs", "server", "runtime"))
	configDir := envOr("PB_CONFIG_DIR", filepath.Join(runtimeDir, "Config"))
	dataDir := envOr("PB_DATA_DIR", filepath.Join(runtimeDir, "Data"))

	ini := make(map[string]map[string]string)
	if rawIni, err := os.ReadFile(filepath.Join(configDir, "Settings.ini")); err == nil {
		ini = parseIni(string(rawIni))
	}
	iniGet := func(sec, k, def string) string {
		if m := ini[sec]; m != nil {
			if v, ok := m[k]; ok {
				return v
			}
		}
		return def
	}
	iniBool := func(sec, k string, def bool) bool {
		return strings.EqualFold(iniGet(sec, k, strconv.FormatBool(def)), "true")
	}
	iniInt := func(sec, k string, def int) int {
		if n, err := strconv.Atoi(iniGet(sec, k, strconv.Itoa(def))); err == nil {
			return n
		}
		return def
	}

	configID := iniInt("Server", "ConfigId", 1)
	srvCfg := ServerConfigJSON{ConfigID: configID, ClientVersion: "1.0", EnableMissions: true}
	if rawSC, err := os.ReadFile(filepath.Join(dataDir, "ServerConfig.json")); err == nil {
		var doc struct {
			Server []map[string]any `json:"Server"`
		}
		if json.Unmarshal(rawSC, &doc) == nil {
			for _, row := range doc.Server {
				cid := 0
				switch v := row["ConfigId"].(type) {
				case float64:
					cid = int(v)
				case string:
					cid, _ = strconv.Atoi(v)
				}
				if cid == configID {
					asBool := func(k string, def bool) bool {
						v, ok := row[k]
						if !ok {
							return def
						}
						switch t := v.(type) {
						case bool:
							return t
						case string:
							return strings.EqualFold(t, "true")
						default:
							return def
						}
					}
					asStr := func(k string) string {
						if v, ok := row[k].(string); ok {
							return v
						}
						return ""
					}
					srvCfg = ServerConfigJSON{
						ConfigID:       configID,
						ClientVersion:  asStr("ClientVersion"),
						AccessUFL:      asBool("AccessUFL", false),
						UserFileList:   asStr("UserFileList"),
						ChannelOnlyGM:  asBool("ChannelOnlyGM", false),
						EnableClan:     asBool("EnableClan", true),
						EnableTicket:   asBool("EnableTicket", true),
						EnableTags:     asBool("EnableTags", true),
						EnablePlaytime: asBool("EnablePlaytime", true),
						EnableMissions: asBool("EnableMissions", true),
					}
					break
				}
			}
		}
	}

	var ptEvents []PlaytimeEvent
	if rawPT, err := os.ReadFile(filepath.Join(dataDir, "Events", "Play.json")); err == nil {
		var doc struct {
			List struct {
				Event []PlaytimeEvent `json:"Event"`
			} `json:"List"`
		}
		if json.Unmarshal(rawPT, &doc) == nil {
			ptEvents = doc.List.Event
		}
	}

	var origins []string
	for _, s := range strings.Split(envOr("PB_WEB_ORIGINS", ""), ",") {
		if s = strings.TrimSpace(s); s != "" {
			origins = append(origins, s)
		}
	}
	var srvIDs []int
	for _, s := range strings.Split(envOr("PB_GAME_SERVER_IDS", ""), ",") {
		if n, err := strconv.Atoi(strings.TrimSpace(s)); err == nil && n >= 1 {
			srvIDs = append(srvIDs, n)
		}
	}

	dbHost := envOr("PB_DB_HOST", iniGet("Database", "Host", "127.0.0.1"))
	if dbHost == "localhost" {
		dbHost = "127.0.0.1"
	}
	dbPort := envInt("PB_DB_PORT", iniInt("Database", "Port", 5433))
	webPort := envInt("PB_WEB_PORT", envInt("PORT", 8090))

	tzName := strings.TrimSpace(envOr("PB_TZ", "UTC"))
	if tzName == "" {
		tzName = "UTC"
	}
	loc, err := time.LoadLocation(tzName)
	if err != nil {
		loc = time.UTC
		tzName = "UTC"
	}

	return &Config{
		RuntimeDir:                        runtimeDir,
		ConfigDir:                         configDir,
		DataDir:                           dataDir,
		DBURL:                             envOr("PB_DB_URL", ""),
		DBHost:                            dbHost,
		DBPort:                            dbPort,
		DBName:                            envOr("PB_DB_NAME", iniGet("Database", "Name", "pb")),
		DBUser:                            envOr("PB_DB_USER", iniGet("Database", "User", "postgres")),
		DBPass:                            envOr("PB_DB_PASS", iniGet("Database", "Pass", "postgres")),
		DBSSL:                             envOr("PB_DB_SSL", "") == "1",
		DBSSLStrict:                       envOr("PB_DB_SSL_STRICT", "") == "1",
		AuthHost:                          envOr("PB_TS_AUTH_HOST", "0.0.0.0"),
		AuthPort:                          envInt("PB_TS_AUTH_PORT", 39290),
		GameHost:                          envOr("PB_TS_GAME_HOST", "0.0.0.0"),
		GamePortBase:                      envInt("PB_TS_GAME_PORT_BASE", 39290),
		WebHost:                           envOr("PB_WEB_HOST", "0.0.0.0"),
		WebPort:                           webPort,
		WebOrigins:                        origins,
		TrustProxy:                        envOr("PB_TRUST_PROXY", "") == "1",
		NoTCP:                             envOr("PB_NO_TCP", "") == "1",
		IdleKickMin:                       envInt("PB_IDLE_KICK_MIN", 0),
		WebMsgBurst:                       envFloat("PB_WEB_MSG_BURST", 300),
		WebMsgPerSec:                      envFloat("PB_WEB_MSG_PER_SEC", 150),
		WebMaxConnPerIP:                   envInt("PB_WEB_MAX_CONN_PER_IP", 32),
		PktBurst:                          envFloat("PB_PKT_BURST", 60),
		PktPerSec:                         envFloat("PB_PKT_PER_SEC", 30),
		AdvertiseHost:                     envOr("PB_ADVERTISE_HOST", ""),
		TicketSecretRaw:                   envOr("PB_TICKET_SECRET", ""),
		GameServerIDs:                     srvIDs,
		NodeGateway:                       strings.TrimRight(envOr("PB_NODE_GATEWAY", ""), "/"),
		NodeID:                            envOr("PB_NODE_ID", ""),
		MatchDataPath:                     envOr("PB_MATCH_DATA", filepath.Join("..", "PBLabs", "src", "host", "data", "matchData.json")),
		TestMode:                          iniBool("Server", "Test", true),
		ThrottleSeconds:                   iniInt("Server", "ConnectionThrottleSeconds", 0),
		MinUserSize:                       iniInt("Essentials", "MinUserSize", 4),
		MaxUserSize:                       iniInt("Essentials", "MaxUserSize", 16),
		MinPassSize:                       iniInt("Essentials", "MinPassSize", 4),
		UpdateInterval:                    iniInt("Internal", "UpdateIntervalPlayersServer", 2),
		IntervalEnterRoomAfterKickSeconds: iniInt("Internal", "IntervalEnterRoomAfterKickSeconds", 30),
		Server:                            srvCfg,
		UDPType:                           iniInt("Others", "UdpType", 3),
		MatchPort:                         envInt("PB_MATCH_PORT", 40009),
		MaxExpReward:                      iniInt("Internal", "MaxExpReward", 1000),
		MaxGoldReward:                     iniInt("Internal", "MaxGoldReward", 1000),
		MaxCashReward:                     iniInt("Internal", "MaxCashReward", 1000),
		WinCashPerBattle:                  iniBool("Internal", "WinCashPerBattle", false),
		ShowCashReceiveWarn:               iniBool("Internal", "ShowCashReceiveWarn", false),
		MaxLatency:                        iniInt("Internal", "MaxLatency", 0),
		MaxRepeatLatency:                  iniInt("Internal", "MaxRepeatLatency", 0),
		MaxBuyItemDays:                    iniInt("Internal", "MaxBuyItemDays", 0),
		MaxBuyItemUnits:                   iniInt("Internal", "MaxBuyItemUnits", 0),
		MinCreateRank:                     iniInt("Internal", "MinCreateRank", 0),
		MinCreateGold:                     iniInt("Internal", "MinCreateGold", 0),
		MaxActiveClans:                    iniInt("Internal", "MaxActiveClans", 0),
		ReportMinRank:                     envInt("PB_REPORT_MIN_RANK", 3),
		ReportTickets:                     envInt("PB_REPORT_TICKETS", 3),
		VoteMinRank:                       envInt("PB_VOTE_MIN_RANK", 5),
		DevOps:                            envOr("PB_DEV_OPS", "") == "1",
		BattleStrikes:                     envInt("PB_BATTLE_STRIKES", 0),
		TimeZone:                          tzName,
		Loc:                               loc,
		PlaytimeEvents:                    ptEvents,
	}, nil
}
