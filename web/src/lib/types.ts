// What the API sends, mirroring dm-server's JSON.

export interface User {
  id: number;
  email: string;
  display_name: string | null;
  /// Whether they may open the admin panel.
  admin?: boolean;
}

export interface AdminDay {
  day: string;
  users: number;
  games: number;
  rounds: number;
  cost_usd: number;
}

export interface AdminPanel {
  totals: { users: number; games: number; running: number; rounds: number; cost_usd: number };
  days: AdminDay[];
  recent_games: {
    slug: string;
    premise: string;
    status: Status;
    round: number;
    owner: string;
    players: number;
    created_at: number;
    updated_at: number;
    cost_usd: number;
  }[];
  settings: {
    model: string;
    effort: string | null;
    cost_limit_usd: number | null;
    game_cost_limit_usd: number | null;
    user_daily_cost_usd: number | null;
    max_active_games: number;
    max_games_per_user: number;
  };
}

/// A player as the admin panel lists them (`store::UserRow`).
export interface AdminUser {
  /// Their own daily budget, and everyone's, on the player's own page.
  daily_cost_usd?: number | null;
  server_daily_cost_usd?: number | null;
  id: number;
  email: string;
  name: string | null;
  admin: boolean;
  created_at: number;
  last_seen: number | null;
  games_owned: number;
  games_joined: number;
  games_active: number;
  actions: number;
  chat_messages: number;
  devices: number;
  cost_usd: number;
  cost_day_usd: number;
  disabled_at: number | null;
}

/// Everything about a game, for the admin panel (`admin::game`).
export interface AdminGameDetail {
  game: {
    slug: string;
    premise: string;
    status: Status;
    round: number;
    owner_id: number;
    tileset: string;
    tone: string;
    prompt: { id: string; title: string; length: string | null; difficulty: string | null; content: string | null } | null;
    updated_at: number;
    watch_link: boolean;
    watching: number;
    playing: boolean;
    paused: string | null;
    plays_at: number | null;
    /// Its own budget, over the server's per-game one.
    cost_limit_usd: number | null;
    server_cost_limit_usd: number | null;
  };
  /// Every attempt at its rounds, in numbers.
  stats: RoundStat[];
  counts: { created_at: number; chat_messages: number; log_entries: number; invites: number; join_requests: number };
  cost_usd: number;
  tries: number;
  party: {
    user_id: number;
    name: string;
    role: "owner" | "player";
    joined_at: number;
    notify: boolean;
    online: boolean;
    email: string | null;
    admin: boolean;
    disabled: boolean;
    character: Entity | null;
  }[];
  rounds: {
    round: number;
    summary: string;
    narration: string;
    actions: number;
    rolls: number;
    effects: number;
    speech: number;
    played_at: number | null;
    tries: number;
    cost_usd: number;
  }[];
  pending: Pending[];
  banned: { user_id: number; name: string | null; email: string; banned_at: number; banned_by: string | null }[];
  world: { quest: string; notes: string; weather: string | null; width: number; height: number; props: number; entities: Entity[] };
}

/// Everything about a player, for the admin panel (`admin::user`).
export interface AdminUserDetail {
  user: AdminUser;
  sessions: { created_at: number; last_seen: number; expires_at: number }[];
  devices: { service: string; created_at: number }[];
  games: AdminUserGame[];
  /// The games they're banned from.
  banned: { slug: string; premise: string; status: Status; banned_at: number; banned_by: string | null }[];
}

/// One of a player's games, for the admin panel (`store::UserGame`).
export interface AdminUserGame {
  slug: string;
  premise: string;
  status: Status;
  round: number;
  role: "owner" | "player";
  players: number;
  updated_at: number;
  cost_usd: number;
}

export type Status = "lobby" | "active" | "over";
export type Kind = "player" | "monster" | "npc" | "item" | "feature";

export interface Entity {
  id: string;
  kind: Kind;
  name: string;
  x: number;
  y: number;
  hp?: number;
  max_hp?: number;
  items?: string[];
  player?: string;
  look?: string;
  stats?: Record<string, number>;
  /// What it looks like or is, from the DM, shown when it's pointed at.
  description?: string;
  /// Every player's character has one; the DM may give one to anything else.
  sheet?: Sheet;
}

export type Ability = "str" | "dex" | "con" | "int" | "wis" | "cha";

/// A character's sheet, kept by the DM.
export interface Sheet {
  /// Like "Elf ranger". Missing until the DM fills it in.
  class?: string;
  level: number;
  xp: number;
  /// Armour class: what an attack must roll to hit.
  ac?: number;
  abilities?: Record<Ability, number>;
  /// Like "poisoned" or "hidden".
  conditions?: string[];
  talents?: Talent[];
  /// Carried items in hand or worn, by name as carried.
  equipped?: string[];
}

export interface Talent {
  name: string;
  description?: string;
}

export interface GameState {
  width: number;
  height: number;
  rows: string[];
  entities: Entity[];
  quest: string;
  /// What each carried item is, by its name in lower case.
  item_descriptions?: Record<string, string>;
  /// Fog of war: the squares the party has seen on this map, and those in sight now,
  /// a bit per square in each row's number. Missing in worlds from before fog.
  explored?: number[];
  visible?: number[];
  /// Rain, storm, snow, or fog outdoors; missing for clear skies.
  weather?: string;
  /// Scenery: looks drawn on squares, with no name or story.
  props?: Prop[];
  /// What the area on the map is called, when the DM named it.
  area?: string;
  /// In a fight, who acts in what order, quickest first, by id.
  initiative?: string[];
}

export interface Prop {
  look: string;
  x: number;
  y: number;
}

export interface Action {
  user_id: string;
  text: string;
  sent_at_ms: number;
}

