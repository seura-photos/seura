import { Ellipsis } from "lucide-react";
import { useRef, useState } from "react";
import { Menu } from "./Menu";
import { t } from "./messages";
import { libraryShowing, system, useStore } from "./store";

/**
 * Windows' ⋯ button, at the right end of the toolbar in every view: the
 * commands for the whole app, which macOS has in its menu bar (ACC-4). Each
 * platform has one place for them, so there's none on a Mac. Clean up is
 * about the library, so it's off while a photo is open or in a review.
 */
export function MoreButton() {
  const setAbout = useStore((state) => state.setAbout);
  const setSettings = useStore((state) => state.setSettings);
  const askCleanUp = useStore((state) => state.askCleanUp);
  const inLibrary = useStore(libraryShowing);
  const button = useRef<HTMLButtonElement>(null);
  // Where the menu opens: below the button, its right edge on the button's.
  const [menu, setMenu] = useState<{ x: number; y: number } | null>(null);
  if (system === "mac") return null;

  return (
    <>
      <button
        ref={button}
        type="button"
        className="more-button"
        aria-label={t("more")}
        title={t("more")}
        aria-haspopup="menu"
        aria-expanded={menu !== null}
        onClick={() => {
          const box = button.current?.getBoundingClientRect();
          if (box) setMenu({ x: box.right, y: box.bottom + 4 });
        }}
      >
        <Ellipsis className="icon" aria-hidden />
      </button>
      {menu && (
        <Menu label={t("more")} x={menu.x} y={menu.y} align="end" onClose={() => setMenu(null)}>
          <button
            type="button"
            role="menuitem"
            className="menu-item"
            onClick={() => {
              setMenu(null);
              setSettings(true);
            }}
          >
            {t("more-settings")}
          </button>
          <button
            type="button"
            role="menuitem"
            className="menu-item"
            disabled={!inLibrary}
            onClick={() => {
              setMenu(null);
              askCleanUp();
            }}
          >
            {t("more-clean-up")}
          </button>
          <button
            type="button"
            role="menuitem"
            className="menu-item"
            onClick={() => {
              setMenu(null);
              setAbout(true);
            }}
          >
            {t("more-about")}
          </button>
        </Menu>
      )}
    </>
  );
}
