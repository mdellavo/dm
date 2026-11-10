// Notifications on the player's devices, through the browser's push service and the
// service worker (public/sw.js). The server sends them when a round is played and
// the player doesn't have the game open (crates/dm-server/src/push.rs).

import { ApiError, get, post } from "./api";

/// Whether this browser can get notifications from a web page at all.
export const supported = typeof window !== "undefined" && "serviceWorker" in navigator && "PushManager" in window && "Notification" in window;

/// An iPhone or iPad, where notifications only work once the game is on the Home
/// Screen and opened from there.
export const needsInstall =
  !supported &&
  typeof navigator !== "undefined" &&
  (/iPad|iPhone|iPod/.test(navigator.userAgent) || (navigator.platform === "MacIntel" && navigator.maxTouchPoints > 1)) &&
  !matchMedia("(display-mode: standalone)").matches;

/// Starts the service worker, so notifications show and taps on them open the game.
export function registerWorker() {
  if (!("serviceWorker" in navigator)) return;
  navigator.serviceWorker.register("/sw.js").catch((error) => console.warn("No service worker:", error));
}

let key: Promise<string | null> | null = null;

/// The server's public key for subscribing, or null if it sends no notifications.
export function serverKey(): Promise<string | null> {
  key ??= get<{ public_key: string }>("/push/key").then(
    (answer) => answer.public_key,
    (error) => {
      if (!(error instanceof ApiError && error.status === 404)) key = null;
      return null;
    },
  );
  return key;
}

export type Turned = "on" | "blocked" | "unavailable";

/// Asks to show notifications (the browser's prompt, the first time), subscribes
/// this device, and tells the server about it.
export async function turnOnDevice(): Promise<Turned> {
  const publicKey = await serverKey();
  if (!supported || !publicKey) return "unavailable";
  const permission = Notification.permission === "default" ? await Notification.requestPermission() : Notification.permission;
  if (permission !== "granted") return "blocked";
  const registration = await navigator.serviceWorker.ready;
  let subscription = await registration.pushManager.getSubscription();
  // One made with another server key can't be used here: start again.
  if (subscription && !sameKey(subscription.options.applicationServerKey, publicKey)) {
    await subscription.unsubscribe();
    subscription = null;
  }
  subscription ??= await registration.pushManager.subscribe({ userVisibleOnly: true, applicationServerKey: bytes(publicKey) });
  await post("/push/subscriptions", subscription.toJSON());
  return "on";
}

/// Whether the player has said no to notifications for this site.
export const blocked = () => supported && Notification.permission === "denied";

function bytes(base64url: string): Uint8Array<ArrayBuffer> {
  const base64 = (base64url + "===".slice((base64url.length + 3) % 4)).replace(/-/g, "+").replace(/_/g, "/");
  return Uint8Array.from(atob(base64), (c) => c.charCodeAt(0));
}

function sameKey(key: ArrayBuffer | null, publicKey: string): boolean {
  if (!key) return false;
  const mine = new Uint8Array(key);
  const theirs = bytes(publicKey);
  return mine.length === theirs.length && mine.every((byte, index) => byte === theirs[index]);
}
