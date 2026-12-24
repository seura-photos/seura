import { useEffect, useId, useRef, useState } from "react";
import {
  type CleanupDone,
  type CleanupSummary,
  type CleanupWhere,
  commands,
  type FolderInfo,
} from "./bindings";
import { dialogKeys } from "./dialogKeys";
import { formatBytes } from "./format";
import { t } from "./messages";
import { system, useStore } from "./store";

type Scope = CleanupWhere["kind"];

/** What the preview keeps room for before anything is counted. */
const USUAL: CleanupSummary = {
  editFiles: 2,
  orphans: 0,
  notConnected: 0,
  size: 1023,
  photosLosing: 2,
  edited: [],
};

/** What Clean up left alone, and why: each reason a sentence. */
function leftParts(done: CleanupDone): string[] {
  return [
    done.readOnly > 0 ? t("cleanup-read-only", { count: done.readOnly }) : null,
    done.noTrash > 0 ? t("cleanup-no-trash", { count: done.noTrash, system }) : null,
    done.fileProvider > 0 ? t("cleanup-file-provider", { count: done.fileProvider }) : null,
    done.notConnected > 0 ? t("cleanup-not-connected", { count: done.notConnected }) : null,
    done.failed > 0 ? t("cleanup-failed", { count: done.failed, system }) : null,
    done.failedReason !== null
      ? t("delete-failed-reason", { reason: done.failedReason, system })
      : null,
    done.cacheProblem !== null ? t("settings-clear-failed", { reason: done.cacheProblem }) : null,
  ].filter((part) => part !== null);
}

/**
 * Clean up (CLN-1 to CLN-4; wireframes, "Clean up"): which files, what to
 * remove, and what that would take, above all how many photos lose their
 * edits. Nothing is chosen at first, Cancel has the focus (INT-5), and a
 * full reset asks once more. After a reset the page loads again, since the
 * core has started again with the Welcome screen.
 */
export function CleanUp() {
  const asked = useStore((state) => state.cleaningUp);
  if (asked === null) return null;
  return <CleanUpDialog folder={asked.folder} fromFolder={asked.fromFolder} />;
}

