// Who's signed in.

import { ApiError, get, post } from "./api";
import type { User } from "./types";

const NEXT_KEY = "dm.next";

class Session {
  user = $state<User | null>(null);
  loaded = $state(false);

  async load() {
    try {
      this.user = await get<User>("/me");
    } catch (error) {
      if (!(error instanceof ApiError && error.status === 401)) throw error;
      this.user = null;
    } finally {
      this.loaded = true;
    }
  }

  async signOut() {
    await post("/auth/logout");
    this.user = null;
  }
}

export const session = new Session();

/// Where to go once signed in, kept across the trip to the email and back. It may
/// be another tab that finishes signing in, so this is local, not per tab.
export function rememberNext(path: string) {
  try {
    localStorage.setItem(NEXT_KEY, path);
  } catch {}
}

export function takeNext(): string | null {
  try {
    const next = localStorage.getItem(NEXT_KEY);
    localStorage.removeItem(NEXT_KEY);
    return next && next.startsWith("/") && !next.startsWith("//") ? next : null;
  } catch {
    return null;
  }
}
