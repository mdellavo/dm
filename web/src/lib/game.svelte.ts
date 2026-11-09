// One game, kept live: loaded once, then changed by the events the server pushes.
// Events come over an EventSource, which resumes from the last one it saw by
// itself; if that keeps failing, long polling takes over.

import { get, post } from "./api";
import type { ChatMessage, GameEvent, GameView, LobbyView } from "./types";

/// Event kinds that change so much it's simplest to fetch the game again.
const REFETCH = new Set(["round_played", "round_failed", "paused", "game_started", "member_joined", "game_over", "join_requested", "request_decided"]);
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
  view = $state<GameView | LobbyView | null>(null);
  error = $state<string | null>(null);
  /// The round the DM is playing right now, if any.
  thinking = $state<number | null>(null);
  /// The last time a round couldn't be played, and why.
  notice = $state<string | null>(null);
  online = $state<number[]>([]);
  connection = $state<"connecting" | "live" | "polling" | "offline">("connecting");
  /// Party chat, oldest first: what the game came with, what's arrived since, and
  /// any older pages fetched.
  chat = $state<ChatMessage[]>([]);
  olderChat = $state(true);

  #slug: string;
  #seq = 0;
  #source: EventSource | null = null;
  #closed = false;
  #failures = 0;
  #refetching: Promise<void> | null = null;
  #polling = false;

  constructor(slug: string) {
    this.#slug = slug;
  }

  get game(): GameView | null {
    return this.view?.member ? this.view : null;
  }

  async load() {
    try {
      const view = await get<GameView | LobbyView>(`/games/${this.#slug}`);
      this.#take(view);
      this.error = null;
    } catch (error) {
      this.error = (error as Error).message;
    }
  }

  #take(view: GameView | LobbyView) {
    this.view = view;
    if (view.member) {
      this.#seq = Math.max(this.#seq, view.last_seq);
      this.thinking = view.playing;
      this.online = view.members.filter((member) => member.online).map((member) => member.user_id);
      this.#mergeChat(view.chat);
      if (view.chat.length < CHAT_PAGE) this.olderChat = false;
      if (!this.#source && !this.#polling && !this.#closed) {
        if (prefersPolling()) this.#poll();
        else this.#connect();
      }
    }
  }

  #connect() {
    const source = new EventSource(`/api/games/${this.#slug}/events?after=${this.#seq}`);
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
        this.#poll();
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
        const { events, online } = await get<{ events: GameEvent[]; online: number[] }>(`/games/${this.#slug}/poll?after=${this.#seq}`);
        this.online = online;
        for (const event of events) this.#apply(event);
      } catch {
        this.connection = "offline";
        await new Promise((resolve) => setTimeout(resolve, 5000));
        this.connection = "polling";
      }
    }
  }

  #apply(event: GameEvent) {
    if (event.kind === "presence") {
      this.online = event.payload.online;
      return;
    }
    if (event.seq !== undefined) {
      if (event.seq <= this.#seq) return;
      this.#seq = event.seq;
    }
    const game = this.game;
    switch (event.kind) {
      case "chat":
        this.#mergeChat([event.payload.message]);
        break;
      case "action":
        if (game) game.pending = [...game.pending, event.payload.action];
        break;
      case "round_started":
        this.thinking = event.payload.round;
        this.notice = null;
        break;
      case "round_played":
        this.thinking = null;
        break;
      case "round_failed":
      case "paused":
        this.thinking = null;
        this.notice = event.payload.reason;
        break;
    }
    if (REFETCH.has(event.kind)) this.#refetch();
  }

  /// Fetches the game again, at most one fetch at a time.
  #refetch() {
    this.#refetching ??= this.load().finally(() => (this.#refetching = null));
  }

  #mergeChat(messages: ChatMessage[]) {
    const byId = new Map(this.chat.map((message) => [message.id, message]));
    for (const message of messages) byId.set(message.id, message);
    this.chat = [...byId.values()].sort((a, b) => a.id - b.id);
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

  async inviteEmail(email: string) {
    await post(`/games/${this.#slug}/email-invites`, { email });
  }

  close() {
    this.#closed = true;
    this.#source?.close();
    this.#source = null;
  }
}
