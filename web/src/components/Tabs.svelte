<script lang="ts">
  import type { Snippet } from "svelte";

  let {labels, panel}:{labels:string[]; panel:Snippet<[number]>}=$props();
  const id=$props.id();
  let current=$state(0);
  function navigate(event:KeyboardEvent, i:number) {
    const next:Record<string,number> = {
      Home:0, End:labels.length-1, ArrowLeft:(i+labels.length-1)%labels.length, ArrowRight:(i+1)%labels.length
    };
    if (!Object.hasOwn(next,event.key)) return;
    event.preventDefault();
    current=next[event.key];
    document.getElementById(id+current)?.focus();
  }
</script>

<div role="tablist" aria-label="Adobe app">
  {#each labels as label, i (label)}
    <button type="button" role="tab" id={id+i} aria-selected={current===i} tabindex={current===i?0:-1}
      aria-controls={id+"panel"} onclick={()=>current=i} onkeydown={e=>navigate(e,i)}>{label}</button>
  {/each}
</div>
<div role="tabpanel" id={id+"panel"} tabindex="0" aria-labelledby={id+current}>{@render panel(current)}</div>
<style>
  [role=tablist] { display:flex; justify-content:space-between; border-bottom:1px solid var(--color-rule); gap:8px; margin-top:1rem }
  button { font-size:.92rem; min-height:44px; color:var(--color-muted); border-bottom:2px solid transparent }
  [aria-selected=true] { font-weight:650; color:var(--color-ink); border-color:currentColor }
</style>
