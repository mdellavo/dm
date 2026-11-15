<script lang="ts">
  // The header's sound button: music and ambience on or off and how loud, effects
  // on or off, and reading the story aloud, remembered in this browser. It also says
  // what's playing, and who made it.
  import { sound, track } from "../lib/sound.svelte";
  import { NARRATORS } from "../lib/voice/cast";
  import { reader } from "../lib/voice/reader.svelte";

  let open = $state(false);
  let host: HTMLElement | undefined = $state();
  const now = $derived(track(sound.tone, sound.fight));
  const silent = $derived(!sound.music && !sound.effects && !sound.ambience && !sound.voice);

  // A click elsewhere or Escape closes it.
  $effect(() => {
    if (!open) return;
    const away = (event: PointerEvent) => {
      if (!host?.contains(event.target as Node)) open = false;
    };
    const escape = (event: KeyboardEvent) => event.key === "Escape" && (open = false);
    addEventListener("pointerdown", away, true);
    addEventListener("keydown", escape);
    return () => {
      removeEventListener("pointerdown", away, true);
      removeEventListener("keydown", escape);
    };
  });
</script>

<div class="sound" bind:this={host}>
  <button type="button" class="quiet toggle" aria-label="Sound" aria-haspopup="true" aria-expanded={open} title="Music and sound effects" onclick={() => (open = !open)}>
    <span aria-hidden="true">{silent ? "🔇" : "🔊"}</span>
  </button>
  {#if open}
    <div class="panel card" role="group" aria-label="Sound">
      <label class="row">
        <input type="checkbox" checked={sound.music} onchange={(event) => sound.set({ music: event.currentTarget.checked })} />
        Music
      </label>
      <input
        type="range"
        min="0"
        max="1"
        step="0.05"
        aria-label="Music volume"
        disabled={!sound.music}
        value={sound.volume}
        oninput={(event) => sound.set({ volume: Number(event.currentTarget.value) })}
      />
      {#if sound.music}
        <p class="faint note">
          {#if !sound.unlocked}Starts when you click or tap anywhere in the game.
          {:else if sound.tone === null}Plays while the game is on.
          {:else}Playing “{now.title}” by {now.by}.{/if}
        </p>
      {/if}
      <label class="row">
        <input type="checkbox" checked={sound.ambience} onchange={(event) => sound.set({ ambience: event.currentTarget.checked })} />
        Ambience
      </label>
      <input
        type="range"
        min="0"
        max="1"
        step="0.05"
        aria-label="Ambience volume"
        disabled={!sound.ambience}
        value={sound.ambienceVolume}
        oninput={(event) => sound.set({ ambienceVolume: Number(event.currentTarget.value) })}
      />
      <label class="row">
        <input type="checkbox" checked={sound.effects} onchange={(event) => sound.set({ effects: event.currentTarget.checked })} />
        Sound effects
      </label>
      {#if sound.canSpeak || reader.supported}
        <label class="row">
          <input type="checkbox" checked={sound.voice} onchange={(event) => sound.set({ voice: event.currentTarget.checked })} />
          Read the story aloud
        </label>
      {/if}
      {#if sound.voice && reader.supported}
        <div class="voices">
          <label class="row">
            <input type="checkbox" checked={sound.natural} onchange={(event) => sound.set({ natural: event.currentTarget.checked })} />
            Natural voices, one for each character
          </label>
          {#if sound.natural}
            <label class="narrator">
              Narrator
              <select value={sound.narrator} onchange={(event) => sound.set({ narrator: event.currentTarget.value })}>
                {#each NARRATORS as choice (choice.id)}
                  <option value={choice.id}>{choice.label}</option>
                {/each}
              </select>
            </label>
            <p class="faint note">
              {#if reader.status === "loading"}Fetching the voices: {Math.round(reader.progress * 100)}%. This happens once.
              {:else if reader.status === "ready"}Ready. They run on this device.
              {:else if reader.status === "failed"}They couldn't load here, so your browser's voice reads instead.
              {:else}A one-time download of about 185 MB. They run on this device.{/if}
            </p>
          {/if}
        </div>
      {/if}
    </div>
  {/if}
</div>

<style>
  .sound { position: relative; }
  .toggle { min-height: 0; padding: 0.2rem 0.4rem; font-size: 1rem; line-height: 1; }
  .panel { position: absolute; right: 0; top: calc(100% + 0.4rem); z-index: 20; width: 15rem; padding: 0.75rem; display: grid; gap: 0.5rem; box-shadow: 0 12px 30px rgb(0 0 0 / 0.5); }
  .panel .row { display: flex; align-items: center; gap: 0.5rem; margin: 0; font-size: 0.9rem; color: var(--text); cursor: pointer; }
  .panel input[type="checkbox"] { width: auto; margin: 0; padding: 0; accent-color: var(--accent); }
  .panel input[type="range"] { width: 100%; padding: 0; border: 0; background: none; accent-color: var(--accent); }
  .note { margin: 0; font-size: 0.78rem; line-height: 1.35; }
  .voices { display: grid; gap: 0.45rem; padding-left: 1.4rem; }
  .narrator { display: grid; gap: 0.25rem; margin: 0; font-size: 0.82rem; color: var(--muted); }
  .narrator select { width: 100%; font-size: 0.9rem; padding: 0.3rem 0.4rem; }
  @media (pointer: coarse) { .narrator select { font-size: 16px; } }
</style>
