<script>
  import MockScreen from "./MockScreen.svelte";
  import LivePicture from "./LivePicture.svelte";
  let { device, focused = false, big = false, src = null } = $props();
</script>

<div class="tile" class:focused class:big>
  <div class="screen"><MockScreen kind={device.screen} /><LivePicture {src} alt="{device.id} screen" /></div>
  <div class="umd">
    <span class="tally"></span>
    <span class="name">{device.id}</span>
    <span class="meta">{device.os}</span>
    <span class="rate">{device.fps.toFixed(1)} · {device.encoder}</span>
  </div>
</div>

<style>
  .tile { position: relative; display: flex; flex-direction: column; min-width: 0; min-height: 0; overflow: hidden; border-radius: var(--r-md); background: #000; }
  .screen { position: relative; flex: 1; }
  .focused { outline: 2px solid var(--accent); outline-offset: -2px; }

  /* Default (glass + daylight): a floating pill over the picture. */
  .umd { position: absolute; left: 12px; bottom: 12px; display: flex; align-items: center; gap: 8px; padding: 6px 12px; border-radius: var(--r-pill); font-size: 13px; background: rgba(7, 10, 18, 0.62); backdrop-filter: blur(10px); color: #e8ecf5; }
  .tally { width: 7px; height: 7px; border-radius: 50%; background: var(--live); box-shadow: var(--glow); }
  .meta { color: #a9b0c2; }
  .rate { display: none; }
  .big .umd { font-size: 15px; padding: 8px 14px; }

  :global([data-skin="daylight"]) .umd { background: #fff; color: #10131a; font-weight: 600; box-shadow: 0 4px 14px rgba(16, 19, 26, 0.12); }
  :global([data-skin="daylight"]) .meta { color: #5a6172; font-weight: 500; }
  :global([data-skin="daylight"]) .tile { border-radius: var(--r-md); }

  /* Control room: a broadcast under-monitor strip with a tally block. */
  :global([data-skin="control"]) .umd { position: static; height: 28px; padding: 0; gap: 0; border-radius: 0; background: #000; backdrop-filter: none; font-family: var(--mono); font-size: 12px; letter-spacing: 1.5px; text-transform: uppercase; }
  :global([data-skin="control"]) .tally { width: 8px; height: 100%; border-radius: 0; box-shadow: none; }
  :global([data-skin="control"]) .name { padding: 0 10px; flex: 1; }
  :global([data-skin="control"]) .meta { display: none; }
  :global([data-skin="control"]) .rate { display: block; padding: 0 10px; color: var(--muted); }
  :global([data-skin="control"]) .focused { outline-color: var(--live); }
</style>
