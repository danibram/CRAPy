// Purpose: Check fleet eligibility and runner scores.
// Invariants: Cache bonuses depend on trust. Fleet order breaks ties.
// Verify: node --test

import assert from "node:assert/strict";
import test from "node:test";
import { selectRunner, type Job, type Runner } from "./runners.ts";

const job: Job = {
  project: "maps",
  platform: "linux",
  labels: ["arm", "gpu"],
  trusted: true,
};

const runner: Runner = {
  id: "east",
  platform: "linux",
  labels: ["gpu", "arm", "ssd"],
  slots: 4,
  busy: 3,
  online: true,
  isolated: true,
  cachedProjects: [],
};

test("a runner needs capacity, the right platform and every requested label", function checkCapacityAndLabels() {
  assert.equal(selectRunner(job, []), null);
  assert.equal(selectRunner(job, [
    { ...runner, online: false },
    { ...runner, busy: 4 },
    { ...runner, busy: 5 },
    { ...runner, platform: "mac" },
    { ...runner, labels: ["arm"] },
  ]), null);
  assert.equal(selectRunner(job, [runner]), "east");
});

test("untrusted jobs require isolation even when a shared runner has more slots", function requireIsolation() {
  const shared = { ...runner, id: "west", isolated: false, busy: 0 };
  assert.equal(selectRunner({ ...job, trusted: false }, [shared, runner]), "east");
  assert.equal(selectRunner(job, [shared, runner]), "west");
});

test("a warm cache adds five slots for trusted jobs and two for untrusted jobs", function weightCache() {
  const warm = { ...runner, cachedProjects: ["maps"] };
  const idle = { ...runner, id: "west", busy: 0, cachedProjects: ["tiles"] };
  assert.equal(selectRunner(job, [idle, warm]), "east");
  assert.equal(selectRunner({ ...job, trusted: false }, [idle, warm]), "west");
  const trustedTie = { ...idle, slots: 6 };
  assert.equal(selectRunner(job, [trustedTie, warm]), "west");
  assert.equal(selectRunner(job, [warm, trustedTie]), "east");
  const tie = { ...idle, slots: 3 };
  assert.equal(selectRunner({ ...job, trusted: false }, [warm, tie]), "east");
  assert.equal(selectRunner({ ...job, trusted: false }, [tie, warm]), "west");
});

test("trusted jobs prefer shared runners by one point", function preferShared() {
  const shared = { ...runner, id: "west", isolated: false };
  assert.equal(selectRunner(job, [runner, shared]), "west");
  assert.equal(selectRunner(job, [{ ...runner, busy: 2 }, shared]), "east");
});
