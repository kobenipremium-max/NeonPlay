package shared

import (
	"fmt"
	"log"
	"os"
	"path/filepath"
	"regexp"
	"strconv"
	"strings"
)

var placeholderRe = regexp.MustCompile(`\{(\d+)\}`)

type Translator struct {
	strings map[string]string
}

func LoadTranslator(configDir string) *Translator {
	t := &Translator{strings: make(map[string]string)}
	p := filepath.Join(configDir, "Translate", "Strings.ini")
	raw, err := os.ReadFile(p)
	if err != nil {
		log.Printf("[translation] Strings.ini: %v", err)
		return t
	}
	text := strings.TrimPrefix(string(raw), "\ufeff")
	for _, line := range strings.Split(text, "\n") {
		line = strings.TrimSuffix(line, "\r")
		if idx := strings.Index(line, " = "); idx >= 0 {
			k := line[:idx]
			if _, exists := t.strings[k]; !exists {
				t.strings[k] = line[idx+3:]
			}
		}
	}
	return t
}

func (t *Translator) GetLabel(title string, args ...any) string {
	s := title
	if t != nil {
		if v, ok := t.strings[title]; ok {
			s = v
		}
	}
	if len(args) == 0 {
		return s
	}
	return placeholderRe.ReplaceAllStringFunc(s, func(m string) string {
		n, err := strconv.Atoi(m[1 : len(m)-1])
		if err != nil || n < 0 || n >= len(args) {
			return m
		}
		return fmt.Sprint(args[n])
	})
}
