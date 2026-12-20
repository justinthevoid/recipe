<script lang="ts">
  import { onMount } from 'svelte';
  import { labels, type Variant } from './directions';
  let { variant = $bindable<Variant>('A') }: {variant: Variant} = $props();
  const keys = Object.keys(labels) as Variant[];

  onMount(() => {
    const requested = new URL(location.href).searchParams.get('variant') as Variant;
    if (keys.includes(requested)) variant = requested;
  });

  function switchTo(next: Variant) {
    const url = new URL(location.href);
    variant = next;
    url.searchParams.set('variant', variant);
    history.replaceState(history.state, '', url);
  }

  function cycle(delta: number) {
    switchTo(keys[(keys.indexOf(variant) + delta + keys.length) % keys.length]);
  }

  function shortcut(e: KeyboardEvent) {
    if (!import.meta.env.DEV || e.defaultPrevented || e.altKey || e.metaKey || e.ctrlKey ||
        document.querySelector('dialog[open]') ||
        (e.target as HTMLElement)?.closest('input, textarea, select, [contenteditable], [role="slider"], [role="tablist"]')) return;
    if (variant.startsWith('H') && /^[0-4]$/.test(e.key)) {
      switchTo((e.key === '0' ? 'H' : 'H' + e.key) as Variant);
      return;
    }
    if (e.key !== 'ArrowRight' && e.key !== 'ArrowLeft') return;
    e.preventDefault();
    cycle(e.key === 'ArrowRight' ? 1 : -1);
  }
</script>

<svelte:window onkeydown={shortcut} />
{#if import.meta.env.DEV}
  <aside aria-label="Prototype direction">
    <button aria-label="Previous direction" onclick={() => cycle(-1)}>
      <svg viewBox="0 0 20 20" aria-hidden="true"><path d="m9 4-6 6 6 6M3 10h14"/></svg>
    </button>
    <span aria-live="polite" title="Switch with arrows or press 0 for H, 1–4 for H1–H4">
      <b>{variant}</b> {labels[variant]}
      <select aria-label="Choose direction" value={variant} onchange={e=>switchTo(e.currentTarget.value as Variant)}>
        {#each keys as key}<option value={key}>{key} · {labels[key]}</option>{/each}
      </select>
    </span>
    <button aria-label="Next direction" onclick={() => cycle(1)}>
      <svg viewBox="0 0 20 20" aria-hidden="true"><path d="m11 4 6 6-6 6M17 10H3"/></svg>
    </button>
  </aside>
{/if}

<style>
  aside { position:fixed; z-index:50; bottom:calc(10px + env(safe-area-inset-bottom)); left:50%; transform:translateX(-50%); display:flex; align-items:center; background:#18191b; color:white; font:500 14px/1 Hanken,sans-serif; white-space:nowrap; box-shadow:0 3px 18px #0003; outline:1px solid #ffffff73; border-radius:36px; }
  button { background:none; color:inherit; display:grid; place-items:center; border:none; border-radius:50%; width:44px; height:44px; cursor:pointer; }
  button:hover { background:#ffffff24 }
  button:focus-visible { outline:2px solid white; outline-offset:-4px }
  span { position:relative; display:flex; align-items:center; min-height:44px }
  select { position:absolute; inset:0; width:100%; height:100%; opacity:0; cursor:pointer }
  span:has(:focus-visible) { outline:2px solid white; outline-offset:-3px }
  b { padding-right:7px; color:#e0e0e0 }
  svg {width:18px; fill:none; stroke:currentColor; stroke-width:1.7}
  @media print { aside { display:none } }
</style>
