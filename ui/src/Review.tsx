import {
  ArrowLeft,
  ArrowRight,
  ChevronLeft,
  RotateCcwSquare,
  RotateCwSquare,
  SlidersHorizontal,
  Sparkles,
  Tag,
  Trash2,
} from "lucide-react";
import { type MouseEvent, useEffect, useEffectEvent, useRef, useState } from "react";
import { commands, type PhotoDetails } from "./bindings";
import { CloudPhoto } from "./CloudPhoto";
import { formatDate, formatDateTime } from "./format";
import {
  historyKey,
  isEditKey,
  isMarkKey,
  isSelectAll,
  isTagKey,
  isTyping,
  quickKey,
  ratingKey,
} from "./keys";
import { Message } from "./Message";
import { t } from "./messages";
import { NoticeBar } from "./NoticeBar";
import type { Quick } from "./QuickActions";
import { ReviewSummary } from "./ReviewSummary";
import { Stars } from "./Stars";
import { anchorOf, useStore } from "./store";
import { useShownPhoto } from "./useShownPhoto";
import { useZoom } from "./useZoom";

type Props = {
  forceWebgl2: boolean;
};

/** How many photos past the current one are downloaded ahead (question 6). */
const DOWNLOAD_AHEAD = 3;

/** A review: its photos, then the summary after the last of them (REV-5). */
export function Review({ forceWebgl2 }: Props) {
  const summary = useStore((state) => state.reviewing?.summary ?? false);
  return summary ? <ReviewSummary /> : <ReviewPhotos forceWebgl2={forceWebgl2} />;
}

/**
 * Review (REV-2; wireframes, section 3): a guided pass through a batch, one
 * photo at a time, as large as the window allows. The batch is fixed when the
 * review starts. Shows photos as the Viewer does (`useShownPhoto`), always
 * fitted. Esc leaves.
 */
