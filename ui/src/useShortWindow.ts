import { type RefObject, useEffect, useState } from "react";

/**
 * Whether the window is short for the text size (wireframes, section 12):
 * the Library's heading and filters then scroll away with the photos. The
 * height is a container query in index.css (`.short-probe`), since only a
 * container query counts a rem as the app's own text size; the probe is one
 * pixel wide while it matches.
 */
export function useShortWindow(probe: RefObject<HTMLElement | null>): boolean {
  const [short, setShort] = useState(false);
  useEffect(() => {
    const element = probe.current;
    if (!element) return;
    const observer = new ResizeObserver(() =>
      setShort(element.getBoundingClientRect().width === 1),
    );
    observer.observe(element);
    return () => observer.disconnect();
  }, [probe]);
  return short;
}