function CleanUpDialog({ folder, fromFolder }: { folder: FolderInfo | null; fromFolder: boolean }) {
  const id = useId();
  const close = useStore((state) => state.closeCleanUp);
  const say = useStore((state) => state.say);
  const askExport = useStore((state) => state.askExport);
  const cancel = useRef<HTMLButtonElement>(null);
  const dialog = useRef<HTMLDivElement>(null);

  const [scope, setScope] = useState<Scope>(fromFolder ? "folder" : "library");
  const [subfolders, setSubfolders] = useState(false);
  const [editFiles, setEditFiles] = useState(false);
  const [cache, setCache] = useState(false);
  const [everything, setEverything] = useState(false);
  // The core's count, with the scope it's for: one for another scope is out
  // of date, and shows as still counting.
  const [counted, setCounted] = useState<{
    scope: string;
    summary: CleanupSummary | null;
    problem: string | null;
  } | null>(null);
  // The most any scope has counted so far. The preview keeps room for what it
  // could say of that with everything ticked, so ticking a box moves nothing
  // (Nevada, 2026-12-23).
  const [room, setRoom] = useState(USUAL);
  const [cacheSize, setCacheSize] = useState<number | null>(null);
  const [stage, setStage] = useState<"choosing" | "confirming" | "working">("choosing");
  // What a reset left alone, said before the Welcome screen replaces this.
  const [resetLeft, setResetLeft] = useState<string[] | null>(null);

  const folderId = folder?.id ?? null;
  const root = folder?.root ?? null;

  function place(): CleanupWhere {
    return scope === "folder"
      ? { kind: "folder", id: folderId, root, subfolders }
      : { kind: scope };
  }

  // The focus goes back where it was.
  useEffect(() => {
    const before = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    return () => {
      if (before?.isConnected) before.focus();
    };
  }, []);

  // It starts on Cancel, also on coming back from a reset's question. While
  // it works no button can have it, so the dialog does: without the focus
  // here, keys would reach the Library behind.
  useEffect(() => {
    if (stage === "choosing") cancel.current?.focus();
    else if (stage === "working") dialog.current?.focus();
  }, [stage]);

  useEffect(() => {
    void commands.cacheSize().then((result) => {
      if (result.status === "ok") setCacheSize(result.data ?? 0);
    });
  }, []);

  // What the scope covers, again whenever it changes.
  const scopeKey = scope === "folder" ? `folder ${subfolders}` : scope;
  useEffect(() => {
    let current = true;
    void commands
      .cleanupPreview(
        scope === "folder" ? { kind: "folder", id: folderId, root, subfolders } : { kind: scope },
      )
      .then((result) => {
        if (!current) return;
        if (result.status === "ok") {
          const { data } = result;
          setRoom((before) => ({
            ...before,
            orphans: Math.max(before.orphans, data.orphans),
            notConnected: Math.max(before.notConnected, data.notConnected),
          }));
        }
        setCounted({
          scope: scopeKey,
          summary: result.status === "ok" ? result.data : null,
          problem:
            result.status === "ok" ? null : t("cleanup-preview-failed", { reason: result.error }),
        });
      });
    return () => {
      current = false;
    };
  }, [scope, subfolders, folderId, root, scopeKey]);
  const upToDate = counted?.scope === scopeKey ? counted : null;
  const summary = upToDate?.summary ?? null;
  const problem = upToDate?.problem ?? null;

  function choose(next: Scope) {
    setScope(next);
    // Orphans have one choice, so it's made (CLN-1); nothing else carries
    // over from another scope.
    setEditFiles(next === "orphans");
    setCache(false);
    setEverything(false);
  }

  const wholeLibrary = scope === "library";
  const clearsCache = cache || everything;
  const count = summary?.editFiles ?? 0;
  const ready =
    stage === "choosing" && ((editFiles && count > 0) || clearsCache) && (!editFiles || !!summary);
  const edited = summary?.edited ?? [];
  const labels = {
    editFiles: t("delete-confirm", { system }),
    // The cache is deleted, not moved (decision 0018).
    cache: t("cleanup-confirm-cache"),
    both: t("cleanup-confirm-both"),
    everything: t("cleanup-confirm-everything"),
  };
  const does = everything
    ? "everything"
    : !clearsCache
      ? "editFiles"
      : editFiles
        ? "both"
        : "cache";

  async function run() {
    setStage("working");
    const result = await commands.cleanUp(place(), { editFiles, cache: clearsCache, everything });
    if (result.status === "error") {
      close();
      say(t("cleanup-not-done", { reason: result.error }));
      return;
    }
    const done = result.data;
    const left = leftParts(done);
    if (done.reset) {
      if (left.length === 0) window.location.reload();
      else setResetLeft(left);
      return;
    }
    close();
    say(
      [
        done.removed > 0 ? t("cleanup-done", { count: done.removed, system }) : null,
        clearsCache && !everything && done.cacheProblem === null ? t("settings-cleared") : null,
        ...left,
        done.resetProblem !== null
          ? t("cleanup-reset-failed", { reason: done.resetProblem })
          : null,
      ]
        .filter((part) => part !== null)
        .join(" ") || t("cleanup-nothing-removed"),
    );
  }

  if (resetLeft !== null) return <ResetLeft parts={resetLeft} />;
  if (stage === "confirming")
    return (
      <ConfirmReset
        editFiles={editFiles && count > 0}
        onCancel={() => setStage("choosing")}
        onConfirm={() => void run()}
      />
    );

  const working = stage === "working";
  return (
    <div className="dialog-backdrop">
      <div
        ref={dialog}
        tabIndex={-1}
        className="dialog cleanup-dialog"
        role="dialog"
        aria-modal="true"
        aria-labelledby={`${id}-title`}
        onKeyDown={(event) =>
          dialogKeys(event, () => {
            if (!working) close();
          })
        }
      >
        <h2 id={`${id}-title`} className="dialog-title">
          {t("cleanup-title")}
        </h2>

        <fieldset className="cleanup-group" disabled={working}>
          <legend className="export-label">{t("cleanup-scope")}</legend>
          <label className="export-choice">
            <input
              type="radio"
              name={`${id}-scope`}
              checked={scope === "folder"}
              disabled={folder === null}
              onChange={() => choose("folder")}
            />
            <span className="cleanup-folder" title={folder?.path}>
              {folder === null
                ? t("cleanup-scope-no-folder")
                : t("cleanup-scope-folder", { name: folder.name })}
            </span>
          </label>
          <label className="export-choice cleanup-under">
            <input
              type="checkbox"
              checked={subfolders}
              disabled={scope !== "folder"}
              onChange={(event) => setSubfolders(event.target.checked)}
            />
            {t("cleanup-subfolders")}
          </label>
          <label className="export-choice">
            <input
              type="radio"
              name={`${id}-scope`}
              checked={wholeLibrary}
              onChange={() => choose("library")}
            />
            {t("cleanup-scope-library")}
          </label>
          <label className="export-choice">
            <input
              type="radio"
              name={`${id}-scope`}
              checked={scope === "orphans"}
              onChange={() => choose("orphans")}
            />
            {t("cleanup-scope-orphans")}
          </label>
        </fieldset>

        <fieldset className="cleanup-group" disabled={working}>
          <legend className="export-label">{t("cleanup-what")}</legend>
          <label className="export-choice">
            <input
              type="checkbox"
              checked={editFiles}
              onChange={(event) => setEditFiles(event.target.checked)}
            />
            {t("cleanup-edit-files")}
          </label>
          <label className="export-choice">
            <input
              type="checkbox"
              checked={clearsCache}
              disabled={!wholeLibrary || everything}
              onChange={(event) => setCache(event.target.checked)}
            />
            {t("cleanup-cache")}
          </label>
          <label className="export-choice">
            <input
              type="checkbox"
              checked={everything}
              disabled={!wholeLibrary}
              onChange={(event) => setEverything(event.target.checked)}
            />
            {t("cleanup-everything")}
          </label>
        </fieldset>

        <div className="cleanup-preview">
          <div role="status">
            {working ? (
              <p>{t("cleanup-working")}</p>
            ) : problem !== null ? (
              <p>{problem}</p>
            ) : !editFiles && !clearsCache ? (
              <p>{t("cleanup-nothing-chosen")}</p>
            ) : (
              <Preview
                scope={scope}
                summary={summary}
                cacheSize={cacheSize}
                {...{ editFiles, clearsCache, everything }}
              />
            )}
          </div>
          <div className="unseen" aria-hidden="true">
            <Preview
              scope="library"
              summary={room}
              cacheSize={cacheSize}
              editFiles
              clearsCache
              everything
            />
          </div>
        </div>

        <div className="dialog-actions cleanup-actions">
          <button
            type="button"
            className="button cleanup-export"
            disabled={working || !editFiles || edited.length === 0}
            onClick={() => {
              close();
              void askExport(edited);
            }}
          >
            {t("cleanup-export-first")}
          </button>
          <button
            ref={cancel}
            type="button"
            className="button primary"
            disabled={working}
            onClick={close}
          >
            {t("cleanup-cancel")}
          </button>
          <button
            type="button"
            className="button danger cleanup-confirm"
            disabled={!ready}
            onClick={() => (everything ? setStage("confirming") : void run())}
          >
            {/* As wide as the longest, so Cancel stays where it is. */}
            {Object.entries(labels).map(([key, label]) => (
              <span
                key={key}
                className={key === does ? undefined : "unseen"}
                aria-hidden={key !== does}
              >
                {label}
              </span>
            ))}
          </button>
        </div>
      </div>
    </div>
  );
}

