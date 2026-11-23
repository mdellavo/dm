// One game, kept live: loaded once, then changed by the events the server pushes.
// Events come over an EventSource, which resumes from the last one it saw by
// itself; if that keeps failing, long polling takes over.
//
// A spectator follows a game the same way, through its spectator link: the server
// sends them less, and turning the link off ends it.

import { ApiError, get, post } from "./api";
import type { ChatMessage, Draft, GameEvent, GameView, Journal, LobbyView, Pending, PlayedRound, WatchView } from "./types";

/// Event kinds that change so much it's simplest to fetch the game again.
const REFETCH = new Set(["round_played", "round_failed", "paused", "game_started", "member_joined", "member_left", "game_over", "join_requested", "request_decided", "watch_changed", "world_changed", "rewound"]);
const LINK_OFF = "The party has stopped sharing this game. Ask them for a new link.";
const REMOVED = "You've been taken out of this game by the people who run the server.";

/// Which game to follow: by its address, as a member or someone with its link, or
/// by its spectator link's token.
/// A game you're in, one you watch by its spectator link, or (for admins) any game.
export type Following = { slug: string } | { watch: string } | { admin: string };
const FAILURES_BEFORE_POLLING = 3;
/// Chat comes a page at a time, as the server sends it.
const CHAT_PAGE = 50;
const TRANSPORT_KEY = "dm.transport";

/// Whether to skip event streams and long poll from the start: for networks whose
/// proxies hold streams back, and for testing. `?transport=poll` in the address
/// turns it on and remembers it; `?transport=stream` turns it off again.
function prefersPolling(): boolean {
  const asked = new URLSearchParams(location.search).get("transport");
  try {
    if (asked === "poll" || asked === "stream") localStorage.setItem(TRANSPORT_KEY, asked);
    return (asked ?? localStorage.getItem(TRANSPORT_KEY)) === "poll";
  } catch {
    return asked === "poll";
  }
}

export class LiveGame {
  view = $state<GameView | LobbyView | WatchView | null>(null);
  error = $state<string | null>(null);
  /// The round the DM is playing right now, if any.
  thinking = $state<number | null>(null);
  /// The round being played as it's written, over an event stream. Long polling
  /// only gets rounds once they're done.
  draft = $state<Draft | null>(null);
  /// What the party said for the round being played. The DM took these when the
  /// round started; anything said since waits in `pending` for the next.
  playing = $state<Pending[]>([]);
  /// The last time a round couldn't be played, and why.
  notice = $state<string | null>(null);
  /// A notice from the people who run the server, shown until it's put away.
  announcement = $state<{ text: string; at: number } | null>(null);
  online = $state<number[]>([]);
  /// How many spectators have the game open.
  watching = $state(0);
  connection = $state<"connecting" | "live" | "polling" | "offline">("connecting");
  /// Party chat, oldest first: what the game came with, what's arrived since, and
  /// any older pages fetched.
  chat = $state<ChatMessage[]>([]);
  olderChat = $state(true);

  #slug: string;
  /// Where the game's API lives: `/games/{slug}`, or `/watch/{token}` for a spectator.
  #base: string;
  #seq = 0;
  #source: EventSource | null = null;
  #closed = false;
  #failures = 0;
  #refetching: Promise<void> | null = null;
  /// Set when a refetch is asked for while one is under way, which may have read
  /// the game too early to include what it was asked for.
  #again = false;
  #polling = false;

  constructor(following: Following) {
    this.#slug = "slug" in following ? following.slug : "";
    this.#base = "slug" in following ? `/games/${following.slug}` : "watch" in following ? `/watch/${following.watch}` : `/admin/games/${following.admin}/view`;
  }

  /// The game, if you're in it.
  get game(): GameView | null {
    return this.view?.member ? this.view : null;
  }

  /// The game, if you're watching it through its spectator link.
  get watched(): WatchView | null {
    return this.view && "spectator" in this.view ? this.view : null;
  }

  async load() {
    try {
      const view = await get<GameView | LobbyView | WatchView>(this.#base);
      this.#take(view);
      this.error = null;
    } catch (error) {
      this.#failed(error);
    }
  }

  #failed(error: unknown) {
    const linkOff = this.#base.startsWith("/watch/") && error instanceof ApiError && error.status === 404;
    this.error = linkOff ? LINK_OFF : (error as Error).message;
    if (linkOff) this.close();
  }

