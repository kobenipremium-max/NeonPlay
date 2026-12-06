package shared

import (
	"fmt"
	"regexp"
	"strconv"
	"strings"
	"time"

	"pb-go/internal/config"
)

var fmtTokenRe = regexp.MustCompile(`yyyy|yy|MM|dd|HH|mm|ss`)

// FmtDate formats t with .NET-style tokens (yyyy, yy, MM, dd, HH, mm, ss).
func FmtDate(t time.Time, format string) string {
	return fmtTokenRe.ReplaceAllStringFunc(format, func(tok string) string {
		switch tok {
		case "yyyy":
			return fmt.Sprintf("%04d", t.Year())
		case "yy":
			return fmt.Sprintf("%02d", t.Year()%100)
		case "MM":
			return fmt.Sprintf("%02d", int(t.Month()))
		case "dd":
			return fmt.Sprintf("%02d", t.Day())
		case "HH":
			return fmt.Sprintf("%02d", t.Hour())
		case "mm":
			return fmt.Sprintf("%02d", t.Minute())
		default:
			return fmt.Sprintf("%02d", t.Second())
		}
	})
}

// NowNum returns DateTimeUtil.Now(format) parsed as uint32.
func NowNum(t time.Time, format string) uint32 {
	n, _ := strconv.ParseUint(FmtDate(t, format), 10, 32)
	return uint32(n)
}

// NowNum64 returns DateTimeUtil.Now(format) parsed as int64 (safe for yyMMddHHmm past year 2042).
func NowNum64(t time.Time, format string) int64 {
	n, _ := strconv.ParseInt(FmtDate(t, format), 10, 64)
	return n
}

// MinDate returns .NET's new DateTime() (0001-01-01 00:00:00 in loc).
func MinDate(loc *time.Location) time.Time {
	if loc == nil {
		loc = time.UTC
	}
	return time.Date(1, time.January, 1, 0, 0, 0, 0, loc)
}

// ConvertDate parses "yyMMddHHmm" or "yyMMdd" (shorter than 6 chars -> "101010"); invalid -> MinDate.
func ConvertDate(s string, loc *time.Location) time.Time {
	if loc == nil {
		loc = time.UTC
	}
	v := strings.TrimSpace(s)
	if len(v) < 6 {
		v = "101010"
	}
	if len(v) != 10 && len(v) != 6 {
		return MinDate(loc)
	}
	for i := 0; i < len(v); i++ {
		if v[i] < '0' || v[i] > '9' {
			return MinDate(loc)
		}
	}
	two := func(i int) int {
		n, _ := strconv.Atoi(v[i : i+2])
		return n
	}
	yy := two(0)
	y := 2000 + yy
	if yy >= 50 {
		y = 1900 + yy
	}
	mo := two(2)
	da := two(4)
	h, mi := 0, 0
	if len(v) == 10 {
		h = two(6)
		mi = two(8)
	}
	if h >= 24 || mi >= 60 {
		return MinDate(loc)
	}
	d := time.Date(y, time.Month(mo), da, h, mi, 0, 0, loc)
	if d.Year() == y && int(d.Month()) == mo && d.Day() == da && d.Hour() == h && d.Minute() == mi {
		return d
	}
	return MinDate(loc)
}

// YYMMDD0000 formats t as integer yyMMdd0000.
func YYMMDD0000(t time.Time) uint32 {
	return uint32((t.Year()%100)*100000000 + int(t.Month())*1000000 + t.Day()*10000)
}

// RunningPlaytimeEvent mirrors EventPlaytimeXML.GetRunningEvent.
func RunningPlaytimeEvent(events []config.PlaytimeEvent, now time.Time) *config.PlaytimeEvent {
	date := int(YYMMDD0000(now))
	var active *config.PlaytimeEvent
	for i := range events {
		e := &events[i]
		b := (e.Begin / 10000) * 10000
		en := (e.Ended / 10000) * 10000
		if b <= date && date < en && (active == nil || (e.Priority && !active.Priority)) {
			active = e
			if e.Priority {
				break
			}
		}
	}
	return active
}
