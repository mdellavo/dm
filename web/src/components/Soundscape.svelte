<script lang="ts">
  // The game's sound: its tone's music while it's played (battle music in a fight),
  // ambience for what the party can see, a voice for each creature that appears,
  // and an effect for each thing that happens to the party, worked out by comparing
  // the world before and after each round. Each new round's narration can be read
  // aloud. Dice sound in `Dice` as they tumble, and the map plays what happens on
  // it. Nothing is drawn here.
  import { onDestroy, untrack } from "svelte";
  import type { LiveGame } from "../lib/game.svelte";
  import { ambienceFor } from "../lib/ambience";
  import { exploredCount, visible } from "../lib/fog";
  import { gold } from "../lib/map/happenings";
  import { sound, type Effect } from "../lib/sound.svelte";
  import type { Entity, GameState, GameView, PlayedRound, WatchView } from "../lib/types";
  import { voiceOf } from "../lib/voices";
  import { character, narrator } from "../lib/voice/cast";
  import { reader, spoken, type Line } from "../lib/voice/reader.svelte";

  // `me`: your character's ID, or null when watching.
  let { live, game, me }: { live: LiveGame; game: GameView | WatchView; me: string | null } = $props();

  /// Effects after a round, spaced out so they're each heard.
  const AFTER_ROUND_MS = 700;
  const BETWEEN_MS = 350;

  $effect(() => {
    sound.play(game.status === "active" ? game.tone : null);
  });
  // A fight: a monster standing in the party's sight.
  $effect(() => {
    const state = game.state;
    sound.fighting(game.status === "active" && state.entities.some((entity) => entity.kind === "monster" && (entity.hp ?? 1) > 0 && visible(state, entity.x, entity.y)));
  });
  $effect(() => {
    sound.setAmbience(game.status === "active" && game.rounds.length ? ambienceFor(game.state, game.tileset) : {});
  });
  // Natural voices load as soon as they're wanted, so the next round is ready.
  $effect(() => {
    if (sound.voice && sound.natural && reader.supported) reader.load();
    else reader.stop();
  });

  /// Reads a round aloud, if that's on: the narration in the narrator's voice, then
  /// each line said on the map in its speaker's. Without natural voices, the
  /// browser reads the narration alone.
  function readAloud(round: PlayedRound, state: GameState) {
    if (!sound.voice) return;
    if (!sound.natural || !reader.supported || reader.status === "failed") {
      sound.speak(round.narration);
      return;
    }
    const teller = narrator(sound.narrator, game.tone);
    const lines: Line[] = [{ text: spoken(round.narration), cast: teller }];
    for (const said of round.speech ?? []) {
      const speaker = state.entities.find((entity) => entity.id === said.id);
      lines.push({ text: said.line, cast: character(speaker, said.id, teller.voice) });
    }
    reader.read(lines);
  }

  onDestroy(() => {
    reader.stop();
    sound.play(null);
    sound.fighting(false);
    sound.setAmbience({});
    sound.hush();
  });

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
        // Creatures that came into sight, one voice each, at most two.
        const known = new Set(before.entities.map((entity) => entity.id));
        now.entities
          .filter((entity) => entity.kind === "monster" && !known.has(entity.id) && (entity.hp ?? 1) > 0)
          .slice(0, 2)
          .forEach((entity, index) => sound.cue(voiceOf(entity), { delay: AFTER_ROUND_MS + 200 + index * 600, gain: 0.8, rate: 0.92 + Math.random() * 0.16 }));
        if (latest) readAloud(latest, now);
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

  // Thunder now and then in a storm.
  $effect(() => {
    if (game.status !== "active" || game.state.weather !== "storm") return;
    let timer: ReturnType<typeof setTimeout>;
    const next = () => {
      timer = setTimeout(() => {
        sound.cue("thunder", { gain: 0.45 + Math.random() * 0.35, pan: Math.random() * 1.2 - 0.6, rate: 0.8 + Math.random() * 0.3 });
        next();
      }, 12000 + Math.random() * 26000);
    };
    next();
    return () => clearTimeout(timer);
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
