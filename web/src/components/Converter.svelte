<script lang="ts">
  import { ArrowLeft, ArrowRight, Download, X } from "@lucide/svelte";
  import { onDestroy, tick } from "svelte";
  import { convert, type Input, inspect, type State, validate, validName } from "../lib/conversion";
  import type { Engine } from "../lib/engine";
  import Button from "./Button.svelte";
  import Comparison, { type Scene } from "./Comparison.svelte";
  import FileDrop from "./FileDrop.svelte";
  import Filename from "./Filename.svelte";
  import Install from "./Install.svelte";
  import MakerCredit from "./MakerCredit.svelte";
  import Notice from "./Notice.svelte";
  import RecipeCard from "./RecipeCard.svelte";
  import SettingList from "./SettingList.svelte";

  let {scenes}:{scenes:Scene[]}=$props();
  let flow=$state.raw<State>({step:"pick"});
  let name=$state("");
  let url=$state("");
  let engine:Engine;
  let title=$state<HTMLHeadingElement>();

  function dispose() {
    if (url) URL.revokeObjectURL(url);
    url="";
  }
  onDestroy(dispose);

  async function reset(error?:string) {
    dispose();
    flow={step:"pick",error};
    await tick();
    title?.focus();
  }

  async function choose(input:Input) {
    if (flow.step!=="pick") return;
    flow={step:"reading"};
    try {
      validate(input);
      try {
        engine ??= await (await import("../lib/engine")).start();
      } catch {
        throw Error("The converter couldn’t start. Check your connection and try again.");
      }
      const preset=await inspect(input,engine);
      name=preset.stem;
      flow={step:"ready",preset};
      await tick();
      title?.focus();
    } catch (error) {
      await reset(error instanceof Error && !(error instanceof DOMException) ? error.message :
        "Recipe couldn’t read that preset. Try a Lightroom preset or a Flexible Color NP3 exported from NX Studio.");
    }
  }

  async function finish(event:SubmitEvent) {
    event.preventDefault();
    if (flow.step!=="ready" || !validName(name)) return;
    const {preset}=flow;
    flow={step:"converting",preset};
    try {
      const result=await convert(preset,name,engine);
      url=URL.createObjectURL(result.blob);
      flow={step:"done",result};
      await tick();
      title?.focus();
    } catch {
      await reset("This preset couldn’t be converted. Export a fresh copy or try a sample.");
    }
  }
</script>