  #take(view: GameView | LobbyView | WatchView) {
    this.view = view;
    if (view.member || "spectator" in view) {
      // Events after the view's last were applied to the old one, and the new one
      // may have been read before them, so it could be missing them.
      if (view.last_seq < this.#seq) this.#refetch();
      this.#seq = Math.max(this.#seq, view.last_seq);
      this.thinking = view.playing;
      if (view.playing === null) this.draft = null;
      // A pause from before the page opened, whose event it never saw. A failed
      // round's notice comes only as an event, so this doesn't clear it.
      if (view.paused && view.playing === null) this.notice = view.paused;
      this.online = view.members.filter((member) => member.online).map((member) => member.user_id);
      this.watching = view.watching;
      if (view.member) {
        this.#mergeChat(view.chat);
        if (view.chat.length < CHAT_PAGE) this.olderChat = false;
      }
      if (!this.#source && !this.#polling && !this.#closed) {
        if (prefersPolling()) this.#poll();
        else this.#connect();
      }
    }
  }

  #connect() {
    const source = new EventSource(`/api${this.#base}/events?after=${this.#seq}`);
    this.#source = source;
    source.onopen = () => {
      this.connection = "live";
      this.#failures = 0;
    };
    source.onmessage = (message) => {
      this.#failures = 0;
      this.#apply(JSON.parse(message.data));
    };
    source.onerror = () => {
      this.#failures += 1;
      this.connection = "connecting";
      if (this.#failures >= FAILURES_BEFORE_POLLING || source.readyState === EventSource.CLOSED) {
        source.close();
        this.#source = null;
        if (!this.#closed) this.#poll();
      }
    };
  }

  async #poll() {
    if (this.#polling) return;
    this.#polling = true;
    this.connection = "polling";
    // The server counts a poller as here from their first poll, but only says so when
    // that poll returns, which can take a while; you're here in the meantime.
    const me = this.game?.me.user_id;
    if (me !== undefined && !this.online.includes(me)) this.online = [...this.online, me];
    while (!this.#closed) {
      try {
        const polled = await get<{ events: GameEvent[]; online: number[]; watching: number; last_seq?: number | null }>(`${this.#base}/poll?after=${this.#seq}`);
        this.online = polled.online;
        this.watching = polled.watching;
        for (const event of polled.events) this.#apply(event);
        // A spectator isn't sent everything, so the server says how far it read.
        if (polled.last_seq) this.#seq = Math.max(this.#seq, polled.last_seq);
      } catch (error) {
        if (error instanceof ApiError && error.status === 404) {
          this.#failed(error);
          return;
        }
        this.connection = "offline";
        await new Promise((resolve) => setTimeout(resolve, 5000));
        this.connection = "polling";
      }
    }
  }

