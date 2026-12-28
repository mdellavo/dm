<script lang="ts">
  // A character's whole sheet, opened from their card: who they are, their health,
  // armour and level, ability scores, conditions, talents, and everything they carry.
  // On your own sheet, items and talents offer actions (use, equip, drop, give),
  // which are sent as the player's action: the DM still decides what happens.
  import { conditionMark, health, itemDescription, playerColour } from "../lib/look";
  import { ABILITIES, isEquipped, itemActions, modifier, progress, signed } from "../lib/sheet";
  import type { Tileset } from "../lib/tileset";
  import type { Entity, GameState, MemberView } from "../lib/types";
  import { portraits } from "../lib/portraits.svelte";
  import ItemIcon from "./ItemIcon.svelte";
  import Sprite from "./Sprite.svelte";

  let {
    state: world,
    entity,
    member,
    tiles,
    onact = null,
    onclose,
  }: {
    state: GameState;
    entity: Entity;
    member: MemberView;
    tiles: Tileset | null;
    /// Given only on your own sheet, while the game is played.
    onact?: ((text: string) => void) | null;
    onclose: () => void;
  } = $props();

  let dialog: HTMLDialogElement | undefined = $state();
  $effect(() => {
    if (dialog && !dialog.open) dialog.showModal();
  });

  const sheet = $derived(entity.sheet);
  const life = $derived(health(entity));
  const look = $derived(tiles?.lookOf(world, entity));
  const level = $derived(sheet ? progress(sheet) : null);
  const allies = $derived(world.entities.filter((other) => other.kind === "player" && other.id !== entity.id));
  // What's in hand or worn comes first.
  const items = $derived(
    (entity.items ?? []).map((item, index) => ({ item, index, equipped: isEquipped(sheet, item) })).sort((a, b) => Number(b.equipped) - Number(a.equipped) || a.index - b.index),
  );
  const stats = $derived(Object.entries(entity.stats ?? {}));

  function act(text: string) {
    onact?.(text);
    dialog?.close();
  }

  // A click on the backdrop lands on the dialog itself, outside its box.
  function backdrop(event: MouseEvent) {
    if (event.target === dialog) dialog?.close();
  }
