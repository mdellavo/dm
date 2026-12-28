<script lang="ts">
  // One round's game log, for admins: the prompt the DM was given (the system prompt
  // and the round's own), each request to Claude and its response, whole, with its
  // thinking, text and tool calls, each tool call's result, and what the round cost
  // and changed. Long parts fold away; everything can be opened.
  import { onMount } from "svelte";
  import { get } from "../lib/api";

  let { slug, round }: { slug: string; round: number } = $props();

  interface Entry {
    id: number;
    at: number;
    round: number;
    kind: string;
    user_id: string | null;
    // The log keeps whatever each kind wrote.
    // eslint-disable-next-line @typescript-eslint/no-explicit-any
    data: any;
  }
  type Block = { type: string; text?: string; thinking?: string; name?: string; input?: unknown; content?: unknown; tool_use_id?: string; is_error?: boolean };

  let entries = $state<Entry[] | null>(null);
  let error = $state<string | null>(null);

  onMount(async () => {
    try {
      entries = (await get<{ entries: Entry[] }>(`/admin/games/${slug}/log?round=${round}`)).entries;
    } catch (e) {
      error = (e as Error).message;
    }
  });

  const pretty = (value: unknown) => (typeof value === "string" ? value : JSON.stringify(value, null, 2));
  const time = (ms: number) => new Date(ms).toLocaleTimeString();
  const blocks = (content: unknown): Block[] => (typeof content === "string" ? [{ type: "text", text: content }] : Array.isArray(content) ? (content as Block[]) : []);
  const tokens = (usage: Record<string, number> | undefined) =>
    usage
      ? Object.entries(usage)
          .filter(([, value]) => typeof value === "number" && value > 0)
          .map(([key, value]) => `${key.replace(/_tokens$/, "").replace(/_/g, " ")} ${value.toLocaleString()}`)
          .join(" · ")
      : "";
  const KINDS: Record<string, string> = {
    prompt: "Prompt",
    api: "Request and response",
    tool: "Tool call",
    round: "Round played",
    state: "The world after",
    cost: "Cost",
    action: "Action",
    start: "Game created",
    started: "Game started",
    joined: "A player joined",
    member_removed: "A player was removed",
    unbanned: "A ban was lifted",
    end: "Game ended",
    request_decided: "A join request was decided",
    watch_link: "Spectator link changed",
    failed: "The round failed",
    paused: "Paused",
  };
</script>

