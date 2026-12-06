package pb

import (
	"encoding/json"
	"testing"
	"time"

	"github.com/gorilla/websocket"
)

func TestHandleFastTextPing(t *testing.T) {
	s := newBaseSession(SessionConfig{SessionID: 1}, nil)
	s.ws = &websocket.Conn{}
	oldActivity := time.Now().Add(-5 * time.Minute).UnixMilli()
	s.lastActivity.Store(oldActivity)

	if handleFastTextPing(s, []byte(`{"t":"enterTicket","ticket":"abc"}`)) {
		t.Fatal("expected non-ping message not to be handled as ping")
	}

	if !handleFastTextPing(s, []byte(`{"t":"ping","t0":1234.5}`)) {
		t.Fatal("expected ping message to be handled")
	}
	if s.lastActivity.Load() <= oldActivity {
		t.Fatal("expected lastActivity to be refreshed")
	}

	select {
	case msg := <-s.outCh:
		if msg.msgType != websocket.TextMessage {
			t.Fatalf("expected TextMessage, got %d", msg.msgType)
		}
		var out struct {
			T  string  `json:"t"`
			T0 float64 `json:"t0"`
		}
		if err := json.Unmarshal(msg.data, &out); err != nil {
			t.Fatalf("unmarshal pong: %v", err)
		}
		if out.T != "pong" || out.T0 != 1234.5 {
			t.Fatalf("unexpected pong payload: %+v", out)
		}
	default:
		t.Fatal("expected pong message enqueued on outCh")
	}
}
