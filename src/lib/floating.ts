import {
  useLayoutEffect,
  useState,
  type CSSProperties,
  type RefObject,
} from "react";

/** Space kept between a menu and the window's edge. */
const MARGIN = 8;
/** Gap between the button and its menu. */
const GAP = 6;

/** Where an open menu goes, given its button's box, its height and the window's size. */
export function placeFloating(
  box: Pick<DOMRect, "top" | "bottom" | "left" | "right">,
  height: number,
  viewport: { width: number; height: number },
): CSSProperties {
  const right = Math.max(MARGIN, viewport.width - box.right);
  const below = viewport.height - box.bottom - GAP - MARGIN;
  const above = box.top - GAP - MARGIN;
  if (below >= height)
    return { position: "fixed", right, top: box.bottom + GAP, bottom: "auto" };
  if (above >= height)
    return {
      position: "fixed",
      right,
      bottom: viewport.height - box.top + GAP,
      top: "auto",
    };
  // Fits on neither side: open beside the button instead, moved up or down as far
  // as needed to stay in the window, and scroll only when the window is too short.
  const room = viewport.height - 2 * MARGIN;
  const middle = (box.top + box.bottom) / 2;
  const top = Math.min(
    Math.max(MARGIN, middle - height / 2),
    Math.max(MARGIN, viewport.height - MARGIN - height),
  );
  return {
    position: "fixed",
    right: Math.max(MARGIN, viewport.width - box.left + GAP),
    top,
    bottom: "auto",
    ...(height > room ? { maxHeight: room, overflowY: "auto" as const } : {}),
  };
}

/**
 * Position an open menu against the viewport, so scrolling lists never clip it.
 * It opens below its button, else above it, else beside it. Its height is measured once it is drawn (the anchor's last child); content
 * that arrives later, like a list still loading, counts as `estimatedHeight`.
 */
export function useFloating(
  open: boolean,
  anchor: RefObject<HTMLElement | null>,
  estimatedHeight = 360,
): CSSProperties | undefined {
  const [style, setStyle] = useState<CSSProperties>();
  useLayoutEffect(() => {
    if (!open || !anchor.current) return;
    const place = () => {
      const element = anchor.current!;
      const menu = element.lastElementChild as HTMLElement | null;
      const height = Math.max(estimatedHeight, menu?.scrollHeight ?? 0);
      setStyle(
        placeFloating(element.getBoundingClientRect(), height, {
          width: window.innerWidth,
          height: window.innerHeight,
        }),
      );
    };
    place();
    window.addEventListener("resize", place);
    window.addEventListener("scroll", place, true);
    return () => {
      window.removeEventListener("resize", place);
      window.removeEventListener("scroll", place, true);
    };
  }, [open, anchor, estimatedHeight]);
  return open ? style : undefined;
}
