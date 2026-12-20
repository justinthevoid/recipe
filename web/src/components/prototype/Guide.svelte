<script lang="ts">
  let {nikon, name = 'your preset'}: {nikon:boolean; name?:string} = $props();
  const apps = ['Lightroom', 'Classic', 'Camera Raw'];
  let current = $state(0);
  let tabs = $state<HTMLButtonElement[]>([]);
</script>

<section class="guide">
  <h2>{nikon ? 'Install on your Nikon Zf' : 'Import into Adobe'}</h2>
  {#if nikon}
    <ol>
      <li>On the primary memory card, open <strong>NIKON/CUSTOMPC</strong>. Create these folders if needed.</li>
      <li>Copy the downloaded .np3 there. Put the card back in the camera.</li>
      <li>In the photo shooting menu, choose <strong>Manage Picture Control → Load/save → Copy to camera</strong>.</li>
      <li>Choose {name}, then a free slot. Select it in <strong>Set Picture Control</strong>.</li>
    </ol>
  {:else}
    <div role="tablist" aria-label="Adobe app">
      {#each apps as app, i}
        <button role="tab" aria-selected={i===current} tabindex={i===current?0:-1}
          id={'app'+i} aria-controls="steps" bind:this={tabs[i]}
          onclick={() => current=i} onkeydown={e=>{
            if(!['ArrowLeft','ArrowRight','Home','End'].includes(e.key)) return;
            e.preventDefault();
            current = e.key==='Home'?0:e.key==='End'?2:(i+(e.key==='ArrowRight'?1:2))%3;
            tabs[current].focus();
          }}>{app}</button>
      {/each}
    </div>
    <div role="tabpanel" tabindex="0" id="steps" aria-labelledby={'app'+current}><ol>
      {#if current===0}
        <li>Open Lightroom on your computer.</li>
        <li>Choose <strong>File → Import Profiles &amp; Presets</strong>. Select the .xmp file and import it.</li>
        <li>Open a photo, then <strong>Edit → Presets → Yours</strong>. Look for {name}.</li>
      {:else if current===1}
        <li>In Lightroom Classic, open a photo in <strong>Develop</strong>.</li>
        <li>Next to Presets, choose <strong>+ → Import Presets</strong>.</li>
        <li>Select the .xmp and click Import. Find {name} in the Presets panel.</li>
      {:else}
        <li>Compress the .xmp into a ZIP file, then open a photo in Camera Raw.</li>
        <li>Right-click inside Presets and choose <strong>Import Profiles and Presets</strong>.</li>
        <li>Open the ZIP. Look for {name} in Presets.</li>
      {/if}
    </ol></div>
  {/if}
  <details><summary>Preset missing?</summary>
    {#if nikon}Check that your card is in the primary slot, the file is unzipped and your firmware supports this Picture Control. This beta file may not load on every camera.
    {:else}Import a preset, not a photo sidecar. Check User Presets and make sure the group is visible in Manage Presets.{/if}
  </details>
</section>
