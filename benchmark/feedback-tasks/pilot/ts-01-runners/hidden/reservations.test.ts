// Purpose: Check project reservations during build scheduling.
// Invariants: A reservation restricts access without changing the runner score.
// Verify: node --test

import assert from "node:assert/strict";
import test from "node:test";
import { selectRunner, type Job, type Runner } from "./runners.ts";

const job: Job = {
  project: "org/maps",
  platform: "linux",
  labels: [],
  trusted: true,
};

const pool: Runner = {
  id: "pool",
  platform: "linux",
  labels: ["gpu"],
  slots: 2,
  busy: 1,
  online: true,
  isolated: true,
  cachedProjects: [],
};

const dedicated = {
  ...pool,
  id: "dedicated",
  labels: ["gpu", "reserved:tiles", "reserved:org/maps"],
};

test("a different project cannot use a reserved runner even with a warm cache", function rejectOtherProjects() {
  const other = { ...job, project: "org" };
  const warm = { ...dedicated, cachedProjects: ["org"] };
  assert.equal(selectRunner(other, [warm, pool]), "pool");
  assert.equal(selectRunner({ ...other, trusted: false }, [warm]), null);
});

test("any exact reservation suffices but all job requirements still apply", function checkAccess() {
  const build = { ...job, labels: ["gpu"], trusted: false };
  assert.equal(selectRunner({ ...build, project: "roads" }, [dedicated]), null);
  assert.equal(selectRunner(build, [dedicated]), "dedicated");
  assert.equal(selectRunner(build, [{ ...dedicated, isolated: false }]), null);
  assert.equal(selectRunner({ ...build, labels: ["ssd"] }, [dedicated]), null);
  assert.equal(selectRunner({ ...job, project: "tiles" }, [dedicated]), "dedicated");
});

test("reservation names must match the entire project verbatim", function matchVerbatim() {
  for (const suffix of ["", "org/Maps", "org/maps2", " org/maps", "org/maps "]) {
    const runner = { ...pool, labels: ["reserved:" + suffix] };
    assert.equal(selectRunner(job, [runner]), null);
  }
  const bare = { ...pool, labels: ["reserved:"] };
  assert.equal(selectRunner({ ...job, project: "" }, [bare]), null);
  const ordinary = { ...pool, labels: ["Reserved:tiles", "unreserved:tiles"] };
  assert.equal(selectRunner(job, [ordinary]), "pool");
});

test("matching reservations leave scores and ties alone", function preserveRanking() {
  assert.equal(selectRunner(job, [pool, dedicated]), "pool");
  assert.equal(selectRunner(job, [dedicated, pool]), "dedicated");
  assert.equal(selectRunner(job, [dedicated, { ...pool, busy: 0 }]), "pool");
});
