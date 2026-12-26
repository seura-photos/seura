import { useVirtualizer } from "@tanstack/react-virtual";
import {
  CircleAlert,
  Cloud,
  LoaderCircle,
  RotateCcwSquare,
  RotateCwSquare,
  SlidersHorizontal,
  Sparkles,
  Star,
} from "lucide-react";
import {
  type KeyboardEvent,
  type MouseEvent,
  type RefObject,
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
} from "react";
import { commands, type PhotoInfo } from "./bindings";
import { cellLabel } from "./cellLabel";
import { GAP, gridLayout } from "./gridLayout";
import type { Quick } from "./QuickActions";
import { t } from "./messages";
import { moveFocus, type Selection } from "./selection";
import { ThumbnailImage } from "./ThumbnailImage";
import { thumbLabel, type ThumbState } from "./thumbState";

type Props = {
  folder: string;
  photos: PhotoInfo[];
  thumbs: Map<number, ThumbState>;
  /** Photos downloading for Enhance, which their tiles show (BRW-10). */
  downloading?: ReadonlySet<number> | undefined;
  /** Cell size in logical pixels (BRW-3). */
  size: number;
  selection: Selection;
  /** A click, or the keyboard focus moving, on a photo (BRW-4). */
  onSelect: (id: number, modifiers: { toggle: boolean; range: boolean }) => void;
  onSelectAll: () => void;
  /** Opens a photo: double-click, or Enter. None while nothing can open it. */
  onOpen?: ((photo: PhotoInfo) => void) | undefined;
  /** The photo menu for these photos, at this point (BRW-8): right-click,
   * or the context-menu key or Shift+F10. */
  onMenu?: ((ids: number[], x: number, y: number) => void) | undefined;
  /** A photo to scroll to and focus: the last one shown in the Viewer. */
  reveal?: { id: number } | null | undefined;
  /** Rotate or enhance one photo from its hovered thumbnail (BRW-10);
   * none while those aren't available. */
  onQuick?: ((id: number, action: Quick) => void) | undefined;
  /** What scrolls, if not the grid itself: the Library's page while the window
   * is short, with the grid this far down it (wireframes, section 12). */
  page?: RefObject<HTMLElement | null> | null;
  pageOffset?: number;
};

const isMac = typeof navigator !== "undefined" && /Mac/.test(navigator.platform);

/**
 * The grid (BRW-1 to BRW-4; styled mockup in docs/ux/mockups/): square
 * cells with each photo letterboxed, badges for edits and ratings, and the
 * selection outlined. Virtualized (PRF-4): only the rows on screen exist,
 * and after scrolling settles the core makes their thumbnails first (LIB-3).
 * The keyboard follows the ARIA grid pattern (ACC-1, ACC-2).
 */
