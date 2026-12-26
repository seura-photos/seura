import { useSyncExternalStore } from "react";

/** Calls `changed` whenever the screen's pixel ratio changes. A media query
 * names one ratio, so each change needs a new one. */
function subscribe(changed: () => void) {
  let query: MediaQueryList | undefined;
  const listen = () => {
    // jsdom has no matchMedia.
    query = window.matchMedia?.(`(resolution: ${window.devicePixelRatio}dppx)`);
    query?.addEventListener("change", again);
  };
  const again = () => {
    query?.removeEventListener("change", again);
    listen();
    changed();
  };
  listen();
  return () => query?.removeEventListener("change", again);
}

/**
 * Device pixels to a CSS pixel, now and after it changes: the window moved to
 * a screen with another scaling, or the scaling was changed. The size in CSS
 * pixels can stay the same then, so nothing else would say that photos need
 * more pixels to stay sharp (DSP-1).
 */
export function usePixelRatio(): number {
  return useSyncExternalStore(subscribe, () => window.devicePixelRatio);
}