</script>

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_noninteractive_element_interactions -->
<dialog bind:this={dialog} class="sheet" aria-labelledby="sheet-name" onclose={onclose} onclick={backdrop} style:--colour={playerColour(world, entity.id)}>
  <div class="body">
    <header>
      <div class={['portrait', { drawn: !!look || !!portraits[entity.id] }]} aria-hidden="true">
        {#if portraits[entity.id]}
          <img class={['model', { grey: life.tone === "down" }]} src={portraits[entity.id]} alt="" />
        {:else if tiles && look}
          <Sprite {tiles} tile={look} scale={4} grey={life.tone === "down"} />
        {:else}
          {entity.name.match(/[\p{L}\p{N}]/u)?.[0]?.toUpperCase() ?? "?"}
        {/if}
      </div>
      <div class="who">
        <h2 id="sheet-name">{entity.name}</h2>
        <p class="class">{sheet?.class ?? "Adventurer"} · Level {sheet?.level ?? 1}</p>
        {#if member.name !== entity.name}<p class="faint player">Played by {member.name}</p>{/if}
      </div>
      <button type="button" class="quiet close" aria-label="Close" onclick={() => dialog?.close()}>✕</button>
    </header>

    {#if entity.description}<p class="description">{entity.description}</p>{/if}

    <div class="vitals">
      <div class="vital hp">
        <span class="label">Health</span>
        <div class="bar {life.tone}" role="meter" aria-valuemin="0" aria-valuemax={entity.max_hp} aria-valuenow={entity.hp} aria-label="Health">
          <span style:width="{life.ratio * 100}%"></span>
        </div>
        <span class="value">{life.tone === "down" ? "Fallen" : `${entity.hp ?? "?"} / ${entity.max_hp ?? "?"}`}</span>
      </div>
      <div class="vital ac" title="Armour class: what an attack must roll to hit">
        <span class="label">Armour</span>
        <span class="shield">{sheet?.ac ?? "–"}</span>
      </div>
      <div class="vital xp">
        <span class="label">Experience</span>
        {#if level}
          <div class="bar xp-bar" role="meter" aria-valuemin="0" aria-valuemax={level.needed} aria-valuenow={level.into} aria-label="Experience towards the next level">
            <span style:width="{(level.into / level.needed) * 100}%"></span>
          </div>
          <span class="value">{sheet?.xp ?? 0} / {level.next} XP</span>
        {:else}
          <span class="value">{sheet?.xp ?? 0} XP · the top level</span>
        {/if}
      </div>
    </div>

    {#if sheet?.conditions?.length}
      <ul class="conditions" aria-label="Conditions">
        {#each sheet.conditions as condition (condition)}<li><span class="mark" aria-hidden="true">{conditionMark(condition)}</span>{condition}</li>{/each}
      </ul>
    {/if}

    {#if !sheet?.class && !sheet?.abilities}
      <p class="faint unfilled">The DM fills in this sheet as the story begins.</p>
    {/if}

    {#if sheet?.abilities}
      <section>
        <h3>Abilities</h3>
        <dl class="abilities">
          {#each ABILITIES as ability (ability.id)}
            {const score = $derived(sheet.abilities[ability.id])}
            <div title={ability.name}>
              <dt>{ability.short}</dt>
              <dd><span class="mod">{signed(modifier(score))}</span><span class="score">{score}</span></dd>
            </div>
          {/each}
        </dl>
      </section>
    {/if}

    {#if sheet?.talents?.length}
      <section>
        <h3>Talents</h3>
        <ul class="list">
          {#each sheet.talents as talent (talent.name)}
            <li>
              <div class="what">
                <strong>{talent.name}</strong>
                {#if talent.description}<span class="muted">{talent.description}</span>{/if}
              </div>
              {#if onact}<div class="doing"><button type="button" onclick={() => act(`Use ${talent.name}`)}>Use</button></div>{/if}
            </li>
          {/each}
        </ul>
      </section>
    {/if}

    <section>
      <h3>Carrying</h3>
      {#if items.length}
        <ul class="list">
          {#each items as { item, index, equipped } (index)}
            {const description = $derived(itemDescription(world, item))}
            <li>
              <div class="what">
                <strong class="named"><ItemIcon {item} {tiles} size={28} />{item}{#if equipped} <span class="equipped">Equipped</span>{/if}</strong>
                {#if description}<span class="muted">{description}</span>{/if}
              </div>
              {#if onact}
                {const actions = $derived(itemActions(entity, item, allies))}
                <div class="doing">
                  {#each actions.main as action (action.label)}
                    <button type="button" onclick={() => act(action.text)}>{action.label}</button>
                  {/each}
                  {#if actions.give.length}
                    <select aria-label="Give {item} to" onchange={(event) => event.currentTarget.value && act(event.currentTarget.value)}>
                      <option value="">Give to…</option>
                      {#each actions.give as give (give.text)}<option value={give.text}>{give.label}</option>{/each}
                    </select>
                  {/if}
                </div>
              {/if}
            </li>
          {/each}
        </ul>
      {:else}
        <p class="faint">Nothing yet.</p>
      {/if}
    </section>

    {#if stats.length}
      <section>
        <h3>Also</h3>
        <dl class="stats">
          {#each stats as [stat, value] (stat)}<div><dt>{stat}</dt><dd>{value}</dd></div>{/each}
        </dl>
      </section>
    {/if}

    {#if onact}<p class="faint foot">An action from here is sent at once, as if you'd typed it. The DM decides what happens.</p>{/if}
  </div>
</dialog>

<style>
  .sheet {
    width: min(560px, calc(100vw - 32px));
    max-height: min(88dvh, 900px);
    padding: 0;
    border: 1px solid var(--line);
    border-top: 3px solid var(--colour);
    border-radius: var(--radius);
    background: var(--surface);
    color: var(--text);
    box-shadow: 0 20px 60px rgb(0 0 0 / 0.6);
  }
  .sheet::backdrop { background: rgb(0 0 0 / 0.5); }
  .body { padding: 1.1rem 1.2rem 1.2rem; display: grid; gap: 1rem; }
  header { display: flex; gap: 0.9rem; align-items: center; }
  .portrait {
    width: 72px; height: 72px; border-radius: 12px; flex-shrink: 0;
    display: grid; place-items: center; font-family: var(--serif); font-size: 1.8rem; font-weight: 700;
    background: var(--colour); color: #111;
  }
  .portrait.drawn { background: radial-gradient(circle at 50% 60%, color-mix(in srgb, var(--colour) 45%, var(--surface-2)), var(--surface-2) 70%); box-shadow: inset 0 0 0 2px var(--colour); }
  .who { flex: 1; min-width: 0; }
  .who h2 { margin: 0; font-family: var(--serif); font-size: 1.4rem; overflow-wrap: anywhere; }
  .who p { margin: 0.1rem 0 0; }
  .class { color: var(--accent); font-size: 0.92rem; }
  .player { font-size: 0.8rem; }
  .close { align-self: flex-start; min-height: 0; padding: 0.2rem 0.4rem; }
  .description { margin: 0; font-family: var(--serif); font-size: 1.02rem; line-height: 1.5; color: var(--muted); }
  .vitals { display: grid; grid-template-columns: minmax(0, 1fr) auto minmax(0, 1fr); gap: 0.6rem; }
  .vital { background: var(--surface-2); border-radius: 8px; padding: 0.5rem 0.65rem; display: grid; gap: 0.3rem; align-content: start; min-width: 0; }
  .label { font-size: 0.7rem; text-transform: uppercase; letter-spacing: 0.08em; color: var(--muted); }
  .value { font-size: 0.82rem; font-variant-numeric: tabular-nums; }
  .ac { justify-items: center; }
  .shield {
    width: 2.4rem; height: 2.6rem; display: grid; place-items: center;
    font-weight: 700; font-size: 1.15rem; font-variant-numeric: tabular-nums;
    background: var(--surface); border: 2px solid var(--line);
    border-radius: 6px 6px 50% 50% / 6px 6px 40% 40%;
  }
  .bar { height: 8px; border-radius: 99px; background: var(--surface); overflow: hidden; }
  .bar span { display: block; height: 100%; border-radius: inherit; transition: width 0.6s ease; }
  .bar.good span { background: var(--good); }
  .bar.hurt span { background: var(--hurt); }
  .bar.bad span { background: var(--bad); }
  .xp-bar span { background: var(--accent); }
  .conditions { list-style: none; margin: 0; padding: 0; display: flex; flex-wrap: wrap; gap: 0.35rem; }
  .conditions li .mark { margin-right: 0.3em; }
  .named { display: inline-flex; align-items: center; gap: 0.4rem; flex-wrap: wrap; }
  .conditions li { font-size: 0.8rem; padding: 0.15em 0.65em; border-radius: 99px; background: color-mix(in srgb, var(--hurt) 22%, var(--surface-2)); border: 1px solid color-mix(in srgb, var(--hurt) 50%, var(--line)); }
  .unfilled { margin: 0; font-size: 0.88rem; }
  section { display: grid; gap: 0.5rem; }
  h3 { margin: 0; font-size: 0.75rem; text-transform: uppercase; letter-spacing: 0.1em; color: var(--accent); font-family: var(--sans); }
  .abilities { display: grid; grid-template-columns: repeat(6, minmax(0, 1fr)); gap: 0.4rem; margin: 0; }
  .abilities div { background: var(--surface-2); border-radius: 8px; padding: 0.4rem 0.2rem; text-align: center; }
  .abilities dt { font-size: 0.7rem; text-transform: uppercase; letter-spacing: 0.06em; color: var(--muted); }
  .abilities dd { margin: 0.1rem 0 0; display: grid; }
  .mod { font-size: 1.15rem; font-weight: 700; font-variant-numeric: tabular-nums; }
  .score { font-size: 0.75rem; color: var(--faint); font-variant-numeric: tabular-nums; }
  .list { list-style: none; margin: 0; padding: 0; display: grid; gap: 0.1rem; }
  .list li { display: flex; gap: 0.75rem; align-items: center; justify-content: space-between; padding: 0.45rem 0; border-top: 1px solid var(--line); flex-wrap: wrap; }
  .list li:first-child { border-top: 0; }
  .what { display: grid; gap: 0.1rem; min-width: 0; flex: 1 1 14rem; font-size: 0.9rem; }
  .what .muted { font-size: 0.82rem; }
  .equipped { font-size: 0.68rem; font-weight: 600; text-transform: uppercase; letter-spacing: 0.06em; color: var(--accent); border: 1px solid currentColor; border-radius: 4px; padding: 0 0.3em; margin-left: 0.2rem; vertical-align: 0.1em; }
  .doing { display: flex; gap: 0.3rem; flex-wrap: wrap; }
  .doing button, .doing select { min-height: 0; padding: 0.25em 0.6em; font-size: 0.8rem; }
  .doing select { background: var(--surface-2); color: var(--text); border: 1px solid var(--line); border-radius: 6px; font: inherit; font-size: 0.8rem; }
  .stats { display: flex; flex-wrap: wrap; gap: 0.4rem; margin: 0; }
  .stats div { background: var(--surface-2); border-radius: 6px; padding: 0.15rem 0.5rem; font-size: 0.85rem; display: flex; gap: 0.35rem; }
  .stats dt { color: var(--muted); }
  .stats dd { margin: 0; font-weight: 600; font-variant-numeric: tabular-nums; }
  .foot { margin: 0; font-size: 0.78rem; }
  section > .faint { margin: 0; font-size: 0.88rem; }
  /* On a phone, a sheet from the bottom of the screen. */
  @media (max-width: 600px) {
    .sheet { width: 100vw; max-width: none; max-height: 90dvh; margin: auto 0 0; border-radius: var(--radius) var(--radius) 0 0; padding-bottom: env(safe-area-inset-bottom); }
    .body { padding: 1rem; }
    .vitals { grid-template-columns: minmax(0, 1fr) auto; }
    .vital.xp { grid-column: 1 / -1; }
    .abilities { grid-template-columns: repeat(3, minmax(0, 1fr)); }
  }
  @media (pointer: coarse) { .doing select { font-size: 16px; } }
  @media (prefers-reduced-motion: reduce) { .bar span { transition: none; } }
  .portrait { overflow: hidden; }
  .model { width: 100%; height: 100%; object-fit: cover; display: block; }
  .model.grey { filter: grayscale(1) brightness(0.8); }
</style>
