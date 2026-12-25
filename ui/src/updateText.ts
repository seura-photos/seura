// What the Library's update notice and Settings say (SET-4; wireframes,
// sections 2 and 9).
import type { UpdateProblem, UpdateStatus } from "./bindings";
import { formatDateTime, formatTime } from "./format";
import { t } from "./messages";

/** Why something failed, to follow a colon. */
function reasonText(problem: UpdateProblem): string {
  switch (problem.kind) {
    case "offline":
      return t("update-problem-offline");
    case "noAnswer":
      return t("update-problem-no-answer");
    case "badAnswer":
      return t("update-problem-bad-answer");
    case "unverified":
      return t("update-problem-unverified");
    case "other":
      return problem.reason.replace(/\.$/, "");
  }
}

/** The notice's sentence for where the update found has got to. */
export function stepText({ step }: UpdateStatus, version: string): string {
  switch (step.kind) {
    case "available":
      return t("update-available", { version });
    case "downloading":
      return step.percent === null
        ? t("update-downloading", { version })
        : t("update-downloading-percent", { version, percent: percentText(step.percent) });
    case "ready":
      return step.unsaved ? t("update-unsaved") : t("update-ready", { version });
    case "restarting":
      return t("update-ready", { version });
    case "downloadFailed":
      return step.problem.kind === "unverified"
        ? t("update-unverified")
        : t("update-download-failed", { version, reason: reasonText(step.problem) });
    case "installFailed":
      return t("update-install-failed", { version, reason: reasonText(step.problem) });
  }
}

function percentText(percent: number): string {
  return t("update-percent", { percent });
}

/** The texts the notice keeps room for, so its buttons stay where they are.
 * A longer one, from the system's own reason, scrolls. */
export function roomFor(version: string): string[] {
  return [
    t("update-available", { version }),
    t("update-downloading-percent", { version, percent: percentText(100) }),
    t("update-ready", { version }),
    t("update-download-failed", { version, reason: t("update-problem-offline") }),
    t("update-unverified"),
    t("update-unsaved"),
  ];
}

/** What the line beside Check now says. */
export function checkText(status: UpdateStatus, now = new Date()): string {
  if (status.checking) return t("update-checking");
  if (status.checkProblem)
    return t("update-check-failed", { reason: reasonText(status.checkProblem) });
  if (status.version !== null) return t("update-available-short", { version: status.version });
  if (status.lastChecked === null) return t("update-not-checked");
  const last = lastCheckedText(new Date(status.lastChecked), now);
  return status.upToDate ? t("update-latest", { last }) : last;
}

/** "Last checked today at 9:41". */
function lastCheckedText(checked: Date, now: Date): string {
  const seconds = checked.getTime() / 1000;
  const time = formatTime(seconds);
  const yesterday = new Date(now);
  yesterday.setDate(now.getDate() - 1);
  if (checked.toDateString() === now.toDateString()) return t("update-checked-today", { time });
  if (checked.toDateString() === yesterday.toDateString())
    return t("update-checked-yesterday", { time });
  return t("update-checked", { when: formatDateTime(seconds, { local: true }) });
}