<div class="log">
  {#if error}
    <p class="error">{error}</p>
  {:else if !entries}
    <p class="muted">Loading the log…</p>
  {:else if !entries.length}
    <p class="muted">Nothing logged for this round.</p>
  {:else}
    {#each entries as entry (entry.id)}
      <div class="entry {entry.kind}">
        <p class="head"><strong>{KINDS[entry.kind] ?? entry.kind}</strong> <span class="faint">{time(entry.at)}{entry.user_id ? ` · player ${entry.user_id}` : ""}</span></p>

        {#if entry.kind === "prompt"}
          <p class="faint meta">{entry.data.model} · effort {entry.data.effort ?? "default"} · up to {entry.data.max_tokens?.toLocaleString()} tokens</p>
          <details>
            <summary>System prompt ({entry.data.system?.length?.toLocaleString() ?? 0} characters)</summary>
            <pre>{entry.data.system}</pre>
          </details>
          <details open>
            <summary>Round prompt</summary>
            <pre>{entry.data.user}</pre>
          </details>

        {:else if entry.kind === "api"}
          {const response = $derived(entry.data.response)}
          <p class="faint meta">
            Attempt {entry.data.attempt + 1}
            {#if response} · {response.stop_reason} · {tokens(response.usage)}{/if}
          </p>
          {#if entry.data.error}<p class="error">{pretty(entry.data.error)}</p>{/if}
          <details>
            <summary>Request: {entry.data.request?.messages?.length ?? 0} messages{entry.data.request?.tools ? `, ${entry.data.request.tools.length} tools` : ""}</summary>
            {#each entry.data.request?.messages ?? [] as message, index (index)}
              <div class="message">
                <p class="role">{message.role}</p>
                {#each blocks(message.content) as block, b (b)}
                  {#if block.type === "text"}<pre>{block.text}</pre>
                  {:else if block.type === "tool_result"}<p class="faint small">Result for {block.tool_use_id}{block.is_error ? " (error)" : ""}</p><pre>{pretty(block.content)}</pre>
                  {:else if block.type === "tool_use"}<p class="faint small">Called {block.name}</p><pre>{pretty(block.input)}</pre>
                  {:else if block.type === "thinking"}<p class="faint small">Thinking</p><pre class="thinking">{block.thinking}</pre>
                  {:else}<pre>{pretty(block)}</pre>{/if}
                {/each}
              </div>
            {/each}
            <details>
              <summary>The whole request</summary>
              <pre>{pretty(entry.data.request)}</pre>
            </details>
          </details>
          {#if response}
            <div class="response">
              {#each blocks(response.content) as block, b (b)}
                {#if block.type === "thinking"}
                  <details><summary>Thinking</summary><pre class="thinking">{block.thinking}</pre></details>
                {:else if block.type === "text"}
                  <pre>{block.text}</pre>
                {:else if block.type === "tool_use"}
                  <details open={block.name !== "update_state"}>
                    <summary>Calls <code>{block.name}</code></summary>
                    <pre>{pretty(block.input)}</pre>
                  </details>
                {:else if block.type === "redacted_thinking"}
                  <p class="faint small">Thinking (redacted)</p>
                {:else}
                  <details><summary>{block.type}</summary><pre>{pretty(block)}</pre></details>
                {/if}
              {/each}
              <details>
                <summary>The whole response</summary>
                <pre>{pretty(response)}</pre>
              </details>
            </div>
          {/if}

        {:else if entry.kind === "tool"}
          <p class="meta"><code>{entry.data.tool}</code>{#if entry.data.refused}<span class="refused">refused</span>{/if}</p>
          <details>
            <summary>Input</summary>
            <pre>{pretty(entry.data.input)}</pre>
          </details>
          <details>
            <summary>Result</summary>
            <pre>{pretty(entry.data.output)}</pre>
          </details>

        {:else if entry.kind === "cost"}
          <p class="meta">${Number(entry.data.usd).toFixed(4)}</p>

        {:else if entry.kind === "action"}
          <p class="meta">{entry.data.text}</p>

        {:else}
          <details>
            <summary>Details</summary>
            <pre>{pretty(entry.data)}</pre>
          </details>
        {/if}
      </div>
    {/each}
  {/if}
</div>

<style>
  .log { display: grid; gap: 0.6rem; }
  .entry { border-left: 3px solid var(--line); padding: 0.1rem 0 0.2rem 0.7rem; display: grid; gap: 0.3rem; min-width: 0; }
  .entry.prompt { border-left-color: var(--accent); }
  .entry.api { border-left-color: #6aa8ff; }
  .entry.tool { border-left-color: var(--good); }
  .head { margin: 0; font-size: 0.85rem; font-family: var(--sans); }
  .meta { margin: 0; font-size: 0.8rem; font-family: var(--sans); }
  .small { margin: 0.3rem 0 0.1rem; font-size: 0.75rem; font-family: var(--sans); }
  details { min-width: 0; }
  summary { cursor: pointer; font-size: 0.8rem; color: var(--muted); font-family: var(--sans); }
  pre {
    margin: 0.3rem 0 0;
    max-height: 22rem;
    overflow: auto;
    padding: 0.55rem 0.7rem;
    border-radius: 6px;
    background: var(--bg);
    border: 1px solid var(--line);
    font: 0.76rem/1.45 var(--mono);
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    color: var(--text);
  }
  .thinking { color: var(--muted); font-style: italic; }
  .message { margin-top: 0.4rem; }
  .role { margin: 0.4rem 0 0; font-size: 0.72rem; text-transform: uppercase; letter-spacing: 0.06em; color: var(--accent); font-family: var(--sans); }
  .response { display: grid; gap: 0.3rem; }
  .refused { margin-left: 0.4rem; font-size: 0.7rem; padding: 0.05em 0.5em; border-radius: 99px; background: var(--danger); color: #fff; }
  code { font-family: var(--mono); font-size: 0.8rem; }
</style>
