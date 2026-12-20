<script lang="ts">
  import Tabs from "./Tabs.svelte";

  let {nikon}:{nikon:boolean}=$props();
  const apps = [
    {label:"Lightroom", slug:"lightroom", steps:["Open Lightroom on your computer.","Choose File → Import Profiles & Presets and select the XMP.","Open a photo and choose Presets → Yours."]},
    {label:"Classic", slug:"lightroom-classic", steps:["Open a photo in Develop.","Click + next to Presets and choose Import Presets.","Select the XMP, click Import and check User Presets."]},
    {label:"Camera Raw", slug:"camera-raw", steps:["Compress the XMP into a ZIP. Open a raw photo in Photoshop.","In Camera Raw, right-click inside Presets and choose Import Profiles and Presets.","Select the ZIP and open it. Check User Presets."]}
  ];
</script>

<aside>
  {#if nikon}
    <h2>Install on your Nikon Zf</h2>
    <ol>
      <li>Check <a href="/camera-support/">camera and firmware support</a>. Recipe’s beta files haven’t been tested on a camera yet.</li>
      <li>Copy the NP3 to <strong>NIKON/CUSTOMPC</strong> on the primary card. Create the folders if needed. Eject the card and put it back in the camera.</li>
      <li>Open <strong>Photo shooting menu → Manage Picture Control → Load/save → Copy to camera</strong>.</li>
      <li>Choose the look and a free slot. Select it in <strong>Set Picture Control</strong>.</li>
    </ol>
    <a href="/guides/nikon-memory-card/">Memory card guide</a>
  {:else}
    <h2>Import into Adobe</h2>
    <Tabs labels={apps.map(app=>app.label)}>
      {#snippet panel(index)}
        <ol>
          {#each apps[index].steps as step (step)}<li>{step}</li>{/each}
        </ol>
        <a href={"/guides/"+apps[index].slug+"/"}>Full import guide</a>
      {/snippet}
    </Tabs>
  {/if}
  <a class="block mt-3" href="/guides/troubleshooting/">Preset missing?</a>
</aside>

<style>
  aside { border:1px solid #d7d5cd; background:white; padding:clamp(16px, 3vw, 32px); border-radius:5px }
  ol { margin:1.3rem 0; list-style:decimal; padding-left:1.35rem }
  li { padding-left:.35rem; margin-bottom:.85rem }
  li::marker { font-weight:700 }
  a { text-decoration:underline; text-underline-offset:3px }
</style>
