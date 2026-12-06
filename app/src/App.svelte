<script>
  import { onMount } from "svelte";
  import Sidebar from "./lib/Sidebar.svelte";
  import Wall from "./lib/Wall.svelte";
  import DevicePanel from "./lib/DevicePanel.svelte";
  import { detect, chosenSkin, saveSkin } from "./lib/platform.js";
  import { simulate } from "./lib/state.svelte.js";

  let platform = $state({ os: "linux", default_skin: "control", hostname: "" });
  let skin = $state("control");
  let view = $state("wall");

  // The skin lives on <html> so body background and scrollbars follow it too.
  $effect(() => {
    document.documentElement.dataset.skin = skin;
  });

  onMount(() => {
    detect().then((p) => {
      platform = p;
      skin = chosenSkin(p.default_skin);
    });
    const timer = simulate();
    return () => clearInterval(timer);
  });

  function pickSkin(id) {
    skin = id;
    saveSkin(id, platform.default_skin);
  }
</script>

<div class="shell">
  <Sidebar bind:view {skin} onSkin={pickSkin} />
  {#if view === "wall"}
    <Wall />
  {:else}
    <DevicePanel hostname={platform.hostname} />
  {/if}
</div>

<style>
  .shell { display: flex; height: 100vh; overflow: hidden; }
</style>
