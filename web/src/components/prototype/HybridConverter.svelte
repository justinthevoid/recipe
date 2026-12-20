<script lang="ts">
  import { ArrowRight, ArrowLeft, ArrowLeftRight, Check, CircleMinus, Columns2, Download,
    FileSliders, FolderOpen, LockKeyhole, SlidersHorizontal, SquareSplitHorizontal, X } from '@lucide/svelte';
  import type { Preset, run } from './convert';
  import Guide from './Guide.svelte';

  type Scene = {image:string; title:string; alt:string};
  type Result = Awaited<ReturnType<typeof run>>;
  let {
    scenes, photographic, index=$bindable(), split=$bindable(), busy, error, result,
    pending, filename=$bindable(), choose, sample, finish, reset, picker=$bindable(), title=$bindable()
  }:{
    scenes:Scene[]; photographic:boolean; index:number; split:number; busy:boolean; error:string; result?:Result;
    pending?:Preset; filename:string; choose:()=>void; sample:(type:'xmp'|'np3')=>void;
    finish:()=>void; reset:()=>void; picker?:HTMLButtonElement; title?:HTMLHeadingElement
  }=$props();
  let paired=$state(false);
  const scene=$derived(scenes[index]);
  const image=$derived('/prototype/'+scene.image+'.webp');
  const valid=$derived(!!filename.trim() && !/[\\/:*?"<>|]/.test(filename));
  function tip(item:string, nikon:boolean) {
    if (!nikon) return 'Adjust in Lightroom after import.';
    if (['Temperature','Tint','Warmth offset','Tint offset'].includes(item)) return 'Set white balance on the camera.';
    if(item==='Texture') return 'Add texture in Lightroom after the shoot.';
    if(item==='Local masks') return 'Apply masks to individual photos in Lightroom.';
    return 'Keep your original preset for this edit in Lightroom.';
  }
</script>

{#snippet comparison()}
  <figure class="hy-viewer">
    <figcaption>
      <div class="hy-caption">Alpine Fade <span>Sample preview</span></div>
      <div class="hy-switch" role="group" aria-label="Preview layout">
        <button aria-label="Split view" title="Split view" aria-pressed={!paired} onclick={()=>paired=false}><SquareSplitHorizontal/></button>
        <button aria-label="Side by side" title="Side by side" aria-pressed={paired} onclick={()=>paired=true}><Columns2/></button>
      </div>
    </figcaption>
    <div class="hy-frame" class:paired style:--divide={split+'%'}>
      <img src={image} alt={scene.alt} />
      <img src={image} alt="" class="hy-print"/>
      {#if !paired}
        <div class="hy-handle"><span><ArrowLeftRight size={17}/></span></div>
        <input type="range" min="0" max="100" bind:value={split}
          aria-label="Compare original with Alpine Fade" aria-valuetext={split+'% original'} />
      {/if}
      <span class="hy-tag">Before</span><span class="hy-tag">After</span>
    </div>
    <div class="hy-scenes" role="group" aria-label="Sample scene">
      {#each scenes as s,i}
        <button aria-pressed={i===index} aria-label={s.title} title={s.title} onclick={()=>index=i}>
          <img src={'/prototype/'+s.image+'.webp'} alt=""/><span class="hy-scene-name">{s.title}</span>
        </button>
      {/each}
    </div>
  </figure>
{/snippet}

{#snippet settings(r: Result)}
  <section class="hy-settings" aria-label="Conversion details">
    <h2>Carried over</h2>
    {#each r.same as item}
      <div><Check size={17}/>{item}</div>
    {:else}
      <p>No exact matches among the settings checked.</p>
    {/each}
    {#if r.changed.length}
      <h2>Adjusted</h2>
      {#each r.changed as item}
        <div><SlidersHorizontal size={16}/>{item}<small>Check the result on a familiar photo.</small></div>
      {/each}
    {/if}
    <h2>Didn’t carry over</h2>
    {#each r.missing as item}
      <div><CircleMinus size={17}/>{item}<small>{tip(item,r.nikon)}</small></div>
    {:else}
      <p>Nothing missing among the settings checked.</p>
    {/each}
  </section>
{/snippet}

{#snippet intake()}
  <div class="hy-head">
    <div>
      <h1>Your Lightroom look on your Zf</h1>
      <p>Convert a Lightroom preset to a Nikon Picture Control, or go the other way.</p>
    </div>
    <span><LockKeyhole size={15}/>Files stay on this device</span>
  </div>
  <section class="hy-files" aria-label="Preset converter" aria-busy={busy}>
    {#if pending}
      <form onsubmit={e=>{e.preventDefault();if(valid&&!busy)finish()}}>
        <div class="hy-source">
          <FileSliders size={24}/><div><b>{pending.filename}</b><small>{pending.nikon?'Lightroom preset':'Nikon Picture Control'}</small></div>
          <ArrowRight size={19}/>
          <div><b>{pending.nikon?'Nikon Zf':'Lightroom'}</b><small>{pending.nikon?'Picture Control (.np3)':'Adobe preset (.xmp)'}</small></div>
          <button type="button" aria-label="Remove file" title="Remove file" onclick={reset} disabled={busy}><X size={18}/></button>
        </div>
        <div class="hy-options">
          <label for="hy-name">Download as</label>
          <div class="hy-input"><input id="hy-name" bind:value={filename} maxlength="100" required aria-invalid={!valid} autocomplete="off" spellcheck="false" /><span>.{pending.target}</span></div>
          <button class="primary" disabled={busy||!valid}>{busy?'Converting…':'Convert to '+pending.target.toUpperCase()}<ArrowRight size={18}/></button>
        </div>
        {#if !valid}<p class="hy-alert" role="alert">Enter a file name without slashes or special characters.</p>{/if}
      </form>
    {:else}
      <div class="hy-pick">
        <button class="primary" bind:this={picker} disabled={busy} onclick={choose}><FolderOpen size={19}/>{busy?'Reading…':'Choose preset'}</button>
        <div><b><span>Drop an </span>XMP or NP3<span> file here</span></b><small>Recipe detects the direction automatically.</small></div>
      </div>
      <div class="hy-demos">
        <span>Try a sample</span>
        <button disabled={busy} onclick={()=>sample('xmp')}>Lightroom <ArrowRight size={15}/> Nikon Zf</button>
        <button disabled={busy} onclick={()=>sample('np3')}>Nikon Zf <ArrowRight size={15}/> Lightroom</button>
      </div>
    {/if}
    {#if error}<p class="hy-alert" role="alert">{error}</p>{/if}
  </section>
{/snippet}

<main class="hy-convert" class:spread={photographic&&!result}>
  {#if result}
    <button class="hy-back" onclick={reset}><ArrowLeft size={16}/>Convert another</button>
    <h1 bind:this={title} tabindex="-1">{result.name}</h1>
    <p class="hy-sub">{result.filename} <ArrowRight size={16}/> {result.nikon?'Nikon Zf':'Lightroom'} (.{result.nikon?'np3':'xmp'})</p>
    <div class="hy-report">
      <div>
        {@render settings(result)}
        <a class="primary" href={result.url} download={result.download}><Download size={17}/>Download {result.download}</a>
        <p class="hy-quiet">We compared common nonzero settings in both files. Colors may still look different.</p>
      </div>
      <Guide nikon={result.nikon} name={result.name}/>
    </div>
  {:else}
    {#if photographic}
      <div class="hy-spread">
        {@render comparison()}
        <div class="hy-intake">{@render intake()}</div>
      </div>
    {:else}
      {@render intake()}
      {@render comparison()}
    {/if}
  {/if}
</main>
