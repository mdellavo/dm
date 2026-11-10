// Phone features that make play better where the browser has them: a buzz when
// something happens, keeping the screen on, the system share sheet, and counts in
// the tab title. Each one does nothing where it isn't supported.

/// A phone or tablet: a touch screen is the main way in.
export const touch = typeof matchMedia === "function" && matchMedia("(pointer: coarse)").matches;

const reducedMotion = () => typeof matchMedia === "function" && matchMedia("(prefers-reduced-motion: reduce)").matches;

/// Buzzes, on phones that can (Android; iPhones can't from a web page). Patterns
/// are kept short, and nothing buzzes while the page isn't being looked at.
export function buzz(pattern: number | number[]) {
  if (!touch || document.hidden || reducedMotion() || typeof navigator.vibrate !== "function") return;
  try {
    navigator.vibrate(pattern);
  } catch {}
}

export const BUZZ = {
  /// A roll's dice have landed.
  landed: 12,
  /// A natural 20.
  crit: [30, 40, 30, 40, 60],
  /// A round has been played, and the party can act again.
  yourMove: [20, 70, 20],
};

/// Keeps the screen on while `active` says so and the page is in view, so a phone
/// doesn't lock while the party waits on the DM or each other. Returns a function
/// that lets it go.
export function keepAwake(active: () => boolean): () => void {
  if (!touch || !("wakeLock" in navigator)) return () => {};
  let lock: WakeLockSentinel | null = null;
  let stopped = false;
  const sync = async () => {
    const want = !stopped && active() && document.visibilityState === "visible";
    if (want && !lock) {
      try {
        lock = await navigator.wakeLock.request("screen");
        lock.addEventListener("release", () => (lock = null));
      } catch {
        lock = null;
      }
    } else if (!want && lock) {
      await lock.release().catch(() => {});
      lock = null;
    }
  };
  // The browser lets the lock go whenever the page is hidden; take it again on return.
  document.addEventListener("visibilitychange", sync);
  sync();
  return () => {
    stopped = true;
    document.removeEventListener("visibilitychange", sync);
    void sync();
  };
}

/// Whether this browser has a share sheet (most phones do).
export const canShare = typeof navigator !== "undefined" && typeof navigator.share === "function";

/// Opens the system share sheet. False if it couldn't, or the player closed it.
export async function share(data: ShareData): Promise<boolean> {
  if (!canShare) return false;
  try {
    await navigator.share(data);
    return true;
  } catch {
    return false;
  }
}

/// Puts a count of what's new in the tab's title, and on the app's icon once it's
/// installed. Zero clears both.
export function showUnread(count: number, title: string) {
  document.title = count > 0 ? `(${count}) ${title}` : title;
  const badges = navigator as Navigator & { setAppBadge?: (count: number) => Promise<void>; clearAppBadge?: () => Promise<void> };
  try {
    if (count > 0) badges.setAppBadge?.(count)?.catch(() => {});
    else badges.clearAppBadge?.()?.catch(() => {});
  } catch {}
}
