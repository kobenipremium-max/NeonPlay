package game

import (
	"os"
	"path/filepath"
	"strings"
	"sync"
	"unicode"
	"unicode/utf8"

	"golang.org/x/text/unicode/norm"
)

const GMMark = "\x01GM"

var PlayerHelp = []string{
	"Comandos: /w <nick> <texto> sussurro, /r <texto> responde, /ping, /bloquear <nick>, /desbloquear <nick>.",
	"/denunciar <nick> <hack|chat> [detalhe], /votekick <nick> <hack|chat> (batalha), /votelider [nick], /sim, /nao, /bug.",
	"Apelido com espaço: entre \"aspas\". Basta o começo do apelido se for único na sala.",
}

func CleanChatText(s string) string {
	var b strings.Builder
	b.Grow(len(s))
	lastSpace := false
	for _, r := range s {
		if r <= 0x1f || (r >= 0x7f && r <= 0x9f) || (r >= 0x200b && r <= 0x200f) ||
			r == 0x2028 || r == 0x2029 || (r >= 0x202a && r <= 0x202e) ||
			(r >= 0x2060 && r <= 0x2064) || (r >= 0x2066 && r <= 0x2069) || r == 0xfeff {
			r = ' '
		}
		if unicode.IsSpace(r) {
			if b.Len() > 0 && !lastSpace {
				b.WriteByte(' ')
				lastSpace = true
			}
			continue
		}
		lastSpace = false
		b.WriteRune(r)
	}
	return strings.TrimRight(b.String(), " ")
}

type Token struct {
	Value string
	Start int
	End   int
}

func Tokenize(s string) []Token {
	var out []Token
	i := 0
	for i < len(s) {
		if s[i] == ' ' {
			i++
			continue
		}
		start := i
		if s[i] == '"' {
			rel := strings.IndexByte(s[i+1:], '"')
			if rel < 0 {
				out = append(out, Token{Value: s[i+1:], Start: start, End: len(s)})
				i = len(s)
			} else {
				closeIdx := i + 1 + rel
				out = append(out, Token{Value: s[i+1 : closeIdx], Start: start, End: closeIdx + 1})
				i = closeIdx + 1
			}
		} else {
			for i < len(s) && s[i] != ' ' {
				i++
			}
			out = append(out, Token{Value: s[start:i], Start: start, End: i})
		}
	}
	return out
}

func foldRunes(s string) []rune {
	runes := []rune(s)
	out := make([]rune, len(runes))
	for i, r := range runes {
		dec := norm.NFD.String(string(r))
		first, _ := utf8.DecodeRuneInString(dec)
		out[i] = unicode.ToLower(first)
	}
	return out
}

func foldString(s string) string {
	return string(foldRunes(s))
}

func isWordRune(r rune) bool {
	return unicode.IsLetter(r) || unicode.IsNumber(r)
}

type ChatFilter struct {
	mu    sync.RWMutex
	words [][]rune
}

func NewChatFilter() *ChatFilter {
	return &ChatFilter{}
}

func (cf *ChatFilter) Load(configDir string) {
	p := filepath.Join(configDir, "Filters", "Chat.txt")
	raw, err := os.ReadFile(p)
	if err != nil {
		cf.Set(nil)
		return
	}
	var list []string
	for _, line := range strings.Split(string(raw), "\n") {
		t := strings.TrimSpace(strings.TrimSuffix(line, "\r"))
		if t != "" && !strings.HasPrefix(t, "#") {
			list = append(list, t)
		}
	}
	cf.Set(list)
}

func (cf *ChatFilter) Set(list []string) {
	words := make([][]rune, 0, len(list))
	for _, item := range list {
		fr := foldRunes(item)
		if len(fr) > 0 {
			words = append(words, fr)
		}
	}
	cf.mu.Lock()
	cf.words = words
	cf.mu.Unlock()
}

func (cf *ChatFilter) FilterText(text string) string {
	cf.mu.RLock()
	words := cf.words
	cf.mu.RUnlock()
	if len(words) == 0 {
		return text
	}
	orig := []rune(text)
	folded := foldRunes(text)
	for _, w := range words {
		wl := len(w)
		for i := 0; i+wl <= len(folded); i++ {
			match := true
			for k := 0; k < wl; k++ {
				if folded[i+k] != w[k] {
					match = false
					break
				}
			}
			if !match {
				continue
			}
			if (i > 0 && isWordRune(folded[i-1])) || (i+wl < len(folded) && isWordRune(folded[i+wl])) {
				continue
			}
			for k := i; k < i+wl; k++ {
				orig[k] = '*'
			}
		}
	}
	return string(orig)
}

const (
	FloodWindowMs = 5000
	FloodMax      = 5
	FloodMuteMs   = 60000
)

type FloodState struct {
	mu         sync.Mutex
	hits       []int64
	mutedUntil int64
	lastNotice int64
}

type FloodResult struct {
	OK        bool
	JustMuted bool
	MutedFor  int
	Notice    bool
}

func (fs *FloodState) Check(nowMs int64) FloodResult {
	fs.mu.Lock()
	defer fs.mu.Unlock()
	if fs.mutedUntil > nowMs {
		notice := nowMs-fs.lastNotice >= FloodWindowMs
		if notice {
			fs.lastNotice = nowMs
		}
		sec := int((fs.mutedUntil - nowMs + 999) / 1000)
		return FloodResult{OK: false, MutedFor: sec, Notice: notice}
	}
	cut := nowMs - FloodWindowMs
	kept := fs.hits[:0]
	for _, t := range fs.hits {
		if t > cut {
			kept = append(kept, t)
		}
	}
	fs.hits = append(kept, nowMs)
	if len(fs.hits) > FloodMax {
		fs.hits = nil
		fs.mutedUntil = nowMs + FloodMuteMs
		fs.lastNotice = nowMs
		return FloodResult{OK: false, JustMuted: true, MutedFor: FloodMuteMs / 1000, Notice: true}
	}
	return FloodResult{OK: true}
}

const RingSize = 50

type ChatLine struct {
	T    int64
	Slot int
	Nick string
	Type int
	Text string
}

func RingPush(r *RoomModel, line ChatLine) {
	if r == nil {
		return
	}
	r.ChatRing = append(r.ChatRing, line)
	if len(r.ChatRing) > RingSize {
		r.ChatRing = r.ChatRing[len(r.ChatRing)-RingSize:]
	}
}

func RingLines(r *RoomModel, n int) []ChatLine {
	if r == nil || len(r.ChatRing) == 0 {
		return nil
	}
	if n <= 0 || n >= len(r.ChatRing) {
		return append([]ChatLine(nil), r.ChatRing...)
	}
	return append([]ChatLine(nil), r.ChatRing[len(r.ChatRing)-n:]...)
}