  #apply(event: GameEvent) {
    if (event.kind === "presence") {
      this.online = event.payload.online;
      this.watching = event.payload.watching ?? 0;
      return;
    }
    if (event.kind === "narrating") {
      if (this.thinking === null || event.payload.round === this.thinking) this.draft = event.payload;
      return;
    }
    if (event.kind === "watch_closed") {
      this.error = LINK_OFF;
      this.close();
      return;
    }
    if (event.kind === "removed") {
      this.error = REMOVED;
      this.close();
      return;
    }
    if (event.seq !== undefined) {
      if (event.seq <= this.#seq) return;
      this.#seq = event.seq;
    }
    const game = this.game ?? this.watched;
    switch (event.kind) {
      case "chat":
        this.#mergeChat([event.payload.message]);
        break;
      case "action": {
        // The view may already have it: it's read after its last event's number.
        const action = event.payload.action;
        const known = game?.pending.some((p) => p.sent_at === action.sent_at && p.user_id === action.user_id && p.text === action.text);
        if (game && !known && event.payload.round === game.round) game.pending = [...game.pending, action];
        break;
      }
      case "round_started":
        // Already known from the view, which says which round is being played, or
        // already played: its pending actions are for the next round.
        if (game && (game.round > event.payload.round || this.thinking === event.payload.round)) break;
        this.thinking = event.payload.round;
        this.notice = null;
        if (game) {
          this.playing = game.pending;
          game.pending = [];
        }
        break;
      case "round_played": {
        // The event carries the round and the world after it, so they're shown at
        // once, in the same update that clears the round being played. Waiting for
        // the refetch left the story without either for a moment.
        const played: PlayedRound | undefined = event.payload.round;
        if (game && played && !game.rounds.some((round) => round.round === played.round)) {
          game.rounds = [...game.rounds, played];
          if (event.payload.state) game.state = event.payload.state;
          game.round = Math.max(game.round, played.round + 1);
        }
        this.thinking = null;
        this.draft = null;
        this.playing = [];
        if (game) game.plays_at = null;
        break;
      }
      case "announcement":
        this.announcement = { text: event.payload.text, at: event.payload.at };
        break;
      case "world_changed":
        // An admin put the world right; it's shown at once, and the refetch follows.
        if (game && event.payload.state) game.state = event.payload.state;
        break;
      case "round_timer":
        // A countdown for the round being waited for.
        if (game && event.payload.round === game.round) game.plays_at = event.payload.plays_at;
        break;
      case "round_failed":
      case "paused":
        // A failed round's actions go back to waiting, and come with the refetch.
        this.thinking = null;
        this.draft = null;
        this.playing = [];
        this.notice = event.payload.reason;
        break;
    }
    if (REFETCH.has(event.kind)) this.#refetch();
  }

  /// Fetches the game again, one fetch at a time. One asked for during another runs
  /// once that's done.
  #refetch() {
    if (this.#refetching) {
      this.#again = true;
      return;
    }
    this.#refetching = this.load().finally(() => {
      this.#refetching = null;
      if (this.#again && !this.#closed) {
        this.#again = false;
        this.#refetch();
      }
    });
  }

  #mergeChat(messages: ChatMessage[]) {
    const byId = new Map(this.chat.map((message) => [message.id, message]));
    for (const message of messages) byId.set(message.id, message);
    this.chat = [...byId.values()].sort((a, b) => a.id - b.id);
  }

  /// The party's journal: everyone and everything it has seen so far.
  journal(): Promise<Journal> {
    return get<Journal>(`${this.#base}/journal`);
  }

  async say(text: string) {
    const { message } = await post<{ message: ChatMessage }>(`/games/${this.#slug}/chat`, { text });
    this.#mergeChat([message]);
  }

  /// Fetches the page of chat before the oldest message shown.
  async loadOlderChat() {
    const before = this.chat[0]?.id;
    const { messages } = await get<{ messages: ChatMessage[] }>(`/games/${this.#slug}/chat${before ? `?before=${before}` : ""}`);
    if (messages.length < CHAT_PAGE) this.olderChat = false;
    this.#mergeChat(messages);
  }

  async act(text: string) {
    await post(`/games/${this.#slug}/actions`, { text });
  }

  async go() {
    await post(`/games/${this.#slug}/go`);
  }

  async start() {
    await post(`/games/${this.#slug}/start`);
    await this.load();
  }

  async end() {
    await post(`/games/${this.#slug}/end`);
    await this.load();
  }

  async invite(): Promise<string> {
    const { url } = await post<{ url: string }>(`/games/${this.#slug}/invites`, { uses: 5 });
    return url;
  }

  /// Joins with an invite link's token, or without one if your address was invited.
  async join(invite?: string) {
    this.#take(await post<GameView>(`/games/${this.#slug}/join`, invite ? { invite } : {}));
  }

  async requestToJoin() {
    await post(`/games/${this.#slug}/requests`);
    await this.load();
  }

  async decide(id: number, approve: boolean) {
    try {
      await post(`/games/${this.#slug}/requests/${id}`, { approve });
    } finally {
      await this.load();
    }
  }

  /// Turns the spectator link on, as a new link, or off. Returns the link.
  async setWatching(on: boolean): Promise<string | null> {
    const { watch_url } = await post<{ watch_url: string | null }>(`/games/${this.#slug}/watch`, { on });
    await this.load();
    return watch_url;
  }

  async inviteEmail(email: string) {
    await post(`/games/${this.#slug}/email-invites`, { email });
  }

  close() {
    this.#closed = true;
    this.#source?.close();
    this.#source = null;
  }
}
