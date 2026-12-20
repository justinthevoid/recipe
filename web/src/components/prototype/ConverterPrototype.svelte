<script lang="ts">
  // All homepage studies share / and the same conversion engine.
  import { tick, onDestroy } from 'svelte';
  import { ArrowRight, ArrowLeft, ArrowUpRight, FolderOpen, LockKeyhole, ChevronRight, Download, X, Menu, ChevronsLeftRight, Camera, Image, Check, CircleAlert } from '@lucide/svelte';
  import { run, inspect, convertPreset, type Preset } from './convert';
  import HybridConverter from './HybridConverter.svelte';
  import Guide from './Guide.svelte';
  import PrototypeSwitcher from './PrototypeSwitcher.svelte';
  import './prototype.css';
  import './hybrid.css';
  import './homepage-studies.css';
  import { withType, withInk, withPhoto, type Variant } from './directions';

  let variant = $state<Variant>('A');
  const hybrid = $derived(variant.startsWith('H'));
  const scenes = [
    {image:'dusk', title:'Evening light', alt:'Pink clouds catching the light above the Dolomites', note:'In low sun, ease back on saturation to keep the pink in the clouds.'},
    {image:'street', title:'Overcast streets', alt:'Colorful hillside buildings in San Francisco', note:'Flat light leaves room for contrast. Use the white facades to judge the warmth of the shadows.'},
    {image:'snow', title:'Winter sun', alt:'Snowy peaks below a clear blue sky', note:'Expose for the snow. Keep enough detail in the shadows to separate the ridges.'}
  ];
  let index = $state(0), split = $state(43), busy = $state(false), drag = $state(false), menu = $state(false);
  let pending = $state<Preset>(), filename = $state('');
  let error = $state(''), info = $state(''), guideNikon = $state(true);
  let dialog:HTMLDialogElement, file:HTMLInputElement;
  let title=$state<HTMLHeadingElement>(), picker=$state<HTMLButtonElement>();
  let result = $state<Awaited<ReturnType<typeof run>>>();
  const studio = import.meta.env.PUBLIC_STUDIO_URL || 'http://127.0.0.1:18432/studio/';
  function show(text:string) {
    info = text;
    menu = false;
    dialog.showModal();
  }
  function clear() {
    if(result) URL.revokeObjectURL(result.url);
    result=undefined;
    pending=undefined;
    error='';
  }
  onDestroy(clear);
  async function reset() {
    clear(); menu=false;
    await tick();
    window.scrollTo(0,0);
    document.querySelector('.converter')?.scrollTo(0,0);
    picker?.focus({preventScroll:true});
  }
  async function convert(input?: File | 'np3' | 'xmp') {
    if(busy || (!input && !pending)) return;
    if(input) clear();
    error=''; busy=true;
    try {
      if(input && hybrid) {
        pending=await inspect(input);
        filename=pending.filename.replace(/\.[^.]*$/, '').replace(/[\\/:*?"<>|]/g,'-').slice(0,100);
        await tick();
        document.querySelector<HTMLInputElement>('#hy-name')?.focus({preventScroll:true});
        return;
      }
      if(input) result=await run(input);
      else if(pending) {
        const output=await convertPreset(pending);
        result={...output,download:filename.trim()+'.'+pending.target};
        pending=undefined;
      }
      await tick();
      window.scrollTo(0,0);
      document.querySelector('.converter')?.scrollTo(0,0);
      title?.focus({preventScroll:true});
    } catch(e) {
      error = e instanceof Error && /^(This looks|Choose a single|The converter couldn’t)/.test(e.message) ? e.message :
        'We couldn’t read this preset. Choose a Nikon .np3 or a Lightroom .xmp preset, not a photo or ZIP.';
    } finally { busy=false; }
  }
  function drop(e:DragEvent) {
    e.preventDefault(); drag=false;
    if(e.dataTransfer?.files.length===1) void convert(e.dataTransfer.files[0]);
    else { clear(); error='Drop just one preset at a time.'; }
  }
</script>
<svelte:window ondragover={e=>{e.preventDefault();drag=true}} ondragleave={e=>{if(!e.relatedTarget)drag=false}} ondrop={drop}/>

{#snippet header()}
  <header>
    <button class="brand" aria-label="Recipe home" onclick={reset}><svg viewBox="0 0 36 32" class="mark" aria-hidden="true" fill="currentColor"><path d="M1 5h10v22H1zM13 5h7l4 22h-7zM22 5h7l6 22h-7z"/></svg>Recipe</button>
    <button class="mobile-menu" aria-expanded={menu} onclick={()=>menu=!menu}>{#if menu}<X/>{:else}<Menu/>{/if}Menu</button>
    <nav class:open={menu} aria-label="Main">
      <button aria-current="page" onclick={reset}>Convert</button>
      <button onclick={()=>show('Camera support')}>Camera support</button>
      <button onclick={()=>show('Guides')}>Guides</button>
      <a href="https://github.com/justinthevoid/recipe">Open source<ArrowUpRight/></a>
      <a href={studio+'?variant='+(hybrid?'H':variant)}>Studio<ArrowUpRight/></a>
    </nav>
  </header>
{/snippet}

{#snippet choose()}
  <div class="choose" class:drag>
    <button class="primary" bind:this={picker} disabled={busy} onclick={()=>file.click()}><FolderOpen size={20}/>{busy?'Converting…':'Choose preset'}</button>
    <span class="drop">or drop a .xmp or .np3 file</span>
    <span class="privacy"><LockKeyhole size={15}/>Your preset stays on this device.</span>
    {#if error}<p class="error" role="alert">{error}</p>{/if}
  </div>
{/snippet}

{#snippet demos()}
  <div class="demos">
    <h2>Try a sample</h2>
    {#each ['xmp','np3'] as kind}
      {@const forward=kind==='xmp'}
      <button disabled={busy} onclick={()=>convert(forward?'xmp':'np3')}>
        {#if forward}<Image/>{:else}<Camera/>{/if}
        <span>{forward?'Lightroom':'Nikon Zf'}</span><ArrowRight size={17}/><span>{forward?'Nikon Zf':'Lightroom'}</span>
        <small>.{kind}</small><ChevronRight size={16}/>
      </button>
    {/each}
  </div>
{/snippet}

{#snippet photo(i:number, interactive=true)}
  {@const s=scenes[i]}
  <div class="photo" style:--split={split+'%'}>
    <img src={'/prototype/'+s.image+'.webp'} alt={s.alt} class="before" />
    <img src={'/prototype/'+s.image+'.webp'} alt="" class="after" />
    <span class="divider">{#if interactive}<i><ChevronsLeftRight size={20}/></i>{/if}</span>
    {#if interactive}
      <span class="badge">Original</span><span class="badge right">Alpine Fade</span>
      <input type="range" min="0" max="100" aria-label="Compare original and Alpine Fade" bind:value={split}/>
    {/if}
  </div>
{/snippet}

{#snippet paging()}
  <div class="paging">
    <button aria-label="Previous scene" onclick={()=>index=(index+2)%3}><ArrowLeft/></button>
    <button aria-label="Next scene" onclick={()=>index=(index+1)%3}><ArrowRight/></button>
  </div>
{/snippet}

{#snippet VariantA()}
  <main class="workbench">
    <section>
      <h1>Your Lightroom look on your Zf</h1>
      <p>Move presets between Lightroom and Nikon in either direction. Recipe detects the file type.</p>
      {@render choose()}
      {@render demos()}
    </section>
    <figure>
      {@render photo(index)}
      <figcaption><div><strong>{scenes[index].title}</strong><span>Estimated preview</span></div>{@render paging()}</figcaption>
    </figure>
  </main>
{/snippet}

{#snippet VariantB()}
  <main class="catalogue">
    <div class="intro">
      <div><h1>Your Lightroom look on your Zf</h1><p>Move presets between Nikon and Lightroom in either direction.</p></div>
      {@render choose()}
    </div>
    {@render demos()}
    <figure>
      {@render photo(index)}
      <figcaption>
        <div><h2>Alpine Fade</h2><span>{scenes[index].title} · Estimated preview</span></div>
        <p>{scenes[index].note}</p>{@render paging()}
      </figcaption>
    </figure>
  </main>
{/snippet}

{#snippet VariantC()}
  <main class="contact">
    <div class="transfer">
      <div><h1>Your Lightroom look on your Zf</h1>
        <p>Convert a preset either way. Recipe detects the direction.</p>
      </div>
      {@render choose()}
    </div>
    <section class="proof">
      <div class="proofTitle"><h2>Alpine Fade</h2><span>Estimated preview</span></div>
      <div class="frames">
        {#each scenes as scene,i}
          <figure>{@render photo(i,false)}<figcaption>{scene.title}</figcaption></figure>
        {/each}
      </div>
      <label>Original<input type="range" min="0" max="100" aria-label="Compare all three scenes" bind:value={split}/>Alpine Fade</label>
    </section>
    {@render demos()}
  </main>
{/snippet}

{#snippet output(r:Awaited<ReturnType<typeof run>>)}
  <main class="output">
    <div>
      <button class="back" onclick={reset}><ArrowLeft size={17}/>Try another</button>
      <h1 bind:this={title} tabindex="-1">{r.name}</h1>
      <p>{r.filename} → {r.nikon?'Nikon Zf (.np3)':'Lightroom (.xmp)'}</p>
      <section class="report">
        <h2><Check/>Carried over</h2>
        <p>{r.same.join(', ') || 'No exact matches among the settings checked.'}</p>
        {#if r.changed.length}
          <h2>Adjusted</h2>
          <p>{r.changed.join(', ')}. Check these values on a familiar photo.</p>
        {/if}
        {#if r.missing.length}
          <h2><CircleAlert/>Didn’t carry over</h2>
          <p>{r.missing.join(', ')}</p>
          <p>{r.nikon?(r.missing.some(k=>['Temperature','Tint','Warmth offset','Tint offset'].includes(k))?'Set white balance on the camera. Finish any remaining edits in Lightroom.':'Keep the original preset for these edits in Lightroom.'):'Fine-tune these by hand in Lightroom after import.'}</p>
        {:else}
          <p>No settings were missing among those checked.</p>
        {/if}
      </section>
      <a class="primary" href={r.url} download={r.download}><Download size={20}/>Download {r.download}</a>
      <p class="note">Beta · We compared common settings that were changed from zero. The look may differ. Test before a shoot.</p>
    </div>
    <Guide nikon={r.nikon} name={r.name}/>
  </main>
{/snippet}

<div class={'converter '+variant} class:H={hybrid} class:review={(result || hybrid) && import.meta.env.DEV}
  class:typeset={withType(variant)} class:ink={withInk(variant)} class:photographic={withPhoto(variant)}>
  <input hidden type="file" bind:this={file} accept=".np3,.xmp" onchange={()=>{void convert(file.files?.[0]);file.value=''}}/>
  {@render header()}
  {#if hybrid}
    <HybridConverter {scenes} photographic={withPhoto(variant)} bind:index bind:split {busy} {error} {result} {pending} bind:filename
      choose={()=>file.click()} sample={convert} finish={()=>convert()} {reset} bind:title bind:picker/>
  {:else if result}{@render output(result)}
  {:else if variant==='A'}{@render VariantA()}
  {:else if variant==='B'}{@render VariantB()}
  {:else}{@render VariantC()}{/if}
  {#if !result}<footer>Recipe beta <button onclick={()=>show('How close is the conversion?')}>What changes in conversion?</button></footer>{/if}
  {#if drag}<div class="dragging">Drop one preset here</div>{/if}
  <dialog bind:this={dialog} aria-label={info}>
    <div class="top"><h2>{info}</h2><button aria-label="Close" onclick={()=>dialog.close()}><X/></button></div>
    {#if info==='Guides'}
      <div class="guideChoice">
        <button aria-pressed={guideNikon} onclick={()=>guideNikon=true}>Nikon Zf</button>
        <button aria-pressed={!guideNikon} onclick={()=>guideNikon=false}>Adobe</button>
      </div>
      {#key guideNikon}<Guide nikon={guideNikon}/>{/key}
    {:else if info==='Camera support'}
      <p>The sample guide covers the Nikon Zf. For other models, check your camera manual for .np3 support and the type of Picture Control it accepts. The Z fc is a different model.</p>
      <a href="https://onlinemanual.nikonimglib.com/zf/en/picture_controls_37.html">Zf Picture Controls manual <ArrowUpRight/></a>
    {:else}
      <p>Nikon and Lightroom treat color and contrast differently. Recipe compares common settings, but a matching value can look different. Masks, profiles and some effects may need hand editing.</p>
      <p>These sample photos use illustrative filters. They don’t predict the result of your own preset.</p>
    {/if}
  </dialog>
</div>
<PrototypeSwitcher bind:variant/>
