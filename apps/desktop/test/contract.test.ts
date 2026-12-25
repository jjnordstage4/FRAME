import test from "node:test";
import assert from "node:assert/strict";

import {
  ERROR_CODES,
  M1_COMMANDS,
  PROTOCOL_VERSION,
  type CapabilityReport,
  type CommandEnvelope,
  type EventEnvelope,
  type ResponseEnvelope,
  type RuntimeStatus,
} from "../src/contract.ts";

const status: RuntimeStatus = {
  state: "created",
  mode: "receiver",
  headless: false,
  version: "0.1.0",
};

const capabilities: CapabilityReport = {
  runtime_version: "0.1.0",
  modes: ["sender", "receiver", "combined", "headless"],
  media_engine: "not_implemented",
  srt_transport: "not_implemented",
  hardware_acceleration: "not_implemented",
};

test("protocol version is one", () => {
  assert.equal(PROTOCOL_VERSION, 1);
});

test("runtime status and capability JSON match the Rust serialization shape", () => {
  const roundTrippedStatus: RuntimeStatus = JSON.parse(JSON.stringify(status));
  assert.deepEqual(roundTrippedStatus, {
    state: "created",
    mode: "receiver",
    headless: false,
    version: "0.1.0",
  });

  const roundTrippedCapabilities: CapabilityReport = JSON.parse(
    JSON.stringify(capabilities),
  );
  assert.deepEqual(Object.keys(roundTrippedCapabilities).sort(), [
    "hardware_acceleration",
    "media_engine",
    "modes",
    "runtime_version",
    "srt_transport",
  ]);
});

test("command envelope round-trips", () => {
  const command: CommandEnvelope<"runtime.status", Record<string, never>> = {
    protocol_version: 1,
    id: 1,
    method: "runtime.status",
    params: {},
  };
  assert.deepEqual(JSON.parse(JSON.stringify(command)), {
    protocol_version: 1,
    id: 1,
    method: "runtime.status",
    params: {},
  });
});

test("success and error responses are distinguishable", () => {
  const success: ResponseEnvelope<RuntimeStatus> = {
    protocol_version: 1,
    id: 2,
    ok: true,
    result: status,
  };
  const failure: ResponseEnvelope = {
    protocol_version: 1,
    id: 2,
    ok: false,
    error: { code: "not_running", message: "runtime is not running" },
  };
  assert.equal(success.ok, true);
  assert.equal(failure.ok, false);
  assert.equal(failure.error.code, "not_running");
});

test("event envelope round-trips", () => {
  const event: EventEnvelope<"runtime.state_changed", { status: RuntimeStatus }> = {
    protocol_version: 1,
    event: "runtime.state_changed",
    payload: { status },
  };
  const parsed = JSON.parse(JSON.stringify(event));
  assert.deepEqual(parsed.payload.status, status);
});

test("error codes and M1 commands are stable", () => {
  assert.ok(ERROR_CODES.includes("invalid_params"));
  assert.deepEqual([...M1_COMMANDS], [
    "runtime.start",
    "runtime.stop",
    "runtime.status",
    "mode.set",
  ]);
});
