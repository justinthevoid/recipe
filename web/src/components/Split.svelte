<script lang="ts" module>
  export type Picture = {src:string; srcset:string};
</script>

<script lang="ts">
  import { ArrowLeftRight } from "@lucide/svelte";

  type Props = {alt:string; name:string; original:Picture; converted:Picture; labels:[string,string]; before?:Picture; width:number; height:number};
  let {alt, name, original, converted, labels, before, width, height}:Props = $props();
  let split = $state(50);
  let unedited = $state(false);
  const left = $derived(unedited && before ? before : original);
  const leftLabel = $derived(unedited ? "Unedited" : labels[0]);
  const sizes = "(max-width: 900px) 100vw, 660px";
</script>

<div class="frame" style:--split={`${split}%`} style:aspect-ratio={`${width}/${height}`}>
  <img src={left.src} srcset={left.srcset} {sizes} alt={alt} {width} {height} loading="lazy"/>
  <img src={converted.src} srcset={converted.srcset} {sizes} alt="" {width} {height} loading="lazy"/>
  <div class="divider"><span><ArrowLeftRight size={17}/></span></div>
  <input type="range" min="0" max="100" bind:value={split}
    aria-label={`${name}: compare ${leftLabel} with ${labels[1]}`} aria-valuetext={`${split}% ${leftLabel}`}/>
  <span class="tag">{leftLabel}</span><span class="tag">{labels[1]}</span>
</div>
{#if before}
  <button type="button" aria-pressed={unedited} aria-label={`Show the unedited photo, ${name}`} onclick={()=>unedited=!unedited}>Show the unedited photo</button>
{/if}

<style>
  .frame { position:relative; overflow:hidden; background:#24231f; border-radius:2px }
  img { display:block; width:100%; height:100%; object-fit:cover }
  img + img { position:absolute; inset:0; clip-path:inset(0 0 0 var(--split)) }
  .divider { position:absolute; left:var(--split); inset-block:0; width:2px; transform:translateX(-50%); background:white }
  .divider span { position:absolute; top:50%; left:50%; transform:translate(-50%,-50%); border-radius:50%; background:white; width:38px; height:38px; display:grid; place-items:center; box-shadow:0 2px 10px #1112 }
  input { position:absolute; inset:0; width:100%; height:100%; opacity:0; cursor:ew-resize; touch-action:pan-y }
  .frame:has(:focus-visible) { outline:3px solid var(--color-ink); outline-offset:3px }
  .tag { position:absolute; top:12px; left:12px; pointer-events:none; color:white; background:#181812db; font-size:.8125rem; font-weight:510; padding:4px 9px; border-radius:3px }
  .tag:last-child { right:12px; left:auto }
  button { min-height:44px; padding:0; font-size:.9375rem; font-weight:600; text-decoration:underline; text-underline-offset:4px }
  button[aria-pressed=true] { text-decoration-thickness:3px }
</style>
