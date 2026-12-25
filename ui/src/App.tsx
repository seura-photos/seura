import { useEffect } from "react";
import { About } from "./About";
import { commands, events } from "./bindings";
import { CleanUp } from "./CleanUp";
import { ConfirmDelete } from "./ConfirmDelete";
import { ConfirmReview } from "./ConfirmReview";
import { ConfirmEnhance } from "./ConfirmEnhance";
import { ConfirmOpen } from "./ConfirmOpen";
import { Editor } from "./Editor";
import { ExportDialog } from "./ExportDialog";
import { ExportSummary } from "./ExportSummary";
import { PasteDialog } from "./PasteDialog";
import { editsKey, isExport, isField, isSettingsKey } from "./keys";
import { Library } from "./Library";
import { measure, measureExport, measureSliders } from "./measure";
import { t } from "./messages";
import { RenderCheck } from "./RenderCheck";
import { Review } from "./Review";
import { SettingsDialog } from "./Settings";
import { TagPicker } from "./TagPicker";
import { libraryShowing, useStore } from "./store";
import { Viewer } from "./Viewer";
import { Welcome } from "./Welcome";

/**
 * The window's views: the Library, with Review, the Viewer or the Editor over it.
 */
export function App() {
  const dev = useStore((state) => state.dev);
  const editing = useStore((state) => state.editing);
  const welcome = useStore((state) => state.welcome);
  const viewing = useStore((state) => state.viewing);
  const reviewing = useStore((state) => state.reviewing !== null);
  // What the Viewer goes back to: the folder, or the tag (TAG-5).
  const folderName = useStore((state) =>
    state.search !== null
      ? t("search-back")
      : (state.tag ?? state.folders.find((folder) => folder.id === state.folderId)?.name ?? ""),
  );

  useEffect(() => {
    void useStore
      .getState()
      .start()
      .then(() => {
        // SEURA_MEASURE=1: the release build measures itself (M2 slice 10);
        // SEURA_MEASURE=sliders, the Editor's sliders (PRF-6); and
        // SEURA_MEASURE=export, exporting (M5 slice 9).
        const dev = useStore.getState().dev;
        if (dev?.measureSliders) void measureSliders();
        else if (dev?.measureExport) void measureExport();
        else if (dev?.measure) void measure();
      });
    void useStore.getState().loadNewPhotos();
    const subscriptions = [
      events.libraryChanged.listen(() => {
        useStore.setState(({ libraryVersion }) => ({ libraryVersion: libraryVersion + 1 }));
        void useStore.getState().loadFolders();
        void useStore.getState().refreshReview();
        void useStore.getState().loadNewPhotos();
      }),
      // Finished thumbnails arrive in batches, about ten a second.
      events.thumbnailsReady.listen(({ payload }) => useStore.getState().thumbnailsReady(payload)),
      events.enhanceDownload.listen(({ payload }) => useStore.getState().enhanceDownload(payload)),
      events.exportProgress.listen(({ payload }) => useStore.getState().exportProgress(payload)),
      events.scanProgress.listen(({ payload }) => useStore.setState({ progress: payload })),
      events.quitRequested.listen(() => void useStore.getState().quit()),
      events.updateSaveRequested.listen(() => void useStore.getState().saveForUpdate()),
      events.deletionExplained.listen(({ payload }) =>
        useStore.getState().explainDeletion(payload),
      ),
      // Menu commands take the same path as the buttons (ACC-4).
      events.menuCommand.listen(({ payload }) => {
        const store = useStore.getState();
        // The Welcome screen writes nothing until Get started (SET-1).
        if (store.welcome !== null) return;
        if (typeof payload === "object") {
          // A preset from the Edit menu (PRE-4), onto the chosen photos.
          void store.applyPreset(store.chosenPhotos(), payload.applyPreset);
        } else if (payload === "addFolder") void store.addFolder();
        else if (payload === "undo" || payload === "redo") {
          // In the Editor, the photo's own history (EDT-9).
          if (store.editing !== null) {
            store.editorStep?.(payload === "undo");
            return;
          }
          // In a text field, the menu's Undo is the field's own.
          const focused = document.activeElement;
          if (focused instanceof HTMLInputElement || focused instanceof HTMLTextAreaElement)
            document.execCommand(payload);
          else void store[payload]();
        } else if (payload === "delete") {
          // In a text field, Cmd+Delete deletes to the start of the line, as
          // it would without the menu's shortcut.
          const focused = document.activeElement;
          if (focused instanceof HTMLInputElement || focused instanceof HTMLTextAreaElement) {
            focused.setRangeText("", 0, focused.selectionEnd ?? 0, "start");
            focused.dispatchEvent(new Event("input", { bubbles: true }));
            // In a review, photos are only marked (REV-4).
          } else if (!store.reviewing) void store.askDelete(store.chosenPhotos());
        } else if (payload === "selectAll") {
          // A text field's own text, or the Library's photos when nothing
          // covers it: the Viewer, a review and dialogs are all dialogs.
          if (isField(document.activeElement)) document.execCommand("selectAll");
          else if (
            store.editing === null &&
            !document.querySelector('[role="dialog"], [role="alertdialog"]')
          )
            store.selectAllPhotos();
        } else if (payload === "export") void store.askExport(store.chosenPhotos());
        else if (payload === "cleanUp") store.askCleanUp();
        else if (payload === "copyEdits") void store.copyEdits();
        else if (payload === "pasteEdits") void store.askPaste(store.chosenPhotos());
        else if (payload === "showInFolder") void store.showInFolder(store.chosenPhotos());
        else void store.openInDefaultApp(store.chosenPhotos());
      }),
    ];
    return () => {
      for (const subscription of subscriptions) void subscription.then((stop) => stop());
    };
  }, []);

  // Ctrl+E and copying and pasting edits, in every view (user flows,
  // "Keyboard"). Dialogs keep their keys to themselves, so these don't reach
  // one that's open (dialogKeys).
  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      const store = useStore.getState();
      const edits = editsKey(event);
      if (edits) {
        event.preventDefault();
        if (edits === "copy") void store.copyEdits();
        else void store.askPaste(store.chosenPhotos());
      } else if (isExport(event)) {
        event.preventDefault();
        void store.askExport(store.chosenPhotos());
      } else if (isSettingsKey(event) && store.welcome === null) {
        event.preventDefault();
        store.setSettings(true);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  // The macOS menu bar's photo commands are on while a photo is chosen (BRW-8).
  const anyChosen = useStore(
    (state) =>
      state.editing !== null ||
      // A review hides the Library's selection, and its summary shows no photo.
      (state.reviewing
        ? !state.reviewing.summary
        : state.viewing !== null || state.selection.ids.size > 0),
  );
  useEffect(() => {
    void commands.photosChosen(anyChosen);
  }, [anyChosen]);

  // An update waits for a review to end (SET-4).
  useEffect(() => {
    void commands.reviewing(reviewing);
  }, [reviewing]);

  // And its Clean Up… while the Library is showing (CLN-1).
  const inLibrary = useStore(libraryShowing);
  const started = dev !== null;
  useEffect(() => {
    if (started) void commands.libraryShowing(inLibrary);
  }, [started, inLibrary]);

  if (dev === null) return null;
  if (dev.renderCheck) return <RenderCheck settings={dev.checkSettings} />;

  // Developer switches are easy to leave set in a terminal, so they're always shown.
  const switches = dev.active.length > 0 && (
    <p className="dev-switches" role="note">
      {t("dev-switches-on", { switches: dev.active.join(", ") })}
    </p>
  );
  // One column: the developer-switch line, if any, takes its height from the
  // view below rather than pushing it past the window's edge.
  return (
    <div className="window">
      {switches}
      {welcome ? (
        <Welcome info={welcome} />
      ) : (
        // The Viewer and the Editor open over the Library, which stays as it
        // was behind them, so Esc returns to the same scroll position
        // (BRW-5). While the Editor is open, the Viewer it came from waits
        // closed, and opens again on the photo the Editor ends on.
        <div className="views">
          <Library inert={reviewing || viewing !== null || editing !== null} />
          {reviewing && editing === null && <Review forceWebgl2={dev.forceWebgl2} />}
          {viewing !== null && editing === null && (
            <Viewer folder={folderName} forceWebgl2={dev.forceWebgl2} />
          )}
          {editing !== null && <Editor id={editing} forceWebgl2={dev.forceWebgl2} />}
        </div>
      )}
      <ConfirmOpen />
      <ConfirmEnhance />
      <ConfirmDelete />
      <ConfirmReview />
      <ExportDialog />
      <ExportSummary />
      <PasteDialog />
      <TagPicker />
      <About />
      <SettingsDialog />
      <CleanUp />
    </div>
  );
}
