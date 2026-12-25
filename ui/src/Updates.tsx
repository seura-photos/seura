import { ExternalLink } from "lucide-react";
import { type ReactNode, useEffect, useId, useLayoutEffect, useRef, useState } from "react";
import { commands, events, type UpdateStatus } from "./bindings";
import { t } from "./messages";
import { checkText, roomFor, stepText } from "./updateText";

/** How long Restart now ignores clicks after it appears, so a click meant
 * for Cancel, which was there, can't restart Seura. */
const SETTLE = 600;

/** What the core knows about updates, kept up to date. The Library's notice
 * and Settings, a window of its own on a Mac, share this one state (SET-4). */
function useUpdateStatus(): UpdateStatus | null {
  const [status, setStatus] = useState<UpdateStatus | null>(null);
  useEffect(() => {
    const listening = events.updateChanged.listen(({ payload }) => setStatus(payload.status));
    // Asked once listening, so nothing falls between; an event is newer.
    void listening
      .then(() => commands.updateStatus())
      .then((asked) => setStatus((now) => now ?? asked));
    return () => void listening.then((stop) => stop());
  }, []);
  return status;
}

/**
 * The update's sentence and buttons, in every state (wireframes, sections 2
 * and 9). `notice` is the Library's; in Settings the line above already says
 * a version is available, and there's nothing to hide, so Not now and Later
 * are left out.
 */
function UpdateOffer({ status, notice = false }: { status: UpdateStatus; notice?: boolean }) {
  const { step, busy } = status;
  const version = status.version ?? "";
  const [problem, setProblem] = useState<string | null>(null);
  const reasonId = useId();
  const box = useRef<HTMLDivElement>(null);
  const focusInside = useRef(false);
  const readyAt = useRef(0);

  // A button that goes while it has the focus hands it to the first of the
  // next ones, so the keyboard stays where it was. It's never taken from
  // anywhere else.
  useLayoutEffect(() => {
    if (step.kind === "ready") readyAt.current = performance.now();
    if (focusInside.current && !box.current?.contains(document.activeElement))
      box.current?.querySelector<HTMLElement>("button")?.focus();
  }, [step.kind]);

  async function open(opening: Promise<{ status: "ok" } | { status: "error"; error: string }>) {
    const result = await opening;
    setProblem(result.status === "error" ? t("about-link-failed", { reason: result.error }) : null);
  }

  function putOff() {
    // The notice goes, so the focus goes back to the folders above it.
    if (focusInside.current)
      document.querySelector<HTMLElement>('.sidebar [role="treeitem"][tabindex="0"]')?.focus();
    void commands.putOffUpdate();
  }

  const button = (label: string, onClick: () => void) => (
    <button key={label} type="button" className="button" onClick={onClick}>
      {t(label)}
    </button>
  );
  const install = () => void commands.installUpdate();
  const notNow = notice && button("update-not-now", putOff);

  let buttons: ReactNode;
  if (step.kind === "available")
    buttons = (
      <>
        <button
          key="update-whats-new"
          type="button"
          role="link"
          className="link-button update-link"
          onClick={() => void open(commands.openReleaseNotes())}
        >
          {t("update-whats-new")}
          <ExternalLink className="icon" aria-hidden />
        </button>
        {button("update-install", install)}
        {notNow}
      </>
    );
  else if (step.kind === "downloading")
    buttons = button("update-cancel", () => void commands.cancelUpdate());
  else if (step.kind === "ready" || step.kind === "restarting") {
    const off = busy !== null || step.kind === "restarting";
    buttons = (
      <>
        {/* Off but still reachable, so its reason can be read (ACC-1). */}
        <button
          key="update-restart"
          type="button"
          className="button"
          aria-disabled={off || undefined}
          aria-describedby={busy === null ? undefined : reasonId}
          title={busy === null ? undefined : t(`update-after-${busy}`)}
          onClick={() => {
            if (!off && performance.now() - readyAt.current > SETTLE)
              void commands.restartToUpdate();
          }}
        >
          {t("update-restart")}
        </button>
        {busy !== null && (
          <span id={reasonId} hidden>
            {t(`update-after-${busy}`)}
          </span>
        )}
        {notice && button("update-later", putOff)}
      </>
    );
  } else
    buttons = (
      <>
        {button("update-try-again", install)}
        {step.kind === "installFailed" &&
          button("update-from-website", () => void open(commands.openLink("website")))}
        {notNow}
      </>
    );

  const said = problem ?? stepText(status, version);
  return (
    <div
      ref={box}
      className="update-offer"
      onFocus={() => (focusInside.current = true)}
      onBlur={({ target }) => {
        // Not when the button itself has gone.
        queueMicrotask(() => {
          if (target.isConnected)
            focusInside.current = target.ownerDocument.hasFocus()
              ? (box.current?.contains(document.activeElement) ?? false)
              : focusInside.current;
        });
      }}
    >
      <Rooms
        version={version}
        text={notice || step.kind !== "available" || problem !== null ? said : null}
        buttons={buttons}
      />
    </div>
  );
}

