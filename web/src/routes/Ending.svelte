<script lang="ts">
  // How a game ended, to keep and to share: the party with their portraits, the
  // final map, the story's highlights (its beginning, natural 20s and 1s, the
  // fiercest fights, its ending), a few numbers, and the whole story to read. A
  // member opens it at /g/{slug}/ending; anyone with the spectator link at
  // /watch/{token}/ending, which the party can share once the game is over.
  import { onDestroy, onMount, untrack } from "svelte";
  import { LiveGame } from "../lib/game.svelte";
  import { markNames, playerColour } from "../lib/look";
  import { narration } from "../lib/format";
  import { portraits } from "../lib/portraits.svelte";
  import { link } from "../lib/router.svelte";
  import { drawnWith, tileset, type Tileset } from "../lib/tileset";
  import type { PlayedRound } from "../lib/types";
  import Sprite from "../components/Sprite.svelte";

  let { slug = null, watch = null }: { slug?: string | null; watch?: string | null } = $props();
  const live = new LiveGame(untrack(() => (watch ? { watch } : { slug: slug ?? "" })));
  onMount(() => void live.load());
  onDestroy(() => live.close());
  const game = $derived(live.game ?? live.watched);

  let tiles = $state<Tileset | null>(null);
  $effect(() => {
    const id = game ? drawnWith(game.tileset) : null;
    if (id) tileset(id).then((loaded) => (tiles = loaded), () => (tiles = null));
  });

  const party = $derived(game ? game.members.map((member) => ({ member, entity: game.state.entities.find((entity) => entity.id === member.entity_id) })).filter((card) => card.entity) : []);
  const standing = $derived(party.some((card) => (card.entity!.hp ?? 1) > 0));

  /// Why a round stands out, if it does.
  function reasons(round: PlayedRound, index: number, all: PlayedRound[]): string[] {
    const found: string[] = [];
    if (index === 0) found.push("The beginning");
    const twenties = round.rolls.filter((roll) => roll.sides === 20 && roll.faces.includes(20)).length;
    const ones = round.rolls.filter((roll) => roll.sides === 20 && roll.faces.includes(1)).length;
    if (twenties) found.push(twenties > 1 ? `${twenties} natural 20s` : "A natural 20");
    if (ones) found.push(ones > 1 ? `${ones} natural 1s` : "A natural 1");
    const fiercest = Math.max(...all.map((other) => other.effects?.length ?? 0));
    if (fiercest >= 3 && (round.effects?.length ?? 0) === fiercest) found.push("The fiercest fight");
    if (index === all.length - 1 && game?.status === "over") found.push("The end");
    return found;
  }
  const highlights = $derived(game ? game.rounds.map((round, index, all) => ({ round, why: reasons(round, index, all) })).filter((moment) => moment.why.length) : []);
  const rolls = $derived(game ? game.rounds.flatMap((round) => round.rolls) : []);
  const numbers = $derived([
    { value: game?.rounds.length ?? 0, label: "rounds" },
    { value: rolls.length, label: "dice rolled" },
    { value: rolls.filter((roll) => roll.sides === 20 && roll.faces.includes(20)).length, label: "natural 20s" },
    { value: rolls.filter((roll) => roll.sides === 20 && roll.faces.includes(1)).length, label: "natural 1s" },
  ]);

  /// The first paragraph of a round's narration, as HTML with names marked.
  function opening(round: PlayedRound): string {
    const first = round.narration.trim().split(/\n\s*\n/)[0] ?? "";
    return markNames(narration(first), game?.state);
  }

  // Sharing: the spectator link with /ending on, once the owner has it on.
  const shareUrl = $derived(live.game?.watch_url ? `${live.game.watch_url}/ending` : null);
  const owner = $derived(live.game?.me.role === "owner");
  let copied = $state(false);
  let busy = $state(false);
  let error = $state<string | null>(null);
  async function copyLink() {
    error = null;
    try {
      busy = true;
      const url = shareUrl ?? (owner ? `${await live.setWatching(true)}/ending` : null);
      if (!url) return;
      await navigator.clipboard.writeText(url);
      copied = true;
      setTimeout(() => (copied = false), 2000);
    } catch (e) {
      error = (e as Error).message;
    } finally {
      busy = false;
    }
  }

  let opened = $state<Set<number>>(new Set());
  const back = $derived(slug ? `/g/${slug}` : `/watch/${watch}`);
</script>

