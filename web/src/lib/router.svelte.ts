// A small history router: the path picks the screen, and links go through
// `navigate` so the page doesn't reload.

export type Route =
  | { name: "home" }
  | { name: "new" }
  | { name: "admin" }
  | { name: "admin-game"; slug: string }
  | { name: "admin-watch"; slug: string }
  | { name: "admin-user"; id: number }
  | { name: "login"; token: string | null; error: string | null }
  | { name: "game"; slug: string; invite: string | null }
  | { name: "watch"; token: string }
  | { name: "ending"; slug: string | null; token: string | null }
  | { name: "missing" };

function parse(url: URL): Route {
  const path = url.pathname.replace(/\/+$/, "") || "/";
  if (path === "/") return { name: "home" };
  if (path === "/new") return { name: "new" };
  if (path === "/admin") return { name: "admin" };
  const adminGame = path.match(/^\/admin\/games\/([a-z0-9-]+)(\/watch)?$/);
  if (adminGame) return adminGame[2] ? { name: "admin-watch", slug: adminGame[1]! } : { name: "admin-game", slug: adminGame[1]! };
  const adminUser = path.match(/^\/admin\/users\/(\d+)$/);
  if (adminUser) return { name: "admin-user", id: Number(adminUser[1]) };
  if (path === "/login") return { name: "login", token: url.searchParams.get("token"), error: url.searchParams.get("error") };
  const ending = path.match(/^\/(g|watch)\/([A-Za-z0-9-]+)\/ending$/);
  if (ending) return ending[1] === "g" ? { name: "ending", slug: ending[2]!, token: null } : { name: "ending", slug: null, token: ending[2]! };
  const game = path.match(/^\/g\/([a-z0-9-]+)$/);
  if (game) return { name: "game", slug: game[1]!, invite: url.searchParams.get("invite") };
  const watch = path.match(/^\/watch\/([A-Za-z0-9]+)$/);
  if (watch) return { name: "watch", token: watch[1]! };
  return { name: "missing" };
}

class Router {
  route = $state<Route>(parse(new URL(location.href)));

  constructor() {
    addEventListener("popstate", () => (this.route = parse(new URL(location.href))));
  }

  navigate(to: string, { replace = false } = {}) {
    if (replace) history.replaceState(null, "", to);
    else history.pushState(null, "", to);
    this.route = parse(new URL(location.href));
    scrollTo(0, 0);
  }
}

export const router = new Router();

/// For `<a href=... onclick={link}>`: follows the link without reloading.
export function link(event: MouseEvent) {
  if (event.defaultPrevented || event.button !== 0 || event.metaKey || event.ctrlKey || event.shiftKey || event.altKey) return;
  const anchor = event.currentTarget as HTMLAnchorElement;
  if (anchor.origin !== location.origin) return;
  event.preventDefault();
  router.navigate(anchor.pathname + anchor.search);
}
