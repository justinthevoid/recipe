<script lang="ts">
  import { Check, CircleMinus, SlidersHorizontal } from "@lucide/svelte";

  let {items, kind, nikon}:{items:string[]; kind:"same"|"adjusted"|"missing"; nikon:boolean}=$props();
  const title = {same:"Carried over", adjusted:"Adjusted", missing:"Didn’t carry over"};
  function tip(label:string) {
    if (!nikon) return "Adjust in Lightroom after import.";
    if (["Temperature","Tint","Warmth offset","Tint offset"].includes(label)) return "Set white balance on your camera.";
    if (label==="Local masks") return "Apply masks to individual photos in Lightroom.";
    return "Apply this edit in Lightroom after the shoot.";
  }
</script>
<h2>{title[kind]}</h2>
{#if items.length}
  <ul>
    {#each items as item (item)}
      <li>
        {#if kind==="same"}<Check size={17}/>
        {:else if kind==="adjusted"}<SlidersHorizontal size={16}/>
        {:else}<CircleMinus size={17}/>{/if}
        <div>{item}{#if kind==="missing"}<p>{tip(item)}</p>{/if}</div>
      </li>
    {/each}
  </ul>
  {#if kind==="adjusted"}<p>These values changed. Check the look on a familiar photo.</p>{/if}
{:else}
  <p>{kind==="same" ? "No matching values among the settings checked." : "Nothing missing among the settings checked."}</p>
{/if}
<style>
  h2 { margin:1.6rem 0 .6rem }
  li { display:flex; align-items:baseline; gap:12px; padding:8px 0; border-bottom:1px solid var(--color-rule) }
  li :global(svg) { flex:none; align-self:flex-start; margin-top:4px }
  p { color:var(--color-muted); font-size:.91rem; margin-top:.3rem }
</style>