/** What would go, and what would stay, for the choices made (CLN-3). */
function Preview({
  scope,
  summary,
  cacheSize,
  editFiles,
  clearsCache,
  everything,
}: {
  scope: Scope;
  /** Null while it's being counted. */
  summary: CleanupSummary | null;
  cacheSize: number | null;
  editFiles: boolean;
  clearsCache: boolean;
  everything: boolean;
}) {
  const count = summary?.editFiles ?? 0;
  return (
    <>
      {editFiles && summary === null && <p>{t("cleanup-counting")}</p>}
      {editFiles && summary !== null && (
        <>
          {summary.photosLosing > 0 && (
            <p>
              <strong>{t("cleanup-photos-losing", { count: summary.photosLosing })}</strong>
            </p>
          )}
          {count > 0 && (
            <p>
              {t("cleanup-edit-files-go", { count, size: formatBytes(summary.size ?? 0), system })}
            </p>
          )}
          {summary.orphans > 0 && (
            <p>
              {t(scope === "orphans" ? "cleanup-only-orphans-go" : "cleanup-orphans-go", {
                count: summary.orphans,
              })}
            </p>
          )}
          {summary.notConnected > 0 && (
            <p>{t("cleanup-not-connected-stay", { count: summary.notConnected })}</p>
          )}
          {count === 0 && summary.notConnected === 0 && <p>{t("cleanup-no-edit-files")}</p>}
        </>
      )}
      {everything && <p>{t("cleanup-everything-goes", { system })}</p>}
      {clearsCache && (
        <p>
          {cacheSize === null
            ? t("settings-cache-measuring")
            : t("cleanup-cache-goes", {
                size: formatBytes(cacheSize),
                rebuilt: everything ? "no" : "yes",
              })}
        </p>
      )}
    </>
  );
}