function ReviewPhotos({ forceWebgl2 }: Props) {
  const review = useStore((state) => state.reviewing);
  const reviewTo = useStore((state) => state.reviewTo);
  const finishReview = useStore((state) => state.finishReview);
  const closeReview = useStore((state) => state.closeReview);
  const openEditor = useStore((state) => state.openEditor);
  const openPicker = useStore((state) => state.openPicker);
  const rate = useStore((state) => state.rate);
  const setMarked = useStore((state) => state.setMarked);
  const libraryVersion = useStore((state) => state.libraryVersion);
  // Only messages from while it's open: earlier ones were about the Library.
  const [openedAt] = useState(() => useStore.getState().noticeId);
  const root = useRef<HTMLDivElement>(null);
  const tagButton = useRef<HTMLButtonElement>(null);
  const [details, setDetails] = useState<PhotoDetails | null>(null);

  const photos = review?.photos ?? [];
  const id = review?.id ?? null;
  const index = photos.findIndex((photo) => photo.id === id);
  const photo = index >= 0 ? photos[index] : undefined;
  const previous = index > 0 ? photos[index - 1] : undefined;
  const next = index >= 0 ? photos[index + 1] : undefined;

  const download = review?.download ?? true;
  const shownPhoto = useShownPhoto(
    id,
    [previous?.id, next?.id].filter((neighbor) => neighbor !== undefined),
    forceWebgl2,
    download,
  );
  const { stage, canvas, area, shown, cloud, message, covered, tryAgain } = shownPhoto;
  // Always fitted (REV-2), so it never asks for a sharp part.
  const { whole } = useZoom({
    stage,
    area,
    photo: shown,
    geometry: shown?.settings ?? null,
    cut: () => Promise.resolve(null),
    show: () => Promise.resolve(false),
    suspended: true,
  });

  // A few photos ahead come down once this one is here, one at a time, and
  // jumping moves the window (REV-2, LIB-9).
  const ahead =
    download && shown
      ? photos
          .slice(index + 1, index + 1 + DOWNLOAD_AHEAD)
          .filter((photo) => photo.cloudOnly)
          .map((photo) => photo.id)
          .join()
      : "";
  useEffect(() => {
    if (download) void commands.downloadAhead(ahead === "" ? [] : ahead.split(",").map(Number));
  }, [download, ahead]);
  useEffect(
    () => () => {
      if (download) void commands.downloadAhead([]);
    },
    [download],
  );

  // Focus moves into the review, as into any dialog (ACC-1).
  useEffect(() => {
    root.current?.focus();
  }, []);

  useEffect(() => {
    if (id === null) return;
    let live = true;
    void commands.photoDetails(id).then((result) => {
      if (live && result.status === "ok") setDetails(result.data);
    });
    return () => {
      live = false;
    };
  }, [id, libraryVersion]);

  /** Rotates or enhances the photo shown (REV-3); a key says what it did
   * (INT-6). */
  function quickAction(action: Quick, byKey = false) {
    if (!photo) return;
    const store = useStore.getState();
    if (action === "enhance") void store.enhance([photo.id], byKey);
    else void store.rotate([photo.id], action === "right", byKey);
  }

  /** The tag picker, beside the Tag button (REV-3). */
  function openTags() {
    if (photo && tagButton.current) void openPicker([photo.id], anchorOf(tagButton.current));
  }

  /** Marks the photo shown for deletion, or unmarks it (REV-4). */
  function toggleMark() {
    if (photo) void setMarked([photo.id], !photo.marked);
  }

  /** On to the next photo, or from the last to the summary (REV-5). */
  function forward() {
    if (next) reviewTo(next.id);
    else if (photo) finishReview();
  }

  /** Jumps to the part of the batch that was clicked (REV-2). */
  function jump(event: MouseEvent<HTMLDivElement>) {
    const bar = event.currentTarget.getBoundingClientRect();
    const at = Math.floor(((event.clientX - bar.left) / bar.width) * photos.length);
    const target = photos[Math.max(0, Math.min(photos.length - 1, at))];
    if (target) reviewTo(target.id);
  }

  // Listeners are added once; this sees the latest state when it runs.
  const onKey = useEffectEvent((event: KeyboardEvent) => {
    if (isSelectAll(event)) {
      event.preventDefault();
      return;
    }
    const history = historyKey(event);
    if (history !== null) {
      event.preventDefault();
      void useStore.getState()[history]();
      return;
    }
    if (event.altKey || event.ctrlKey || event.metaKey || isTyping(event)) return;
    const first = photos[0];
    const last = photos[photos.length - 1];
    const stars = ratingKey(event);
    const quick = quickKey(event);
    if (event.key === "ArrowLeft" && previous) reviewTo(previous.id);
    else if (event.key === "ArrowRight") forward();
    else if (event.key === "Home" && first) reviewTo(first.id);
    else if (event.key === "End" && last) reviewTo(last.id);
    else if (event.key === "Escape") closeReview();
    else if (photo && isEditKey(event)) openEditor(photo.id);
    else if (photo && quick !== null) quickAction(quick, true);
    else if (photo && stars !== null) void rate([photo.id], stars, true);
    else if (photo && isTagKey(event)) openTags();
    else if (photo && isMarkKey(event)) toggleMark();
    else return;
    event.preventDefault();
  });
  useEffect(() => {
    const key = (event: KeyboardEvent) => onKey(event);
    window.addEventListener("keydown", key);
    return () => window.removeEventListener("keydown", key);
  }, []);

  if (!review || !photo) return null;

  const known = details?.id === photo.id ? details : null;
  const tags = known?.tags ?? [];
  const enhanced = known?.enhanced ?? false;
  const readOnly = known?.readOnly ?? false;
  const date =
    photo.taken !== null
      ? formatDate(photo.taken)
      : formatDateTime(photo.modified ?? 0, { local: true });

  return (
    <div
      ref={root}
      className="review"
      role="dialog"
      aria-modal="true"
      aria-label={review.title}
      tabIndex={-1}
    >
      <header className="viewer-bar">
        <button type="button" className="button" onClick={closeReview}>
          <ChevronLeft className="icon" aria-hidden />
          {t("review-exit")}
        </button>
        <span className="viewer-name" title={review.title}>
          {review.title}
        </span>
        <span className="meta review-position">
          {t("viewer-position", { position: index + 1, total: photos.length })}
        </span>
        {/* The count beside it says the same; the arrows, Home and End are
            the keyboard's way to do this. */}
        <div className="review-progress" aria-hidden onClick={jump}>
          <div
            className="review-progress-done"
            style={{ width: `${((index + 1) / photos.length) * 100}%` }}
          />
        </div>
      </header>

      <div className="viewer-main">
        <NoticeBar ids={[photo.id]} photos={photos} />
        <div ref={stage} className="viewer-stage">
          <canvas
            ref={canvas}
            className="viewer-photo"
            aria-label={t(photo.marked ? "viewer-photo-marked" : "viewer-photo", {
              name: photo.name,
            })}
            hidden={whole === null || covered}
            style={whole ?? undefined}
          />
          {photo.marked && whole !== null && !covered && (
            <div className="marked-overlay" style={whole} />
          )}
          {photo.marked && (
            <p className="review-marked-banner" role="status">
              {t("review-marked-banner")}
            </p>
          )}
          {cloud && (
            <CloudPhoto id={photo.id} state={cloud} onTryAgain={tryAgain} marked={photo.marked} />
          )}
          {message !== null && (
            <div className="viewer-message" role="status">
              <p>{message}</p>
            </div>
          )}
        </div>
        <Message since={openedAt} />
      </div>

      <p className="review-line">
        <span className="viewer-name">{photo.name}</span>
        <span className="meta">{date}</span>
        {photo.rating > 0 && (
          <span
            className="meta"
            role="img"
            aria-label={t("review-rating", { stars: photo.rating })}
          >
            {"★".repeat(photo.rating)}
          </span>
        )}
        {tags.length > 0 && <span className="meta review-tags">{tags.join(", ")}</span>}
        {enhanced && <span className="meta">{t("review-enhanced")}</span>}
      </p>

      {/* From least to most likely, so the pointer moves right through the
          flow (REV-3; wireframes, section 3; INT-5). */}
      <footer className="review-actions">
        <button
          type="button"
          className="button review-action"
          title={t("review-back")}
          disabled={!previous}
          onClick={() => previous && reviewTo(previous.id)}
        >
          <ArrowLeft className="icon" aria-hidden />
          <span className="word">{t("review-back")}</span>
        </button>
        <button
          type="button"
          className="button review-action"
          aria-label={t("quick-rotate-left")}
          aria-keyshortcuts="["
          title={t("quick-rotate-left-key")}
          onClick={() => quickAction("left")}
        >
          <RotateCcwSquare className="icon" aria-hidden />
          <span className="review-key" aria-hidden>
            [
          </span>
        </button>
        <button
          type="button"
          className="button review-action"
          aria-label={t("quick-rotate-right")}
          aria-keyshortcuts="]"
          title={t("quick-rotate-right-key")}
          onClick={() => quickAction("right")}
        >
          <RotateCwSquare className="icon" aria-hidden />
          <span className="review-key" aria-hidden>
            ]
          </span>
        </button>
        <button
          type="button"
          className="button review-action"
          aria-keyshortcuts="E"
          title={t("review-edit-key")}
          onClick={() => openEditor(photo.id)}
        >
          <SlidersHorizontal className="icon narrow-icon" aria-hidden />
          <span className="word">{t("review-edit")}</span>
          <span className="review-key" aria-hidden>
            E
          </span>
        </button>
        <button
          ref={tagButton}
          type="button"
          className="button review-action"
          aria-keyshortcuts="T"
          title={t("review-tag-key")}
          onClick={openTags}
        >
          <Tag className="icon narrow-icon" aria-hidden />
          <span className="word">{t("review-tag")}</span>
          <span className="review-key" aria-hidden>
            T
          </span>
        </button>
        <button
          type="button"
          className={
            photo.marked
              ? "button review-action review-mark marked"
              : "button review-action review-mark"
          }
          aria-keyshortcuts="X"
          title={t(photo.marked ? "review-unmark-key" : "review-mark-key")}
          onClick={toggleMark}
        >
          <Trash2 className="icon narrow-icon" aria-hidden />
          <span className="word">{t(photo.marked ? "review-marked" : "review-mark")}</span>
          <span className="review-key" aria-hidden>
            X
          </span>
        </button>
        <button
          type="button"
          className="button review-action"
          aria-keyshortcuts="A"
          title={t("quick-enhance-key")}
          onClick={() => quickAction("enhance")}
        >
          <Sparkles className="icon narrow-icon" aria-hidden />
          <span className="word">{t("quick-enhance")}</span>
          <span className="review-key" aria-hidden>
            A
          </span>
        </button>
        {/* Together, so if the row must take a second line, they both do. */}
        <div className="review-last">
          <div className="info-stars review-stars" role="group" aria-label={t("review-stars")}>
            <Stars ids={[photo.id]} rating={photo.rating} disabled={readOnly} />
          </div>
          <button
            type="button"
            className="button primary review-action review-next"
            onClick={forward}
          >
            <ArrowRight className="icon" aria-hidden />
            {t("review-next")}
          </button>
        </div>
      </footer>
    </div>
  );
}
