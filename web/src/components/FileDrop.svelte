<script lang="ts">
  import { ArrowRight, FolderOpen, LockKeyhole } from "@lucide/svelte";
  import type { Input } from "../lib/conversion";
  import Button from "./Button.svelte";

  let {busy, choose, reject}:{busy:boolean; choose:(input:Input)=>void; reject:()=>void}=$props();
  let picker:HTMLInputElement;
  let dragging = $state(false);
  function receive(files:FileList | null) {
    if (busy || !files?.length) return;
    if (files.length === 1) choose(files[0]);
    else reject();
  }
</script>
<svelte:window
  ondragover={event=>{event.preventDefault(); dragging=!busy;}}
  ondragleave={event=>{if(!event.relatedTarget) dragging=false;}}
  ondrop={event=>{event.preventDefault(); dragging=false; receive(event.dataTransfer?.files ?? null);}}/>
<div class:dragging>
  <input hidden type="file" accept=".xmp,.np3" bind:this={picker} onchange={()=>{receive(picker.files); picker.value="";}}/>
  <div class="picker">
    <Button disabled={busy} onclick={()=>picker.click()}><FolderOpen size={19}/>{busy?"Reading…":"Choose preset"}</Button>
    <div><b><span>Drop an&nbsp;</span>XMP or NP3<span>&nbsp;file here</span></b>
      <p>Recipe detects the direction automatically.</p>
    </div>
  </div>
  <p class="privacy"><LockKeyhole size={15}/>Files stay on this device</p>
  <div class="samples">
    <p>Try a sample</p>
    <button type="button" disabled={busy} onclick={()=>choose("xmp")}>Lightroom <ArrowRight size={15}/> Nikon Zf</button>
    <button type="button" disabled={busy} onclick={()=>choose("np3")}>Nikon Zf <ArrowRight size={15}/> Lightroom</button>
  </div>
</div>
<style>
  .dragging { outline:2px dashed var(--color-ink); outline-offset:8px }
  .picker { display:grid; gap:15px; margin-top:30px }
  b { font-weight:640 }
  p { color:var(--color-muted); font-size:.875rem }
  .picker p { margin-top:3px }
  .privacy, .samples button { display:flex; align-items:center; gap:7px }
  .privacy { margin-top:7px }
  .samples { margin-top:30px; border-top:1px solid var(--color-rule); padding-top:18px; display:grid; grid-template-columns:auto auto; align-items:center; justify-content:space-between; gap:3px 8px }
  .samples p { grid-column:1/-1 }
  .samples button { min-height:44px; font-size:.9375rem; font-weight:640 }
  .samples button:hover { text-decoration:underline; text-underline-offset:4px }
  @media(max-width:1050px) {
    .samples button { gap:4px; font-size:.875rem }
  }
  @media(max-width:920px) {
    .picker { display:flex; align-items:center; margin-top:18px }
    .picker :global(button) { flex:1 }
    .samples { margin-top:16px; padding-top:12px; grid-template-columns:auto auto auto }
    .samples p { grid-column:auto }
  }
  @media(max-width:540px) {
    .picker p, b span { display:none }
    b { font-size:.875rem; font-weight:450; color:var(--color-muted) }
    .samples { grid-template-columns:auto auto }
    .samples p { grid-column:1/-1 }
    .privacy { margin-top:11px }
  }
  @media(max-width:375px) {
    .samples button { font-size:.8125rem; gap:3px }
  }
</style>
