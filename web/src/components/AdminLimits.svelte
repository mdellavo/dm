<script lang="ts">
  // The settings admins can change while the server runs: the model and effort,
  // the spending limits and how many games may run. A change takes effect at once
  // and lasts across restarts; "Reset" goes back to the server's own (its
  // environment's).
  import { onMount } from "svelte";
  import { get, post } from "../lib/api";

  interface Limits {
    model: string;
    quiet_model: string | null;
    effort: string | null;
    cost_limit_usd: number | null;
    game_cost_limit_usd: number | null;
    user_daily_cost_usd: number | null;
    max_active_games: number;
    max_games_per_user: number;
  }
  type Key = keyof Limits;
  interface Described {
    current: Limits;
    defaults: Limits;
    overridden: Key[];
  }

  const FIELDS: { key: Key; label: string; kind: "dollars" | "count" | "model" | "quiet" | "effort"; note: string }[] = [
    { key: "cost_limit_usd", label: "Server limit", kind: "dollars", note: "All-time spend at which every game pauses" },
    { key: "game_cost_limit_usd", label: "A game", kind: "dollars", note: "What one game may spend" },
    { key: "user_daily_cost_usd", label: "A player a day", kind: "dollars", note: "What one person's games may spend in a day" },
    { key: "max_active_games", label: "Games running", kind: "count", note: "At once, on the whole server" },
    { key: "max_games_per_user", label: "Games a player", kind: "count", note: "One person may have going" },
    { key: "model", label: "Model", kind: "model", note: "The DM plays with" },
    { key: "quiet_model", label: "Quiet rounds", kind: "quiet", note: "A cheaper model for rounds that aren't openings or fights, like claude-sonnet-5-5; blank for the main one" },
    { key: "effort", label: "Effort", kind: "effort", note: "How hard it thinks" },
  ];
  const EFFORTS = ["low", "medium", "high", "xhigh", "max"];

  let described = $state<Described | null>(null);
  /// What's in each box, as typed.
  let draft = $state<Record<string, string>>({});
  let saving = $state(false);
  let error = $state<string | null>(null);
  let saved = $state(false);

  function fill(found: Described) {
    described = found;
    draft = Object.fromEntries(FIELDS.map(({ key }) => [key, found.current[key] == null ? "" : String(found.current[key])]));
  }

  onMount(async () => {
    try {
      fill(await get<Described>("/admin/settings"));
    } catch (e) {
      error = (e as Error).message;
    }
  });

  /// A box's value as the API takes it: a blank dollar box or effort is none.
  function parsed(key: Key, kind: string, text: string): unknown {
    const trimmed = text.trim();
    if (kind === "dollars") return trimmed === "" ? null : Number(trimmed);
    if (kind === "count") return Number(trimmed);
    if (kind === "effort" || kind === "quiet") return trimmed === "" ? null : trimmed;
    return trimmed;
  }

  const changes = $derived.by(() => {
    if (!described) return {};
    const changed: Record<string, unknown> = {};
    for (const { key, kind } of FIELDS) {
      const value = parsed(key, kind, draft[key] ?? "");
      if (value !== described.current[key]) changed[key] = value;
    }
    return changed;
  });

  async function send(body: { set?: Record<string, unknown>; reset?: Key[] }) {
    saving = true;
    error = null;
    saved = false;
    try {
      fill(await post<Described>("/admin/settings", body));
      saved = true;
    } catch (e) {
      error = (e as Error).message;
    } finally {
      saving = false;
    }
  }

  function save(event: SubmitEvent) {
    event.preventDefault();
    if (Object.keys(changes).length) void send({ set: changes });
  }

  function shown(key: Key, value: unknown) {
    if (value == null) return key === "effort" ? "default" : key === "quiet_model" ? "the main model" : "none";
    return typeof value === "number" && key.endsWith("_usd") ? `$${value}` : String(value);
  }
</script>

<section class="card stack">
  <h2>Limits</h2>
  <p class="faint small">Changes take effect at once and last across restarts. Leave a dollar limit blank for none.</p>
  {#if described}
    {const found = $derived(described)}
    <form class="grid" onsubmit={save}>
      {#each FIELDS as field (field.key)}
        <label class="field">
          <span class="name">{field.label}{#if found.overridden.includes(field.key)}<span class="tag">changed</span>{/if}</span>
          {#if field.kind === "effort"}
            <select bind:value={draft[field.key]}>
              <option value="">default</option>
              {#each EFFORTS as effort (effort)}<option value={effort}>{effort}</option>{/each}
            </select>
          {:else}
            <input
              bind:value={draft[field.key]}
              inputmode={field.kind === "model" || field.kind === "quiet" ? "text" : "decimal"}
              placeholder={field.kind === "dollars" ? "none" : field.kind === "quiet" ? "the main model" : ""}
            />
          {/if}
          <span class="faint note">
            {field.note}.
            {#if found.overridden.includes(field.key)}
              The server's own: {shown(field.key, found.defaults[field.key])}.
              <button type="button" class="link" disabled={saving} onclick={() => send({ reset: [field.key] })}>Reset</button>
            {/if}
          </span>
        </label>
      {/each}
      <div class="actions">
        <button class="primary" disabled={saving || !Object.keys(changes).length}>{saving ? "Saving…" : "Save"}</button>
        {#if saved && !Object.keys(changes).length}<span class="faint small">Saved.</span>{/if}
      </div>
    </form>
  {:else if !error}
    <p class="muted">Loading…</p>
  {/if}
  {#if error}<p class="error">{error}</p>{/if}
</section>

<style>
  h2 { margin: 0; font-size: 1.1rem; }
  .small { font-size: 0.82rem; margin: 0; }
  .grid { display: grid; grid-template-columns: repeat(auto-fit, minmax(14rem, 1fr)); gap: 0.9rem 1rem; }
  .field { display: grid; gap: 0.25rem; min-width: 0; }
  .name { font-size: 0.85rem; font-weight: 600; display: flex; gap: 0.4rem; align-items: center; min-height: 1.4rem; }
  .field input, .field select { min-width: 0; }
  .note { font-size: 0.76rem; }
  .tag { font-size: 0.68rem; font-weight: 500; padding: 0.05em 0.5em; border-radius: 99px; background: var(--accent); color: var(--accent-ink); }
  .link { min-height: 0; padding: 0; border: 0; background: none; color: var(--accent); font-size: inherit; text-decoration: underline; cursor: pointer; }
  .actions { grid-column: 1 / -1; display: flex; gap: 0.75rem; align-items: center; }
  @media (pointer: coarse) { .field input, .field select { font-size: 16px; } }
</style>
