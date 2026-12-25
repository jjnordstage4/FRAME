package main

import (
	"bufio"
	"bytes"
	"encoding/json"
	"net"
	"strconv"
	"strings"
	"testing"
)

func decodeResponse(t *testing.T, data []byte) response {
	t.Helper()
	var resp response
	if err := json.Unmarshal(data, &resp); err != nil {
		t.Fatalf("decode response %q: %v", data, err)
	}
	return resp
}

func TestPing(t *testing.T) {
	resp := handleRequest([]byte(`{"protocol_version":1,"id":7,"method":"netprobe.ping","params":{"nonce":"abc"}}`))
	if !resp.OK || resp.ID != 7 || resp.ProtocolVersion != protocolVersion {
		t.Fatalf("unexpected envelope: %+v", resp)
	}
	var result pingResult
	if err := json.Unmarshal(resp.Result, &result); err != nil {
		t.Fatalf("decode result: %v", err)
	}
	if result.Nonce != "abc" || result.Service != serviceName || result.Version != serviceVersion {
		t.Fatalf("unexpected result: %+v", result)
	}
}

func TestProtocolErrors(t *testing.T) {
	cases := []struct {
		name string
		line string
		code string
	}{
		{"invalid json", `not json`, codeInvalidJSON},
		{"protocol version", `{"protocol_version":2,"id":3,"method":"netprobe.ping","params":{}}`, codeUnsupportedProtocolVersion},
		{"missing method", `{"protocol_version":1,"id":4,"method":""}`, codeInvalidRequest},
		{"unknown method", `{"protocol_version":1,"id":5,"method":"netprobe.nope"}`, codeUnknownMethod},
		{"invalid ping params", `{"protocol_version":1,"id":6,"method":"netprobe.ping","params":[]}`, codeInvalidParams},
		{"zero port", `{"protocol_version":1,"id":7,"method":"netprobe.tcp_check","params":{"address":"127.0.0.1","port":0}}`, codeInvalidParams},
		{"zero timeout", `{"protocol_version":1,"id":8,"method":"netprobe.tcp_check","params":{"address":"127.0.0.1","port":9,"timeout_ms":0}}`, codeInvalidParams},
	}
	for _, tc := range cases {
		t.Run(tc.name, func(t *testing.T) {
			resp := handleRequest([]byte(tc.line))
			if resp.OK || resp.Error == nil || resp.Error.Code != tc.code {
				t.Fatalf("want error %q, got %+v", tc.code, resp)
			}
			if resp.ProtocolVersion != protocolVersion {
				t.Fatalf("response protocol version = %d", resp.ProtocolVersion)
			}
		})
	}
}

func TestTCPCheckReachable(t *testing.T) {
	listener, err := net.Listen("tcp", "127.0.0.1:0")
	if err != nil {
		t.Fatalf("listen: %v", err)
	}
	defer listener.Close()
	port := listener.Addr().(*net.TCPAddr).Port
	line := `{"protocol_version":1,"id":9,"method":"netprobe.tcp_check","params":{"address":"127.0.0.1","port":` +
		strconv.Itoa(port) + `,"timeout_ms":1000}}`
	resp := handleRequest([]byte(line))
	if !resp.OK {
		t.Fatalf("tcp_check failed: %+v", resp)
	}
	var result tcpCheckResult
	if err := json.Unmarshal(resp.Result, &result); err != nil {
		t.Fatalf("decode result: %v", err)
	}
	if !result.Reachable {
		t.Fatalf("expected reachable, got %+v", result)
	}
}

func TestRunProcessesMultipleLines(t *testing.T) {
	input := strings.Join([]string{
		`{"protocol_version":1,"id":1,"method":"netprobe.ping","params":{"nonce":"one"}}`,
		`{"protocol_version":1,"id":2,"method":"netprobe.ping","params":{"nonce":"two"}}`,
	}, "\n") + "\n"
	var out bytes.Buffer
	if err := run(strings.NewReader(input), &out); err != nil {
		t.Fatalf("run: %v", err)
	}
	scanner := bufio.NewScanner(&out)
	count := 0
	for scanner.Scan() {
		resp := decodeResponse(t, scanner.Bytes())
		count++
		if !resp.OK || resp.ID != uint32(count) {
			t.Fatalf("unexpected response: %+v", resp)
		}
	}
	if err := scanner.Err(); err != nil {
		t.Fatalf("scan: %v", err)
	}
	if count != 2 {
		t.Fatalf("got %d responses, want 2", count)
	}
}
