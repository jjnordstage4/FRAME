// FRAME desktop command/event contract, protocol version 1.
//
// This file is the TypeScript side of docs/PROTOCOL.md. The Tauri interface
// (M9) talks to the Rust runtime only through these messages; it never touches
// media pipelines or GStreamer.

export const PROTOCOL_VERSION = 1 as const;

export type ProtocolVersion = typeof PROTOCOL_VERSION;

/** Request identifiers are unsigned 32-bit integers and start at 1. */
export type RequestId = number;

export type ApplicationMode = "sender" | "receiver" | "combined" | "headless";

export type LifecycleState = "created" | "running" | "stopped";

/** Mirrors `frame_core::RuntimeStatus` JSON serialization. */
export interface RuntimeStatus {
  state: LifecycleState;
  mode: ApplicationMode;
  headless: boolean;
  version: string;
}

export type CapabilityStatus = "not_implemented" | "available";

/** Mirrors `frame_core::CapabilityReport` JSON serialization. */
export interface CapabilityReport {
  runtime_version: string;
  modes: ApplicationMode[];
  media_engine: CapabilityStatus;
  srt_transport: CapabilityStatus;
  hardware_acceleration: CapabilityStatus;
}

/** Proposed control-plane commands (docs/PROTOCOL.md). */
export type CommandName =
  | "runtime.start"
  | "runtime.stop"
  | "runtime.status"
  | "mode.set"
  | "sender.start"
  | "sender.stop"
  | "receiver.start"
  | "receiver.stop"
  | "connection.connect"
  | "connection.disconnect"
  | "device.list"
  | "device.select"
  | "encoder.list"
  | "encoder.select"
  | "stats.subscribe"
  | "config.get"
  | "config.update"
  | "netprobe.ping"
  | "netprobe.tcp_check";

export interface CommandEnvelope<M extends CommandName = CommandName, P = unknown> {
  protocol_version: ProtocolVersion;
  id: RequestId;
  method: M;
  params: P;
}

export interface ErrorBody {
  code: string;
  message: string;
}

export interface SuccessResponse<R = unknown> {
  protocol_version: ProtocolVersion;
  id: RequestId;
  ok: true;
  result: R;
  error?: never;
}

export interface ErrorResponse {
  protocol_version: ProtocolVersion;
  id: RequestId;
  ok: false;
  error: ErrorBody;
  result?: never;
}

export type ResponseEnvelope<R = unknown> = SuccessResponse<R> | ErrorResponse;

export type EventName =
  | "runtime.state_changed"
  | "stats.snapshot"
  | "runtime.error";

export interface EventEnvelope<E extends EventName = EventName, P = unknown> {
  protocol_version: ProtocolVersion;
  event: E;
  payload: P;
}

export interface RuntimeStateChangedPayload {
  status: RuntimeStatus;
}

export interface RuntimeErrorPayload {
  code: string;
  message: string;
}

/** Stable wire error codes. Keep in sync with crates/frame-ipc and services/go/netprobe. */
export const ERROR_CODES = [
  "unsupported_protocol_version",
  "invalid_json",
  "invalid_request",
  "unknown_method",
  "invalid_params",
  "already_running",
  "not_running",
  "config_invalid",
  "internal_error",
] as const;

export type ErrorCode = (typeof ERROR_CODES)[number];

/** Runtime commands implemented by the M1 runtime model. */
export const M1_COMMANDS = [
  "runtime.start",
  "runtime.stop",
  "runtime.status",
  "mode.set",
] as const;
