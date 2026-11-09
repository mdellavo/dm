<script lang="ts">
  import { health, playerColour } from "../lib/look";
  import type { GameState, MemberView } from "../lib/types";

  let { state, members, online }: { state: GameState; members: MemberView[]; online: number[] } = $props();

  const cards = $derived(
    members
      .map((member) => ({ member, entity: state.entities.find((entity) => entity.id === member.entity_id) }))
      .filter((card) => card.entity),
  );
</script>

<div class="party">
  {#each cards as { member, entity } (member.user_id)}
    {@const life = health(entity!)}
    <article class="card player" class:down={life.tone === "down"} style:--colour={playerColour(state, entity!.id)}>
      <header>
        <div class="portrait" aria-hidden="true">{entity!.name.match(/[\p{L}\p{N}]/u)?.[0]?.toUpperCase() ?? "?"}</div>
        <div class="who">
          <h3>{entity!.name}</h3>
          <p class="faint">
            <span class="dot" class:on={online.includes(member.user_id)}></span>
            {member.name !== entity!.name ? member.name : online.includes(member.user_id) ? "here" : "away"}{entity!.look ? ` · ${entity!.look.replace(/-/g, " ")}` : ""}
          </p>
        </div>
      </header>
      <div class="hp">
        <div class="bar {life.tone}" role="meter" aria-valuemin="0" aria-valuemax={entity!.max_hp} aria-valuenow={entity!.hp} aria-label="Health">
          <span style:width="{life.ratio * 100}%"></span>
        </div>
        <span class="numbers">{life.tone === "down" ? "Fallen" : `${entity!.hp} / ${entity!.max_hp} hp`}</span>
      </div>
      {#if entity!.stats && Object.keys(entity!.stats).length}
        <dl class="stats">
          {#each Object.entries(entity!.stats) as [stat, value] (stat)}
            <div><dt>{stat}</dt><dd>{value}</dd></div>
          {/each}
        </dl>
      {/if}
      {#if entity!.items?.length}
        <ul class="items">
          {#each entity!.items as item, index (index)}<li>{item}</li>{/each}
        </ul>
      {:else}
        <p class="faint empty">Carrying nothing</p>
      {/if}
    </article>
  {/each}
</div>

<style>
  .party { display: grid; gap: 0.75rem; grid-template-columns: repeat(auto-fill, minmax(220px, 1fr)); }
  .player { padding: 0.9rem; border-top: 3px solid var(--colour); }
  .player.down { opacity: 0.65; }
  header { display: flex; gap: 0.7rem; align-items: center; margin-bottom: 0.7rem; }
  .portrait {
    width: 44px; height: 44px; border-radius: 10px; flex-shrink: 0;
    display: grid; place-items: center; font-family: var(--serif); font-size: 1.4rem; font-weight: 700;
    background: var(--colour); color: #111;
  }
  .who { min-width: 0; }
  .who h3 { margin: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .who p { margin: 0; font-size: 0.8rem; display: flex; align-items: center; gap: 0.35rem; }
  .dot { width: 7px; height: 7px; border-radius: 50%; background: var(--faint); display: inline-block; }
  .dot.on { background: var(--good); }
  .hp { display: flex; align-items: center; gap: 0.6rem; }
  .bar { flex: 1; height: 8px; border-radius: 99px; background: var(--surface-2); overflow: hidden; }
  .bar span { display: block; height: 100%; border-radius: inherit; transition: width 0.6s ease; }
  .bar.good span { background: var(--good); }
  .bar.hurt span { background: var(--hurt); }
  .bar.bad span { background: var(--bad); }
  .numbers { font-size: 0.8rem; font-variant-numeric: tabular-nums; color: var(--muted); white-space: nowrap; }
  .stats { display: flex; flex-wrap: wrap; gap: 0.4rem; margin: 0.7rem 0 0; }
  .stats div { background: var(--surface-2); border-radius: 6px; padding: 0.15rem 0.5rem; font-size: 0.8rem; display: flex; gap: 0.35rem; }
  .stats dt { color: var(--muted); }
  .stats dd { margin: 0; font-weight: 600; font-variant-numeric: tabular-nums; }
  .items { list-style: none; padding: 0; margin: 0.7rem 0 0; display: flex; flex-wrap: wrap; gap: 0.3rem; }
  .items li { border: 1px solid var(--line); border-radius: 6px; padding: 0.1rem 0.45rem; font-size: 0.8rem; }
  .empty { font-size: 0.8rem; margin: 0.7rem 0 0; }
</style>
