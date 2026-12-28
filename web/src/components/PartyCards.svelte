<script lang="ts">
  import { conditionMark, health, itemDescription, playerColour } from "../lib/look";
  import type { Tileset } from "../lib/tileset";
  import { isEquipped } from "../lib/sheet";
  import type { GameState, MemberView } from "../lib/types";
  import CharacterSheet from "./CharacterSheet.svelte";
  import ItemIcon from "./ItemIcon.svelte";
  import { portraits } from "../lib/portraits.svelte";
  import Sprite from "./Sprite.svelte";
  import Tip from "./Tip.svelte";

  // `me` and `onact`: whose card is yours, and how an action from your sheet reaches
  // the action box, while the game is played.
  let {
    state: world,
    members,
    online,
    tiles,
    me = null,
    onact = null,
  }: { state: GameState; members: MemberView[]; online: number[]; tiles: Tileset | null; me?: number | null; onact?: ((text: string) => void) | null } = $props();


  const cards = $derived(
    members
      .map((member) => ({ member, entity: world.entities.find((entity) => entity.id === member.entity_id) }))
      .filter((card) => card.entity),
  );

  /// Whose sheet is open, by user ID.
  let open = $state<number | null>(null);
  const opened = $derived(cards.find((card) => card.member.user_id === open));
</script>

<div class="party">
  {#each cards as { member, entity } (member.user_id)}
    {const life = $derived(health(entity!))}
    {const look = $derived(tiles?.lookOf(world, entity!))}
    <article class={['card player', { down: life.tone === "down" }]} style:--colour={playerColour(world, entity!.id)}>
      <header>
        <div class={['portrait', { drawn: !!look || !!portraits[entity!.id] }]} aria-hidden="true">
          {#if portraits[entity!.id]}
            <img class={['model', { grey: life.tone === "down" }]} src={portraits[entity!.id]} alt="" />
          {:else if tiles && look}
            <Sprite {tiles} tile={look} scale={3} grey={life.tone === "down"} />
          {:else}
            {entity!.name.match(/[\p{L}\p{N}]/u)?.[0]?.toUpperCase() ?? "?"}
          {/if}
        </div>
        <div class="who">
          <h3><Tip text={entity!.description}>{entity!.name}</Tip></h3>
          {#if entity!.sheet?.class}<p class="class">{entity!.sheet.class} · Level {entity!.sheet.level}</p>{/if}
          <p class="faint">
            <span class={['dot', { on: online.includes(member.user_id) }]}></span>
            {member.name !== entity!.name ? member.name : online.includes(member.user_id) ? "here" : "away"}{entity!.look ? ` · ${entity!.look.replace(/-/g, " ")}` : ""}
          </p>
        </div>
        <button type="button" class="quiet open" aria-haspopup="dialog" aria-label="{entity!.name}'s character sheet" onclick={() => (open = member.user_id)}>Sheet</button>
      </header>
      <div class="hp">
        <div class="bar {life.tone}" role="meter" aria-valuemin="0" aria-valuemax={entity!.max_hp} aria-valuenow={entity!.hp} aria-label="Health">
          <span style:width="{life.ratio * 100}%"></span>
        </div>
        <span class="numbers">{life.tone === "down" ? "Fallen" : `${entity!.hp} / ${entity!.max_hp} hp`}</span>
        {#if entity!.sheet?.ac !== undefined}<span class="ac" title="Armour class">🛡 {entity!.sheet.ac}</span>{/if}
      </div>
      {#if entity!.sheet?.conditions?.length}
        <ul class="conditions" aria-label="Conditions">
          {#each entity!.sheet.conditions as condition (condition)}<li><span class="mark" aria-hidden="true">{conditionMark(condition)}</span>{condition}</li>{/each}
        </ul>
      {/if}
      {#if entity!.stats && Object.keys(entity!.stats).length}
        <dl class="stats">
          {#each Object.entries(entity!.stats) as [stat, value] (stat)}
            <div><dt>{stat}</dt><dd>{value}</dd></div>
          {/each}
        </dl>
      {/if}
      {#if entity!.items?.length}
        <ul class="items">
          {#each entity!.items as item, index (index)}
            <li class={{ equipped: isEquipped(entity!.sheet, item) }} title={isEquipped(entity!.sheet, item) ? "Equipped" : undefined}>
              <Tip text={itemDescription(world, item)}><ItemIcon {item} {tiles} />{item}</Tip>
            </li>
          {/each}
        </ul>
      {:else}
        <p class="faint empty">Carrying nothing</p>
      {/if}
    </article>
  {/each}
</div>
{#if opened?.entity}
  <CharacterSheet
    state={world}
    entity={opened.entity}
    member={opened.member}
    {tiles}
    onact={opened.member.user_id === me ? onact : null}
    onclose={() => (open = null)}
  />
{/if}

<style>
  .party { display: grid; gap: 0.75rem; grid-template-columns: repeat(auto-fill, minmax(220px, 1fr)); }
  .player { padding: 0.9rem; border-top: 3px solid var(--colour); }
  .player.down { opacity: 0.65; }
  header { display: flex; gap: 0.7rem; align-items: center; margin-bottom: 0.7rem; }
  .portrait {
    width: 56px; height: 56px; border-radius: 10px; flex-shrink: 0;
    display: grid; place-items: center; font-family: var(--serif); font-size: 1.4rem; font-weight: 700;
    background: var(--colour); color: #111;
  }
  .portrait.drawn { background: radial-gradient(circle at 50% 60%, color-mix(in srgb, var(--colour) 45%, var(--surface-2)), var(--surface-2) 70%); box-shadow: inset 0 0 0 2px var(--colour); }
  .who { min-width: 0; flex: 1; }
  .who .class { color: var(--accent); font-size: 0.8rem; margin: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; display: block; }
  .open { align-self: flex-start; flex: none; min-height: 0; padding: 0.15rem 0.3rem; font-size: 0.78rem; }
  .ac { font-size: 0.8rem; color: var(--muted); white-space: nowrap; font-variant-numeric: tabular-nums; }
  .conditions { list-style: none; margin: 0.6rem 0 0; padding: 0; display: flex; flex-wrap: wrap; gap: 0.3rem; }
  .conditions li { font-size: 0.75rem; padding: 0.05em 0.55em; border-radius: 99px; background: color-mix(in srgb, var(--hurt) 22%, var(--surface-2)); border: 1px solid color-mix(in srgb, var(--hurt) 50%, var(--line)); }
  .items li.equipped { border-color: var(--accent); }
  .conditions li { display: inline-flex; align-items: center; gap: 0.3em; }
  .mark { font-size: 0.9em; line-height: 1; }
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
  .items li { border: 1px solid var(--line); border-radius: 6px; padding: 0.1rem 0.45rem; font-size: 0.8rem; display: flex; align-items: center; gap: 0.3rem; }
  .empty { font-size: 0.8rem; margin: 0.7rem 0 0; }
  .portrait { overflow: hidden; }
  .model { width: 100%; height: 100%; object-fit: cover; display: block; }
  .model.grey { filter: grayscale(1) brightness(0.8); }
</style>