/// One roll of the dice. Rounds played before each die's face was kept have no faces.
export interface Roll {
  reason: string;
  dice: string;
  sides: number;
  faces: number[];
  modifier: number;
  total: number;
}

export interface PlayedRound {
  round: number;
  actions: Action[];
  narration: string;
  summary: string;
  rolls: Roll[];
  /// What the DM suggested the party might do next. Older rounds have none.
  suggestions?: string[];
  /// What flew across the map: missiles and spells, drawn flying. Older rounds have none.
  effects?: Effect[];
  /// What things on the map said aloud, shown over their heads. Older rounds have none.
  speech?: Speech[];
}

/// A line said aloud by someone on the map.
export interface Speech {
  id: string;
  line: string;
}

/// Something that flew from one thing on the map to another.
export interface Effect {
  from: string;
  to: string;
  kind: "melee" | "arrow" | "bullet" | "laser" | "fire" | "frost" | "lightning" | "magic" | "rock" | "thrown";
  missed?: boolean;
}

export interface Member {
  user_id: number;
  role: "owner" | "player";
  name: string;
  entity_id: string;
  joined_at: number;
  /// Whether they get a notification on their devices when a round is played.
  notify: boolean;
}

export interface MemberView {
  user_id: number;
  name: string;
  role: "owner" | "player";
  entity_id: string;
  online: boolean;
}

export interface Pending {
  user_id: number | null;
  name: string | null;
  text: string;
  /// When it was sent, in milliseconds: with the player and text, what tells it apart.
  sent_at: number;
}

export interface GameSummary {
  slug: string;
  premise: string;
  status: Status;
  round: number;
  role: "owner" | "player";
  quest: string;
  updated_at: number;
}

export interface JoinRequest {
  id: number;
  user_id: number;
  name: string;
  status: "pending" | "approved" | "denied";
  created_at: number;
  decided_by: string | null;
}

export interface LobbyView {
  slug: string;
  premise: string;
  status: Status;
  round: number;
  member: false;
  party: string[];
  full: boolean;
  /// Who invited the address you signed in with, if anyone did.
  invited_by: string | null;
  /// Your latest request to join, if you've asked.
  request: { status: JoinRequest["status"]; decided_by: string | null; created_at: number } | null;
  /// Whether an admin removed you from it, so you can't join again.
  banned?: boolean;
}

export interface GameView {
  slug: string;
  premise: string;
  status: Status;
  round: number;
  owner_id: number;
  /// How the game's map is drawn unless a player picks otherwise.
  tileset: string;
  /// Its premise's tone, like "eerie" or "comedy", which picks its music.
  tone: string;
  /// How many players its library story suits, like "2-5", if it's from the library.
  best_party?: string | null;
  member: true;
  me: Member;
  members: MemberView[];
  state: GameState;
  pending: Pending[];
  rounds: PlayedRound[];
  last_seq: number;
  /// The round being played right now, if one is.
  playing: number | null;
  /// Why the next round is waiting, if the last try at it was paused.
  paused: string | null;
  /// When the waiting round plays by itself (ms since the epoch), if a timer is on.
  plays_at?: number | null;
  /// People waiting to be let in.
  requests: JoinRequest[];
  /// The latest chat messages, oldest first.
  chat: ChatMessage[];
  /// The link for watching the game without joining, if the owner has made one.
  watch_url: string | null;
  /// How many spectators have the game open.
  watching: number;
}

/// A game seen through its spectator link: the story, map and party, but not the
/// party's chat, who's asking to join, or the game's own address.
export interface WatchView {
  premise: string;
  status: Status;
  round: number;
  owner_id: number;
  tileset: string;
  tone: string;
  member: false;
  spectator: true;
  members: MemberView[];
  state: GameState;
  pending: Pending[];
  rounds: PlayedRound[];
  last_seq: number;
  playing: number | null;
  paused: string | null;
  plays_at?: number | null;
  watching: number;
}

/// The round being played, as the DM writes it: the dice so far and the narration
/// so far. Not stored; the round itself replaces it when it's done.
export interface Draft {
  round: number;
  rolls: Roll[];
  text: string;
}

export interface ChatMessage {
  id: number;
  user_id: number;
  name: string;
  text: string;
  at: number;
}

export interface GameEvent {
  seq?: number;
  kind: string;
  payload: any;
  at?: number;
}

export interface Prompt {
  id: string;
  title: string;
  blurb: string;
  /// The kind of story, like "fantasy" or "sci-fi".
  genre: string | null;
  tone: string;
  tileset: string | null;
  party: string | null;
  premise: string;
  /// How long it runs: "short", "medium" or "long".
  length: string | null;
  /// How hard: "easy", "normal" or "deadly".
  difficulty: string | null;
  /// How dark: "family", "teen" or "mature".
  content: string | null;
  /// The level characters start at, if not 1.
  level: number | null;
  credit: string | null;
  featured: boolean;
  new: boolean;
}

/// One attempt at a round, in numbers, for admins.
export interface RoundStat {
  game: string;
  round: number;
  played: boolean;
  model: string;
  cost_usd: number;
  input_tokens: number;
  output_tokens: number;
  cache_read_tokens: number;
  cache_write_tokens: number;
  requests: number;
  ms: number;
  refused: number;
  issues: string[];
  at: number;
}

/// One entry in the party's journal (`dm_engine::journal`).
export interface JournalEntry {
  name: string;
  /// monster, npc, feature, item, or carried.
  kind: string;
  look?: string;
  description?: string;
  first_round: number;
  last_round: number;
  area?: string;
  fallen?: boolean;
  held_by?: string;
}

/// Everyone and everything the party has seen.
export interface Journal {
  people: JournalEntry[];
  places: JournalEntry[];
  things: JournalEntry[];
  areas: { name: string; first_round: number }[];
}
