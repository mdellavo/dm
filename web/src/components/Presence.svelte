<script lang="ts">
  // Who's in the party, and who has the game open right now, and how many people
  // are watching through the spectator link.
  import { playerColour } from "../lib/look";
  import type { Tileset } from "../lib/tileset";
  import type { GameState, MemberView } from "../lib/types";
  import Sprite from "./Sprite.svelte";

  let {
    members,
    online,
    state,
    tiles,
    me = null,
    watching = 0,
  }: { members: MemberView[]; online: number[]; state: GameState; tiles: Tileset | null; me?: number | null; watching?: number } = $props();
  const here = $derived(members.filter((member) => online.includes(member.user_id)).length);
</script>

<div class="presence" aria-label="{here} of {members.length} here">
  {#each members as member (member.user_id)}
    {const entity = $derived(state.entities.find((entity) => entity.id === member.entity_id))}
    {const look = $derived(tiles && entity ? tiles.lookOf(state, entity) : null)}
    <span
      class={['avatar', { on: online.includes(member.user_id) }]}
      style:--colour={entity ? playerColour(state, entity.id) : "var(--faint)"}
      title="{member.name}{member.user_id === me ? ' (you)' : ''} · {online.includes(member.user_id) ? 'here' : 'away'}"
    >
      {#if tiles && look}<Sprite {tiles} tile={look} scale={1.5} />{:else}{member.name[0]?.toUpperCase()}{/if}
    </span>
  {/each}
  <span class="faint count">{here} here</span>
  {#if watching}
    <span class="faint count" title="{watching} watching through the spectator link"><span aria-hidden="true">👁</span> {watching}<span class="sr-only"> watching</span></span>
  {/if}
</div>

<style>
  .presence { display: flex; align-items: center; gap: 0.3rem; }
  .avatar {
    width: 30px; height: 30px; border-radius: 50%; display: grid; place-items: center; position: relative;
    background: var(--surface-2); box-shadow: inset 0 0 0 2px var(--colour); font-size: 0.8rem; font-weight: 700;
    opacity: 0.45; filter: grayscale(0.6); transition: opacity 0.3s, filter 0.3s;
  }
  .avatar.on { opacity: 1; filter: none; }
  .avatar.on::after { content: ""; position: absolute; right: -1px; bottom: -1px; width: 9px; height: 9px; border-radius: 50%; background: var(--good); box-shadow: 0 0 0 2px var(--bg); }
  .count { font-size: 0.8rem; margin-left: 0.2rem; white-space: nowrap; }
</style>
