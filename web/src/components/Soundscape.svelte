<script lang="ts">
  // The game's sound: its tone's music while it's played, and an effect for each
  // thing that happens to the party, worked out by comparing the world before and
  // after each round. Dice sound in `Dice` as they tumble. Nothing is drawn here.
  import { onDestroy, untrack } from "svelte";
  import type { LiveGame } from "../lib/game.svelte";
  import { exploredCount } from "../lib/fog";
  import { sound, type Effect } from "../lib/sound.svelte";
  import type { Entity, GameState, GameView, WatchView } from "../lib/types";

  // `me`: your character's ID, or null when watching.
  let { live, game, me }: { live: LiveGame; game: GameView | WatchView; me: string | null } = $props();

  /// Effects after a round, spaced out so they're each heard.
  const AFTER_ROUND_MS = 700;
  const BETWEEN_MS = 350;

  $effect(() => {
    sound.play(game.status === "active" ? game.tone : null);
  });
  onDestroy(() => sound.play(null));

  // A round turns its page as its narration starts: as it's streamed, or when it
  // arrives whole.
  let paged = -1;
  $effect(() => {
    const draft = live.draft;
    if (draft?.text && draft.round !== paged) {
      paged = draft.round;
      sound.effect("page");
    }
  });

  let before: GameState | null = null;
  let rounds = -1;
  let status: string | null = null;
  $effect(() => {
    const count = game.rounds.length;
    const now = game.state;
    const over = game.status;
    untrack(() => {
      const latest = game.rounds[count - 1];
      if (rounds >= 0 && count > rounds && before) {
        const heard: Effect[] = [];
        if (latest && latest.round !== paged) {
          paged = latest.round;
          heard.push("page");
        }
        heard.push(...changes(before, now));
        heard.forEach((effect, index) => sound.effect(effect, index === 0 && effect === "page" ? 0 : AFTER_ROUND_MS + index * BETWEEN_MS));
      }
      if (status === "active" && over === "over") {
        const standing = now.entities.some((entity) => entity.kind === "player" && (entity.hp ?? 1) > 0);
        sound.effect(standing ? "victory" : "defeat", AFTER_ROUND_MS);
      }
      rounds = count;
      status = over;
      before = $state.snapshot(now) as GameState;
    });
  });

  // Someone else writing in the party's chat.
  let lastChat: number | null = null;
  $effect(() => {
    const newest = live.chat[live.chat.length - 1];
    const mine = live.game?.me.user_id;
    untrack(() => {
      if (newest && lastChat !== null && newest.id > lastChat && newest.user_id !== mine) sound.effect("chat");
      lastChat = newest?.id ?? 0;
    });
  });

  /// What changed in a round worth a sound, most important first.
  function changes(was: GameState, now: GameState): Effect[] {
    const heard: Effect[] = [];
    // A new map: a new size, or (with fog) the explored ground starting over. Without
    // fog, most of the rows changing.
    const sameMap =
      was.width === now.width &&
      was.height === now.height &&
      (now.explored?.length ? exploredCount(now) >= exploredCount(was) : was.rows.filter((row, y) => row !== now.rows[y]).length <= now.height / 3);
    if (!sameMap) heard.push("door");
    const known = new Set(was.entities.map((entity) => entity.id));
    if (now.entities.some((entity) => entity.kind === "monster" && !known.has(entity.id))) heard.push("foe");
    const then = was.entities.find((entity) => entity.id === me);
    const mine = now.entities.find((entity) => entity.id === me);
    if (then && mine) {
      if ((mine.hp ?? 0) < (then.hp ?? 0)) heard.push("hurt");
      else if ((mine.hp ?? 0) > (then.hp ?? 0)) heard.push("heal");
      if ((mine.sheet?.level ?? 1) > (then.sheet?.level ?? 1)) heard.push("level-up");
      if (gold(mine) > gold(then)) heard.push("coins");
      if (gained(then, mine)) heard.push("item");
    }
    return heard;
  }

  function gold(entity: Entity): number {
    return Object.entries(entity.stats ?? {})
      .filter(([stat]) => /gold|coin|silver/i.test(stat))
      .reduce((sum, [, value]) => sum + value, 0);
  }

  /// Whether they carry something they didn't before.
  function gained(was: Entity, now: Entity): boolean {
    const counts = new Map<string, number>();
    for (const item of was.items ?? []) counts.set(item.toLowerCase(), (counts.get(item.toLowerCase()) ?? 0) + 1);
    return (now.items ?? []).some((item) => {
      const left = counts.get(item.toLowerCase()) ?? 0;
      counts.set(item.toLowerCase(), left - 1);
      return left <= 0;
    });
  }
</script>