export function Grid({
  folder,
  photos,
  thumbs,
  downloading,
  size,
  selection,
  onSelect,
  onSelectAll,
  onOpen,
  onMenu,
  reveal,
  onQuick,
  page = null,
  pageOffset = 0,
}: Props) {
  const scroller = useRef<HTMLDivElement>(null);
  const content = useRef<HTMLDivElement>(null);
  const [width, setWidth] = useState(0);
  const [focusIndex, setFocusIndex] = useState(0);
  const pendingFocus = useRef(false);

  useEffect(() => {
    const element = content.current;
    if (!element) return;
    const observer = new ResizeObserver(() => setWidth(element.clientWidth));
    observer.observe(element);
    return () => observer.disconnect();
  }, []);

  const { columns, cell, columnGap } = gridLayout(width, size);
  const step = cell + GAP;
  const rows = Math.ceil(photos.length / columns);
  // TanStack Virtual returns functions React Compiler can't memoize; this
  // project doesn't use React Compiler, so there's nothing to lose.
  // eslint-disable-next-line react-hooks/incompatible-library
  const virtualizer = useVirtualizer({
    count: rows,
    getScrollElement: () => (page ?? scroller).current,
    scrollMargin: pageOffset,
    estimateSize: () => step,
    overscan: 2,
    paddingStart: GAP,
    // Room above a row scrolled to for its outlines, as there is below.
    scrollPaddingStart: GAP,
  });
  useEffect(() => virtualizer.measure(), [step, virtualizer]);
  const items = virtualizer.getVirtualItems();
  const first = items[0]?.index ?? 0;
  const last = items[items.length - 1]?.index ?? -1;

  useEffect(() => {
    const visible = photos.slice(first * columns, (last + 1) * columns).map((photo) => photo.id);
    if (visible.length === 0) return;
    const timer = setTimeout(() => void commands.showThumbnails(visible), 100);
    return () => clearTimeout(timer);
  }, [photos, first, last, columns]);

  // Keyboard focus lands on the cell once it's rendered (it may have been
  // scrolled into existence).
  useLayoutEffect(() => {
    if (pendingFocus.current) focusCell(focusIndex);
  });

  function focusCell(index: number) {
    const cell = scroller.current?.querySelector<HTMLElement>(`[data-index="${index}"]`);
    if (cell) {
      cell.focus();
      pendingFocus.current = false;
    }
  }

  const current = Math.min(focusIndex, Math.max(0, photos.length - 1));

  // Back from the Viewer: the last photo shown is scrolled to and focused.
  // `reveal` is a new object each time, so the same photo is revealed again.
  useEffect(() => {
    if (!reveal) return;
    const index = photos.findIndex((photo) => photo.id === reveal.id);
    if (index >= 0) focusOn(index);
    // focusOn changes every render; only a new reveal should move the focus.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [reveal]);

  function focusOn(index: number) {
    setFocusIndex(index);
    pendingFocus.current = true;
    virtualizer.scrollToIndex(Math.floor(index / columns));
    // Focused now if the cell is there: back from the Viewer on the photo
    // that had the focus, nothing changes, so nothing renders again to
    // focus it, and the focus was on the Viewer, which is gone.
    focusCell(index);
  }

  function onKeyDown(event: KeyboardEvent) {
    const ctrl = isMac ? event.metaKey : event.ctrlKey;
    if (ctrl && event.key.toLowerCase() === "a") {
      event.preventDefault();
      onSelectAll();
      return;
    }
    const photo = photos[current];
    if (event.key === "Enter" && photo) {
      onOpen?.(photo);
      return;
    }
    if (photo && (event.key === "ContextMenu" || (event.key === "F10" && event.shiftKey))) {
      event.preventDefault();
      const cell = scroller.current?.querySelector(`[data-index="${current}"]`);
      const box = cell?.getBoundingClientRect();
      menuFor(photo, box ? box.left + 24 : 0, box ? box.bottom : 0);
      return;
    }
    if (event.key === " " && photo) {
      event.preventDefault();
      onSelect(photo.id, { toggle: ctrl, range: event.shiftKey });
      return;
    }
    const pageRows = Math.max(
      1,
      Math.floor(((page ?? scroller).current?.clientHeight ?? step) / step) - 1,
    );
    const next = moveFocus(current, event.key, ctrl, columns, photos.length, pageRows);
    if (next === null) return;
    event.preventDefault();
    focusOn(next);
    const target = photos[next];
    // The selection follows the focus, unless Ctrl moves only the focus.
    if (target && !ctrl) onSelect(target.id, { toggle: false, range: event.shiftKey });
  }

  /** The menu acts on the selection; a photo outside it is selected first,
   * as Explorer and Finder do. */
  function menuFor(photo: PhotoInfo, x: number, y: number) {
    if (!onMenu) return;
    if (selection.ids.has(photo.id)) {
      onMenu([...selection.ids], x, y);
    } else {
      onSelect(photo.id, { toggle: false, range: false });
      onMenu([photo.id], x, y);
    }
  }

  function onClick(event: MouseEvent, index: number, photo: PhotoInfo) {
    setFocusIndex(index);
    onSelect(photo.id, {
      toggle: isMac ? event.metaKey : event.ctrlKey,
      range: event.shiftKey,
    });
  }

  return (
    <div
      ref={scroller}
      className={page ? "grid in-page" : "grid"}
      role="grid"
      aria-label={t("grid-label", { folder })}
      aria-multiselectable="true"
      aria-rowcount={rows}
      aria-colcount={columns}
      onKeyDown={onKeyDown}
    >
      <div ref={content} style={{ height: virtualizer.getTotalSize(), position: "relative" }}>
        {items.map((row) => (
          <div
            key={row.key}
            role="row"
            aria-rowindex={row.index + 1}
            className="grid-row"
            style={{
              transform: `translateY(${row.start - pageOffset}px)`,
              height: cell,
              columnGap,
            }}
          >
            {photos.slice(row.index * columns, (row.index + 1) * columns).map((photo, column) => {
              const index = row.index * columns + column;
              return (
                <Thumbnail
                  key={photo.id}
                  photo={photo}
                  index={index}
                  column={column}
                  size={cell}
                  state={thumbs.get(photo.id)}
                  downloading={downloading?.has(photo.id) ?? false}
                  selected={selection.ids.has(photo.id)}
                  focusable={index === current}
                  onClick={(event) => onClick(event, index, photo)}
                  onOpen={onOpen}
                  onQuick={onQuick}
                  onMenu={(event) => {
                    event.preventDefault();
                    setFocusIndex(index);
                    menuFor(photo, event.clientX, event.clientY);
                  }}
                />
              );
            })}
          </div>
        ))}
      </div>
    </div>
  );
}

type ThumbnailProps = {
  photo: PhotoInfo;
  index: number;
  column: number;
  size: number;
  state: ThumbState | undefined;
  downloading: boolean;
  selected: boolean;
  focusable: boolean;
  onClick: (event: MouseEvent) => void;
  onOpen?: ((photo: PhotoInfo) => void) | undefined;
  onMenu: (event: MouseEvent) => void;
  onQuick?: ((id: number, action: Quick) => void) | undefined;
};

function Thumbnail({
  photo,
  index,
  column,
  size,
  state,
  downloading,
  selected,
  focusable,
  onClick,
  onOpen,
  onMenu,
  onQuick,
}: ThumbnailProps) {
  const label = thumbLabel(state);

  return (
    <div
      role="gridcell"
      aria-colindex={column + 1}
      aria-selected={selected}
      aria-label={cellLabel(photo)}
      data-index={index}
      data-photo={photo.id}
      className={photo.marked ? "cell marked" : "cell"}
      style={{ width: size, height: size }}
      tabIndex={focusable ? 0 : -1}
      title={photo.marked ? t("grid-marked-tooltip", { name: photo.name }) : photo.name}
      onClick={onClick}
      onDoubleClick={() => onOpen?.(photo)}
      onContextMenu={onMenu}
    >
      {label ? (
        <div className="placeholder">{label}</div>
      ) : (
        <ThumbnailImage
          id={photo.id}
          version={state?.version ?? 0}
          placeholder={<div className="placeholder" />}
        />
      )}
      {photo.unreadable && (
        <span className="badge badge-warning" title={t("grid-unreadable")}>
          <CircleAlert className="icon" aria-hidden />
        </span>
      )}
      {photo.edited && (
        <span className="badge badge-edited" title={t("grid-edited")}>
          <SlidersHorizontal className="icon" aria-hidden />
        </span>
      )}
      {downloading && (
        <span
          className="badge badge-cloud"
          role="img"
          aria-label={t("grid-downloading")}
          title={t("grid-downloading")}
        >
          <LoaderCircle className="icon viewer-spinner" aria-hidden />
        </span>
      )}
      {/* Only where the tile doesn't say so already (LIB-9). */}
      {!downloading && photo.cloudOnly && !state?.cloudOnly && (
        <span
          className="badge badge-cloud"
          role="img"
          aria-label={t("grid-cloud-only")}
          title={t("grid-cloud-only")}
        >
          <Cloud className="icon" aria-hidden />
        </span>
      )}
      {photo.rating > 0 && (
        <span className="badge badge-rating" aria-hidden>
          {Array.from({ length: photo.rating }, (_, star) => (
            <Star key={star} className="star" />
          ))}
        </span>
      )}
      {/* On the photo while it's hovered (BRW-10, INT-5): the keyboard has
          [, ] and A for the selection, so these aren't in the tab order,
          and a click leaves the focus where it was. */}
      {onQuick && (
        <div className="cell-actions" onMouseDown={(event) => event.preventDefault()}>
          {(
            [
              ["left", RotateCcwSquare, "quick-rotate-left"],
              ["right", RotateCwSquare, "quick-rotate-right"],
              ["enhance", Sparkles, "quick-enhance"],
            ] as const
          ).map(([action, Icon, label]) => (
            <button
              key={action}
              type="button"
              className="cell-action"
              tabIndex={-1}
              aria-label={t(label)}
              title={t(label)}
              onClick={(event) => {
                // Not a click on the cell, which would select it.
                event.stopPropagation();
                onQuick(photo.id, action);
              }}
              onDoubleClick={(event) => event.stopPropagation()}
            >
              <Icon className="icon" aria-hidden />
            </button>
          ))}
        </div>
      )}
    </div>
  );
}