<div class="page ending">
  {#if live.error}
    <p class="error">{live.error}</p>
  {:else if !game}
    <p class="muted">Opening the story…</p>
  {:else}
    <header class="title">
      <p class="eyebrow">{game.status === "over" ? (standing ? "The end" : "The party has fallen") : "The story so far"}</p>
      <h1>{game.premise.split(/(?<=[.!?])\s/)[0]}</h1>
      <div class="row">
        <a class="button" href={back} onclick={link}>Back to the game</a>
        {#if live.game && (shareUrl || owner)}
          <button type="button" class="primary" disabled={busy} onclick={copyLink}>{copied ? "Copied" : "Copy a link to share"}</button>
        {/if}
      </div>
      {#if error}<p class="error">{error}</p>{/if}
    </header>

    <section class="party">
      {#each party as { member, entity } (member.user_id)}
        {const look = $derived(tiles?.lookOf(game.state, entity!))}
        <article class={['hero', { down: entity!.hp === 0 }]} style:--colour={playerColour(game.state, entity!.id)}>
          <div class="portrait">
            {#if portraits[entity!.id]}<img src={portraits[entity!.id]} alt="" />
            {:else if tiles && look}<Sprite {tiles} tile={look} scale={4} grey={entity!.hp === 0} />{/if}
          </div>
          <h2>{entity!.name}</h2>
          <p class="faint">{entity!.sheet?.class ?? "Adventurer"} · level {entity!.sheet?.level ?? 1}{member.name !== entity!.name ? ` · ${member.name}` : ""}</p>
          {#if entity!.hp === 0}<p class="fell">Fell</p>{/if}
        </article>
      {/each}
    </section>

    {#if tiles && game.rounds.length}
      <section class="map card">
        {#await import("../components/MapView3D.svelte") then { default: MapView3D }}
          <MapView3D state={game.state} me={live.game?.me.entity_id ?? ""} {tiles} tone={game.tone} round={game.rounds.length} effects={[]} speech={[]} onact={null} onfail={() => {}} />
        {/await}
      </section>
    {/if}

    <section class="numbers">
      {#each numbers as number (number.label)}<div class="card"><strong>{number.value}</strong><span class="faint">{number.label}</span></div>{/each}
    </section>

    {#if highlights.length}
      <section class="stack">
        <h2 class="section">Highlights</h2>
        {#each highlights as { round, why } (round.round)}
          <article class="moment card">
            <p class="eyebrow">Round {round.round + 1} · {why.join(" · ")}</p>
            <h3>{round.summary}</h3>
            <div class="narration">{@html opening(round)}</div>
          </article>
        {/each}
      </section>
    {/if}

    <section class="stack">
      <h2 class="section">The whole story</h2>
      <ol class="story">
        {#each game.rounds as round (round.round)}
          <li>
            <button type="button" class="quiet" aria-expanded={opened.has(round.round)} onclick={() => (opened = new Set(opened.has(round.round) ? [...opened].filter((n) => n !== round.round) : [...opened, round.round]))}>
              <span class="faint">{round.round + 1}</span> {round.summary}
            </button>
            {#if opened.has(round.round)}<div class="narration">{@html markNames(narration(round.narration), game.state)}</div>{/if}
          </li>
        {/each}
      </ol>
    </section>
  {/if}
</div>

<style>
  .ending { max-width: 860px; display: grid; gap: 1.5rem; padding-bottom: 3rem; }
  .title { text-align: center; display: grid; gap: 0.6rem; justify-items: center; padding-top: 1rem; }
  .eyebrow { margin: 0; font-size: 0.75rem; text-transform: uppercase; letter-spacing: 0.14em; color: var(--accent); }
  .title h1 { margin: 0; font-size: clamp(1.6rem, 5vw, 2.6rem); text-wrap: balance; }
  .row { display: flex; gap: 0.6rem; flex-wrap: wrap; justify-content: center; }
  .party { display: grid; grid-template-columns: repeat(auto-fit, minmax(150px, 1fr)); gap: 0.8rem; }
  .hero { text-align: center; padding: 0.9rem 0.6rem; border-radius: var(--radius); background: var(--surface); border-top: 3px solid var(--colour); }
  .hero.down { opacity: 0.65; }
  .portrait { width: 96px; height: 96px; margin: 0 auto 0.5rem; border-radius: 50%; overflow: hidden; display: grid; place-items: center; background: radial-gradient(circle at 50% 60%, color-mix(in srgb, var(--colour) 45%, var(--surface-2)), var(--surface-2) 70%); box-shadow: inset 0 0 0 2px var(--colour); }
  .portrait img { width: 100%; height: 100%; object-fit: cover; }
  .hero h2 { margin: 0; font-size: 1.1rem; }
  .hero p { margin: 0.15rem 0 0; font-size: 0.8rem; }
  .fell { color: var(--bad); font-weight: 600; }
  .map { height: min(60vh, 480px); padding: 0.35rem; }
  .numbers { display: grid; grid-template-columns: repeat(auto-fit, minmax(120px, 1fr)); gap: 0.6rem; }
  .numbers .card { display: grid; gap: 0.1rem; padding: 0.8rem; text-align: center; }
  .numbers strong { font-size: 1.6rem; font-family: var(--serif); }
  .section { margin: 0; font-size: 0.8rem; font-family: var(--sans); text-transform: uppercase; letter-spacing: 0.12em; color: var(--accent); }
  .moment { display: grid; gap: 0.4rem; padding: 1rem 1.2rem; }
  .moment h3 { margin: 0; font-size: 1.15rem; }
  .narration { font-family: var(--serif); font-size: 1.05rem; line-height: 1.65; }
  .narration :global(p) { margin: 0 0 0.7em; }
  .narration :global(strong) { color: #f3d79c; }
  .narration :global(.name) { font-weight: 600; }
  .narration :global(.name.monster) { color: #ff7b6e; }
  .narration :global(.name.npc) { color: #f5a3c7; }
  .narration :global(.name.item) { color: #e8c55a; }
  .narration :global(.name.feature) { color: #c99af0; }
  .story { list-style: none; margin: 0; padding: 0; display: grid; gap: 0.2rem; }
  .story button { width: 100%; text-align: left; min-height: 0; padding: 0.35rem 0.2rem; font-family: var(--serif); font-size: 1rem; }
  .story .narration { padding: 0.3rem 0.2rem 0.8rem 1.6rem; }
</style>
