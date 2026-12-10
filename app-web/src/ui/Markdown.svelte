<!-- Markdown, drawn from its tokens: nothing in it is ever used as HTML. -->
<script lang="ts">
  import { parse, plain, safeHref, type Token } from "../lib/markdown";

  let { text }: { text: string } = $props();
  const tokens = $derived(parse(text));
  type T = Token & { tokens?: Token[]; text?: string; raw: string };
  const kids = (t: Token): T[] => ((t as T).tokens ?? []) as T[];
  const str = (t: Token): string => (t as T).text ?? t.raw;
</script>

{#snippet inline(list: T[])}
  {#each list as t, i (i)}
    {#if t.type === "strong"}<strong>{@render inline(kids(t))}</strong>
    {:else if t.type === "em"}<em>{@render inline(kids(t))}</em>
    {:else if t.type === "del"}<del>{@render inline(kids(t))}</del>
    {:else if t.type === "codespan"}<code>{plain(str(t))}</code>
    {:else if t.type === "br"}<br />
    {:else if t.type === "link"}
      {@const href = safeHref((t as unknown as { href: string }).href)}
      {#if href}<a {href} title={href} target="_blank" rel="noopener noreferrer">{@render inline(kids(t))}</a>{:else}{@render inline(kids(t))}{/if}
    {:else if t.type === "image"}[{str(t) || "image"}]
    {:else if t.type === "html"}{t.raw}
    {:else if t.type === "checkbox"}<!-- the list item draws it -->
    {:else if kids(t).length}{@render inline(kids(t))}
    {:else}{plain(str(t))}{/if}
  {/each}
{/snippet}

{#snippet blocks(list: T[])}
  {#each list as t, i (i)}
    {#if t.type === "heading"}<p class="h h{(t as unknown as { depth: number }).depth}" role="heading" aria-level={(t as unknown as { depth: number }).depth}>{@render inline(kids(t))}</p>
    {:else if t.type === "paragraph"}<p>{@render inline(kids(t))}</p>
    {:else if t.type === "code"}<pre>{str(t)}</pre>
    {:else if t.type === "blockquote"}<blockquote>{@render blocks(kids(t))}</blockquote>
    {:else if t.type === "hr"}<hr />
    {:else if t.type === "list"}
      {@const l = t as unknown as { ordered: boolean; start: number | ""; items: (T & { task: boolean; checked?: boolean })[] }}
      <svelte:element this={l.ordered ? "ol" : "ul"} start={l.ordered && l.start !== "" ? l.start : undefined}>
        {#each l.items as it, n (n)}<li class:task={it.task}>{#if it.task}<span class="dim">{it.checked ? "☑" : "☐"}</span> {/if}{@render blocks(kids(it))}</li>{/each}
      </svelte:element>
    {:else if t.type === "table"}
      {@const tb = t as unknown as { header: { tokens: T[] }[]; rows: { tokens: T[] }[][] }}
      <div class="table"><table><thead><tr>{#each tb.header as c, n (n)}<th>{@render inline(c.tokens)}</th>{/each}</tr></thead><tbody>{#each tb.rows as r, m (m)}<tr>{#each r as c, n (n)}<td>{@render inline(c.tokens)}</td>{/each}</tr>{/each}</tbody></table></div>
    {:else if t.type === "html"}<p>{t.raw}</p>
    {:else if t.type === "space" || t.type === "def"}<!-- nothing to draw -->
    {:else}{@render inline(kids(t).length ? kids(t) : [t])}{/if}
  {/each}
{/snippet}

<div class="md">{@render blocks(tokens as T[])}</div>

<style>
  .md { overflow-wrap: anywhere; user-select: text; line-height: 1.5; }
  .md :global(> * + *) { margin-top: 10px; }
  p { white-space: pre-wrap; }
  .h { font-weight: bold; }
  .h1 { font-size: 1.3em; }
  .h2 { font-size: 1.15em; }
  code { color: var(--yellow); }
  pre { margin: 0; margin-top: 10px; padding: 8px 10px; background: var(--faint); overflow-x: auto; font: inherit; }
  blockquote { margin: 10px 0 0; padding-left: 12px; border-left: 2px solid var(--line); color: var(--dim); }
  ul, ol { margin: 8px 0 0; padding-left: 24px; }
  li + li { margin-top: 2px; }
  .task { list-style: none; margin-left: -18px; }
  hr { border: 0; border-top: 1px solid var(--line); margin: 12px 0; }
  .table { overflow-x: auto; margin-top: 10px; }
  table { border-collapse: collapse; }
  th, td { border: 1px solid var(--line); padding: 3px 8px; text-align: left; vertical-align: top; }
</style>
