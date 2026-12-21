<script lang="ts" module>
  type Sizes = {small:string; large:string};
  export type Scene = {name:string; alt:string; look:string; href:string; thumb:string; before:Sizes; after:Sizes};
</script>

<script lang="ts">
  import { ArrowLeftRight, Columns2, SquareSplitHorizontal } from "@lucide/svelte";

  let {scenes}:{scenes:Scene[]} = $props();
  let selected = $state(0);
  let split = $state(43);
  let paired = $state(false);
  const scene = $derived(scenes[selected]);
</script>

<figure>
  <div class="frame" class:paired style:--split={split+"%"}>
    {#each [false, true] as treated (treated)}
      {@const photo=treated ? scene.after : scene.before}
      <img src={photo.large} srcset={photo.small+' 800w, '+photo.large+' 1600w'}
        sizes="(max-width: 920px) 100vw, (max-width: 1560px) 58vw, 890px"
        fetchpriority="high" alt={treated ? "" : scene.alt}/>
    {/each}
    {#if !paired}
      <div class="divider"><span><ArrowLeftRight size={17}/></span></div>
      <input type="range" min="0" max="100" bind:value={split}
        aria-label={"Compare original with "+scene.look} aria-valuetext={split+"% original"}/>
    {/if}
    <span class="tag">Before</span><span class="tag">After</span>
  </div>
  <figcaption>
    <div class="caption"><a href={scene.href}>{scene.look}</a> <span>Rendered from the NP3 in NX Studio</span></div>
    <div class="scenes" role="group" aria-label="Sample scene">
      {#each scenes as photo, i (photo.name)}
        <button type="button" aria-pressed={i===selected} title={photo.name} onclick={()=>selected=i}>
          <img src={photo.thumb} alt={photo.name}/>
        </button>
      {/each}
    </div>
    <div class="modes" role="group" aria-label="Preview layout">
      <button type="button" aria-pressed={!paired} aria-label="Split view" title="Split view" onclick={()=>paired=false}><SquareSplitHorizontal size={19}/></button>
      <button type="button" aria-pressed={paired} aria-label="Side by side" title="Side by side" onclick={()=>paired=true}><Columns2 size={19}/></button>
    </div>
    <span class="sr-only">A sample look from Recipe, not your file.</span>
  </figcaption>
</figure>

<style>
  .frame { position:relative; display:flex; overflow:hidden; height:clamp(430px, 100svh - 314px, 780px); min-height:min(38vw,530px); background:#24231f; border-radius:2px }
  .frame img { width:100%; height:100%; object-fit:cover }
  .frame:not(.paired) img + img { position:absolute; inset:0; clip-path:inset(0 0 0 var(--split)) }
  .paired img { width:50% }
  .divider { position:absolute; left:var(--split); inset-block:0; width:2px; transform:translateX(-50%); background:white }
  .divider span { position:absolute; top:50%; left:50%; transform:translate(-50%,-50%); border-radius:50%; background:white; width:38px; height:38px; display:grid; place-items:center; box-shadow:0 2px 10px #1112 }
  input { position:absolute; inset:0; width:100%; height:100%; opacity:0; cursor:ew-resize; touch-action:pan-y }
  .frame:has(:focus-visible) { outline:3px solid var(--color-ink); outline-offset:3px }
  .frame:has(:focus-visible) .divider span { box-shadow:0 0 0 2px black, 0 0 0 4px white }
  .tag { position:absolute; top:16px; left:16px; pointer-events:none; color:white; background:#181812db; font-size:.8125rem; font-weight:510; padding:4px 9px; border-radius:3px }
  .tag:last-child { right:16px; left:auto }
  figcaption, .caption, .scenes, .modes { display:flex; align-items:center }
  figcaption { gap:28px; margin-top:16px }
  .caption { font:690 var(--text-heading)/1.15 var(--font-display); letter-spacing:-.018em; margin-right:auto; gap:14px }
  .caption a { text-decoration:underline; text-decoration-thickness:1px; text-underline-offset:4px }
  .caption a:hover { text-decoration-thickness:2px }
  .caption span { font:460 .875rem/1.4 var(--font-sans); color:var(--color-muted); letter-spacing:0; border-left:1px solid #cccac1; padding-left:14px }
  .scenes { gap:13px }
  .scenes button { padding-block:5px }
  .scenes img { width:54px; height:36px; object-fit:cover; border-radius:2px; outline-offset:3px }
  .scenes button:hover img { outline:1px solid var(--color-muted) }
  .scenes [aria-pressed=true] img { outline:2px solid var(--color-ink) }
  .modes { background:#ebeae5; padding:3px; gap:3px; border-radius:24px }
  .modes button { display:grid; place-items:center; width:43px; height:32px; border-radius:22px; color:var(--color-muted) }
  .modes button:hover { background:var(--color-paper) }
  .modes [aria-pressed=true] { color:var(--color-ink); background:white; box-shadow:0 1px 3px #28262124 }
  @media(max-width:1220px) {
    figcaption { gap:18px }
    .caption, .caption span { display:block; border:0; padding:0 }
    .scenes img { width:46px; height:30px }
  }
  @media(max-width:920px) {
    .frame { height:clamp(230px,48vw,390px); min-height:0 }
    figcaption { margin-top:11px }
  }
  @media(max-width:540px) {
    .frame { margin-inline:calc(-1 * var(--edge)); height:clamp(212px,33svh,350px); border-radius:0 }
    .frame:has(:focus-visible) { outline-offset:-3px }
    figcaption { gap:10px }
    .caption { font-size:1.19rem }
    .caption span { font-size:.8125rem }
    .modes button { width:35px }
    .scenes { gap:9px }
    .scenes img { width:37px; height:29px }
    .tag { top:11px; left:11px }
    .tag:last-child { right:11px }
  }
  @media(max-width:375px) {
    figcaption,.scenes { gap:8px }
    .scenes img { width:30px; height:26px }
    .modes button { width:31px }
    .caption { font-size:1.06rem }
  }
</style>
