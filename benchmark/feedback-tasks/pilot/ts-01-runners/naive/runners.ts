// Purpose: Choose a build runner for a queued job.
// Invariants: Each job takes one slot. Equal scores retain fleet order.
// Verify: node --test

export type Job = {
  project: string;
  platform: string;
  labels: string[];
  trusted: boolean;
};

export type Runner = {
  id: string;
  platform: string;
  labels: string[];
  slots: number;
  busy: number;
  online: boolean;
  isolated: boolean;
  cachedProjects: string[];
};

function freeSlots(runner: Runner): number {
  return runner.slots - runner.busy;
}

function hasCache(runner: Runner, job: Job): boolean {
  return runner.cachedProjects.includes(job.project);
}

export function selectRunner(job: Job, fleet: Runner[]): string | null {
  let best: string | null = null;
  let bestScore = -1;
  for (const runner of fleet) {
    if (!runner.online || freeSlots(runner) <= 0) {
      continue;
    }
    if (runner.platform !== job.platform) {
      continue;
    }
    if (!job.trusted && !runner.isolated) {
      continue;
    }

    let reserved = false;
    let allowed = false;
    for (const label of runner.labels) {
      if (label.startsWith("reserved:")) {
        reserved = true;
        const project = label.slice("reserved:".length);
        if (project !== "" && project === job.project) {
          allowed = true;
        }
      }
    }
    if (reserved && !allowed) {
      continue;
    }

    let matches = true;
    for (const label of job.labels) {
      if (!runner.labels.includes(label)) {
        matches = false;
        break;
      }
    }
    if (!matches) {
      continue;
    }

    let score = freeSlots(runner);
    if (job.trusted) {
      if (hasCache(runner, job)) {
        score += 5;
      }
      if (!runner.isolated) {
        score += 1;
      }
    } else if (hasCache(runner, job)) {
      score += 2;
    }
    if (score > bestScore) {
      best = runner.id;
      bestScore = score;
    }
  }
  return best;
}