{#if flow.step==="done"}
  {@const result=flow.result}
  {@const nikon=result.target==="np3"}
  <section class="result">
    <button type="button" class="flex gap-2 items-center min-h-11 mb-3 hover:underline" onclick={()=>reset()}><ArrowLeft size={16}/>Convert another</button>
    <h1 tabindex="-1" bind:this={title}>{result.name}</h1>
    <p class="lead">{result.file} → {nikon?"Nikon Picture Control (.np3)":"Lightroom (.xmp)"}</p>
    <div class="report">
      <div>
        {#if result.card}
          <RecipeCard card={result.card}/>
          {#if result.missing.length}<SettingList items={result.missing} kind="missing" {nikon}/>{/if}
          <p class="my-5 text-sm text-muted">This is a close match, not an exact one. We tuned it with Nikon Z f photos, so other cameras may look a little different.</p>
        {:else if result.table}
          <p class="my-5">Recipe matched the whole look, so it should look close to the original on your RAW photos.</p>
          <ul class="my-5 list-disc pl-5 text-sm text-muted">
            <li>The colors are in a table inside the preset. You can still edit on top, but Lightroom’s sliders won’t show the look’s own settings.</li>
            <li>It also turns on lens corrections and noise reduction.</li>
            <li>Keep your .np3 file. This preset can’t be converted back.</li>
          </ul>
        {:else}
          {#if result.notice}<Notice message={result.notice}/>{/if}
          <SettingList items={result.same} kind="same" {nikon}/>
          {#if result.adjusted.length}<SettingList items={result.adjusted} kind="adjusted" {nikon}/>{/if}
          <SettingList items={result.missing} kind="missing" {nikon}/>
          <p class="my-5 text-sm text-muted">We compared common nonzero settings. Even matching values can look different in a photo.</p>
        {/if}
        <a class="action w-full" href={url} download={result.download}><Download size={18}/><span>Download {result.download}</span></a>
      </div>
      <Install {nikon}/>
    </div>
    <div class="mt-7 border-t border-rule pt-5"><MakerCredit/></div>
  </section>
{:else}
  <div class="spread">
    <Comparison {scenes}/>
    <section aria-label="Preset converter" aria-busy={flow.step==="reading" || flow.step==="converting"}>
      <h1 tabindex="-1" bind:this={title}>Your Lightroom look on your Nikon</h1>
      <p class="lead">Convert presets both ways between Lightroom and <a class="link" href="/camera-support/">Nikon cameras with Flexible Color</a>.</p>
      {#if flow.step==="pick" || flow.step==="reading"}
        <FileDrop busy={flow.step==="reading"} {choose} reject={()=>reset("Choose one preset at a time.")}/>
        {#if flow.step==="pick" && flow.error}<Notice message={flow.error}/>{/if}
      {:else}
        {@const preset=flow.preset}
        {@const busy=flow.step==="converting"}
        <form onsubmit={finish}>
          <div class="direction" role="status">
            <div>{preset.file}<small>{preset.source==="xmp"?"Lightroom preset":"Nikon Picture Control"}</small></div>
            <ArrowRight size={19}/>
            <div>{preset.target==="xmp"?"Lightroom":"Nikon"}<small>{preset.target==="xmp"?"Adobe preset (.xmp)":"Picture Control (.np3)"}</small></div>
            <button type="button" aria-label="Remove file" disabled={busy} onclick={()=>reset()}><X size={18}/></button>
          </div>
          <Filename bind:name target={preset.target}/>
          <Button type="submit" disabled={busy||!validName(name)}>{busy?(preset.target==="np3"?"Matching colors…":"Converting…"):"Convert to "+preset.target.toUpperCase()}<ArrowRight size={18}/></Button>
          {#if !validName(name)}<Notice message="Enter a short file name without special characters or a trailing space or period."/>{/if}
        </form>
      {/if}
    </section>
  </div>
{/if}
<style>
  .spread, .report { display:grid; grid-template-columns:minmax(0,1fr) clamp(356px,28vw,410px); gap:var(--gap); align-items:center }
  .spread section { padding-bottom:42px; min-width:0 }
  .lead { max-width:38ch }
  h1:focus { outline:none }
  form { display:grid; margin-top:20px }
  .direction { display:grid; grid-template-columns:1fr auto 1fr auto; align-items:center; gap:10px; padding:18px 0; border-block:1px solid var(--color-rule); font-weight:650; font-size:.95rem; overflow-wrap:anywhere }
  .direction button { padding:10px }
  small { display:block; font-size:.81rem; color:var(--color-muted); font-weight:450 }
  .result { max-width:1020px; margin:0 auto 3rem; overflow-wrap:anywhere }
  .report { align-items:start; grid-template-columns:minmax(0,1fr) minmax(0,1fr) }
  .report :global(aside) { margin-top:1.6rem }
  @media(min-width:921px) {
    .spread h1 { font-size:clamp(2.3rem,3.1vw,2.8125rem) }
  }
  @media(min-width:921px) and (max-width:1050px) {
    .spread { grid-template-columns:minmax(0,1fr) 330px; gap:32px }
  }
  @media(max-width:920px) {
    .spread { grid-template-columns:100%; gap:20px }
    .spread section { padding:0; width:100%; max-width:570px; margin:auto }
    .lead { max-width:none }
  }
  @media(max-width:740px) {
    .report { grid-template-columns:100%; gap:0 }
  }
</style>