/** The text above the buttons, each in a room as big as its usual states
 * need, so nothing moves between them (INT-7). Only a failed installation,
 * with its three buttons, may need more. */
function Rooms(props: { version: string; text: string | null; buttons: ReactNode }) {
  return (
    <>
      <div className="update-room">
        {props.text !== null && <p className="update-text">{props.text}</p>}
        {roomFor(props.version).map((text) => (
          <span key={text} className="update-sizer" data-text={text} />
        ))}
      </div>
      <div className="update-room">
        <div className="update-buttons">{props.buttons}</div>
        <div className="update-buttons update-sizer-row">
          <span className="update-link update-sizer" data-text={t("update-whats-new")}>
            <ExternalLink className="icon" aria-hidden />
          </span>
          <span className="button update-sizer" data-text={t("update-install")} />
          <span className="button update-sizer" data-text={t("update-not-now")} />
        </div>
      </div>
    </>
  );
}

/**
 * An available update, at the bottom of the Library's sidebar (SET-4,
 * INT-6): news about Seura itself, until it's answered. It waits for an
 * export or another batch to finish before it appears, then stays. Screen
 * readers are told once that it's there, and of what the user's own Install
 * led to.
 */
export function UpdateNotice() {
  const status = useUpdateStatus();
  const [shown, setShown] = useState(false);
  const wanted = status !== null && status.version !== null && !status.hidden;
  const showing = wanted && (shown || status.step.kind !== "available" || status.busy === null);
  if (shown !== showing) setShown(showing);
  // Downloading says nothing, and leaves the last words as they were, so
  // Cancel doesn't announce the version again.
  const [announced, setAnnounced] = useState("");
  const words =
    showing && status.step.kind !== "downloading" && status.version !== null
      ? stepText(status, status.version)
      : null;
  if (words !== null && words !== announced) setAnnounced(words);

  return (
    <>
      <p className="visually-hidden" role="status">
        {announced}
      </p>
      {showing && (
        <section className="update-notice" aria-label={t("update-notice")}>
          <UpdateOffer status={status} notice />
        </section>
      )}
    </>
  );
}

/** Check now and the update found, in Settings (SET-2, SET-4). Check now
 * never moves, and there's room below it for the update's buttons, so a
 * second click on it can't land on Install (INT-7). */
export function UpdateSettings() {
  const status = useUpdateStatus();
  return (
    <>
      <div className="update-check">
        <button
          type="button"
          className="button"
          disabled={status === null || status.checking}
          onClick={() => void commands.checkForUpdates()}
        >
          {t("update-check-now")}
        </button>
        <span role="status">{status && checkText(status)}</span>
      </div>
      <div className="update-place">
        {status !== null && status.version !== null ? (
          <UpdateOffer status={status} />
        ) : (
          <Rooms version="0.0.0" text={null} buttons={null} />
        )}
      </div>
    </>
  );
}
