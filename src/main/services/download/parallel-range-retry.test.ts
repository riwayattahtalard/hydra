import assert from "node:assert/strict";
import { test } from "node:test";

import {
  getRangeLocalRetryDelayMs,
  ParallelRangeHttpStatusError,
  ParallelRangeUnsupportedError,
  RANGE_LOCAL_RETRY_LIMIT,
} from "./parallel-range-download.js";

test("a 503 range retries on its own, honouring Retry-After", () => {
  const error = new ParallelRangeHttpStatusError(503, "5");
  assert.equal(getRangeLocalRetryDelayMs(error, 0, 0), 5_000);
});

test("without Retry-After the delay backs off and stops at the limit", () => {
  const error = new ParallelRangeHttpStatusError(503, null);
  assert.equal(getRangeLocalRetryDelayMs(error, 0), 2_000);
  assert.equal(getRangeLocalRetryDelayMs(error, 1), 4_000);
  assert.equal(getRangeLocalRetryDelayMs(error, RANGE_LOCAL_RETRY_LIMIT), null);
});

test("a short range body retries locally", () => {
  const error = Object.assign(new Error("short"), { retryable: true });
  assert.equal(getRangeLocalRetryDelayMs(error, 0), 2_000);
});

test("non-transient errors still stop every connection", () => {
  assert.equal(
    getRangeLocalRetryDelayMs(new ParallelRangeHttpStatusError(404, null), 0),
    null
  );
  assert.equal(
    getRangeLocalRetryDelayMs(new ParallelRangeUnsupportedError("no"), 0),
    null
  );
  assert.equal(getRangeLocalRetryDelayMs(new Error("disk full"), 0), null);
});
