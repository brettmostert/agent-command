// Scheduled jobs, as the page shows them (Jobs.swift).
import type { Job, Session } from "./wire.gen";

export type JobState = "scheduled" | "paused" | "failing" | "finished" | "never";

export function jobState(j: Job): JobState {
  if (j.paused) return "paused";
  if (j.last_run?.result === "failed") return "failing";
  if (!j.next_run) return j.last_run ? "finished" : "never";
  return "scheduled";
}

/** Said of a session a job started, undefined for any other. */
export function scheduledNote(s: Session, jobs: Job[]): string | undefined {
  if (!s.job_id) return undefined;
  const job = jobs.find((j) => j.id === s.job_id);
  return job ? `Started by the scheduled job “${job.name}”` : "Started by a scheduled job";
}
