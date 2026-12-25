// Command frame-netprobe is FRAME's optional network diagnostics helper.
//
// It speaks versioned JSON Lines IPC on standard input and standard output.
// It is not required for the basic operation of FRAME and is never part of the
// real-time media path.
package main

import (
	"bufio"
	"encoding/json"
	"flag"
	"fmt"
	"io"
	"net"
	"os"
	"strconv"
	"strings"
	"time"
)

const (
	serviceName     = "frame-netprobe"
	serviceVersion  = "0.1.0"
	protocolVersion = 1
	maxMessageBytes = 1 << 20 // 1 MiB
	defaultTimeout  = 1000    // milliseconds
	maxTimeout      = 10000   // milliseconds
)

// Wire error codes. Keep in sync with crates/frame-ipc and
// apps/desktop/src/contract.ts.
const (
	codeUnsupportedProtocolVersion = "unsupported_protocol_version"
	codeInvalidJSON                = "invalid_json"
	codeInvalidRequest             = "invalid_request"
	codeUnknownMethod              = "unknown_method"
	codeInvalidParams              = "invalid_params"
	codeInternalError              = "internal_error"
)

type request struct {
	ProtocolVersion uint32          `json:"protocol_version"`
	ID              uint32          `json:"id"`
	Method          string          `json:"method"`
	Params          json.RawMessage `json:"params"`
}

type errorBody struct {
	Code    string `json:"code"`
	Message string `json:"message"`
}

type response struct {
	ProtocolVersion uint32          `json:"protocol_version"`
	ID              uint32          `json:"id"`
	OK              bool            `json:"ok"`
	Result          json.RawMessage `json:"result,omitempty"`
	Error           *errorBody      `json:"error,omitempty"`
}

type pingParams struct {
	Nonce string `json:"nonce"`
}

type pingResult struct {
	Nonce   string `json:"nonce"`
	Service string `json:"service"`
	Version string `json:"version"`
}

type tcpCheckParams struct {
	Address   string  `json:"address"`
	Port      uint16  `json:"port"`
	TimeoutMS *uint32 `json:"timeout_ms,omitempty"`
}

type tcpCheckResult struct {
	Reachable bool   `json:"reachable"`
	Error     string `json:"error,omitempty"`
}

func errorResponse(id uint32, code, message string) response {
	return response{
		ProtocolVersion: protocolVersion,
		ID:              id,
		OK:              false,
		Error:           &errorBody{Code: code, Message: message},
	}
}

func successResponse(id uint32, result any) response {
	encoded, err := json.Marshal(result)
	if err != nil {
		return errorResponse(id, codeInternalError, "could not encode result")
	}
	return response{
		ProtocolVersion: protocolVersion,
		ID:              id,
		OK:              true,
		Result:          encoded,
	}
}

func handleRequest(line []byte) response {
	var req request
	if err := json.Unmarshal(line, &req); err != nil {
		return errorResponse(0, codeInvalidJSON, "request must be a JSON object")
	}
	if req.ProtocolVersion != protocolVersion {
		return errorResponse(
			req.ID,
			codeUnsupportedProtocolVersion,
			fmt.Sprintf(
				"protocol_version %d is not supported; expected %d",
				req.ProtocolVersion,
				protocolVersion,
			),
		)
	}
	if strings.TrimSpace(req.Method) == "" {
		return errorResponse(req.ID, codeInvalidRequest, "method is required")
	}
	switch req.Method {
	case "netprobe.ping":
		return handlePing(req)
	case "netprobe.tcp_check":
		return handleTCPCheck(req)
	default:
		return errorResponse(req.ID, codeUnknownMethod, fmt.Sprintf("unknown method %q", req.Method))
	}
}

func handlePing(req request) response {
	var params pingParams
	if len(req.Params) > 0 && string(req.Params) != "null" {
		if err := json.Unmarshal(req.Params, &params); err != nil {
			return errorResponse(
				req.ID,
				codeInvalidParams,
				"params must be an object with a string nonce",
			)
		}
	}
	return successResponse(req.ID, pingResult{
		Nonce:   params.Nonce,
		Service: serviceName,
		Version: serviceVersion,
	})
}

func handleTCPCheck(req request) response {
	var params tcpCheckParams
	if err := json.Unmarshal(req.Params, &params); err != nil {
		return errorResponse(
			req.ID,
			codeInvalidParams,
			"params must contain address (string), port (1-65535), and optional timeout_ms",
		)
	}
	address := strings.TrimSpace(params.Address)
	if address == "" || strings.ContainsAny(address, "\x00\r\n") {
		return errorResponse(req.ID, codeInvalidParams, "address must be a non-empty host or IP address")
	}
	if params.Port == 0 {
		return errorResponse(req.ID, codeInvalidParams, "port must be between 1 and 65535")
	}
	timeoutMS := uint32(defaultTimeout)
	if params.TimeoutMS != nil {
		timeoutMS = *params.TimeoutMS
	}
	if timeoutMS == 0 || timeoutMS > maxTimeout {
		return errorResponse(
			req.ID,
			codeInvalidParams,
			fmt.Sprintf("timeout_ms must be between 1 and %d", maxTimeout),
		)
	}

	target := net.JoinHostPort(address, strconv.Itoa(int(params.Port)))
	conn, err := net.DialTimeout("tcp", target, time.Duration(timeoutMS)*time.Millisecond)
	if err != nil {
		return successResponse(req.ID, tcpCheckResult{Reachable: false, Error: err.Error()})
	}
	_ = conn.Close()
	return successResponse(req.ID, tcpCheckResult{Reachable: true})
}

func run(r io.Reader, w io.Writer) error {
	scanner := bufio.NewScanner(r)
	scanner.Buffer(make([]byte, 64*1024), maxMessageBytes)
	writer := bufio.NewWriter(w)

	for scanner.Scan() {
		line := strings.TrimSpace(scanner.Text())
		if line == "" {
			continue
		}
		payload, err := json.Marshal(handleRequest([]byte(line)))
		if err != nil {
			return err
		}
		if _, err := writer.Write(payload); err != nil {
			return err
		}
		if err := writer.WriteByte('\n'); err != nil {
			return err
		}
		if err := writer.Flush(); err != nil {
			return err
		}
	}
	if err := scanner.Err(); err != nil {
		return err
	}
	return nil
}

func main() {
	showVersion := flag.Bool("version", false, "print version and exit")
	flag.Parse()
	if *showVersion {
		fmt.Printf("%s %s\n", serviceName, serviceVersion)
		return
	}
	if err := run(os.Stdin, os.Stdout); err != nil {
		fmt.Fprintf(os.Stderr, "%s: %v\n", serviceName, err)
		os.Exit(1)
	}
}