/** A full reset asks once more (CLN-2), saying what stays. Cancel, which
 * has the focus, goes back to the choices. */
function ConfirmReset({
  editFiles,
  onConfirm,
  onCancel,
}: {
  editFiles: boolean;
  onConfirm: () => void;
  onCancel: () => void;
}) {
  const cancel = useRef<HTMLButtonElement>(null);
  useEffect(() => cancel.current?.focus(), []);
  return (
    <div className="dialog-backdrop">
      <div
        className="dialog"
        role="alertdialog"
        aria-modal="true"
        aria-labelledby="reset-title"
        aria-describedby="reset-body"
        onKeyDown={(event) => dialogKeys(event, onCancel)}
      >
        <h2 id="reset-title" className="dialog-title">
          {t("cleanup-reset-title")}
        </h2>
        <div id="reset-body">
          <p>{t("cleanup-reset-body")}</p>
          <p>
            {editFiles ? t("cleanup-reset-edits-go", { system }) : t("cleanup-reset-edits-stay")}
          </p>
        </div>
        <div className="dialog-actions">
          <button type="button" className="button danger" onClick={onConfirm}>
            {t("cleanup-reset-confirm")}
          </button>
          <button ref={cancel} type="button" className="button primary" onClick={onCancel}>
            {t("cleanup-cancel")}
          </button>
        </div>
      </div>
    </div>
  );
}

/** After a reset that left something: said here, since the Welcome screen
 * has nowhere to say it. */
function ResetLeft({ parts }: { parts: string[] }) {
  const ok = useRef<HTMLButtonElement>(null);
  useEffect(() => ok.current?.focus(), []);
  const start = () => window.location.reload();
  return (
    <div className="dialog-backdrop">
      <div
        className="dialog"
        role="alertdialog"
        aria-modal="true"
        aria-labelledby="reset-left-title"
        aria-describedby="reset-left-body"
        onKeyDown={(event) => dialogKeys(event, start)}
      >
        <h2 id="reset-left-title" className="dialog-title">
          {t("cleanup-reset-left-title")}
        </h2>
        <div id="reset-left-body">
          {parts.map((part) => (
            <p key={part}>{part}</p>
          ))}
        </div>
        <div className="dialog-actions">
          <button ref={ok} type="button" className="button primary" onClick={start}>
            {t("delete-ok")}
          </button>
        </div>
      </div>
    </div>
  );
}
