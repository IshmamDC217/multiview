<script>
  import { flip } from "svelte/animate";
  import { scale, fade } from "svelte/transition";
  import { cubicOut } from "svelte/easing";
  import Tile from "./Tile.svelte";
  import { devices, hub, viewers, log } from "./state.svelte.js";
  import { local, inApp } from "./hub.svelte.js";
  import { previewUrl } from "./preview.svelte.js";

  // Tiles show the hub's copy of each device's stream (local hub for now).
  const tileSrc = (id, big) => (local.state === "live" ? previewUrl(`rtsp://127.0.0.1:${local.rtsp_port}/${id}`, big ? 960 : 480) : null);

  let layout = $state("auto");
  const LAYOUTS = [["auto", "Auto"], ["2x2", "2×2"], ["3x3", "3×3"], ["focus", "Focus"]];

  let live = $derived(devices.filter((d) => d.live));
  let grid = $derived.by(() => {
    const n = Math.max(1, live.length);
    if (layout === "focus") return { cols: 3, rows: 3, slots: 6 };
    if (layout === "2x2") return { cols: 2, rows: Math.max(2, Math.ceil(n / 2)) };
    if (layout === "3x3") return { cols: 3, rows: Math.max(3, Math.ceil(n / 3)) };
    const cols = Math.ceil(Math.sqrt(n));
    return { cols, rows: Math.ceil(n / cols) };
  });
  // Focus: the lead tile covers 4 of the 9 cells, so 6 tiles fill it.
  let empty = $derived(Math.max(0, (layout === "focus" ? grid.slots : grid.cols * grid.rows) - live.length));
  let mbps = $derived(live.reduce((s, d) => s + d.mbps, 0).toFixed(1));
  let watching = $derived(inApp() ? local.watching : viewers.filter((v) => v.on).length);
</script>

<section class="wall-view">
  <header>
    <div>
      <h1>The wall</h1>
      <p>{live.length} {live.length === 1 ? "screen" : "screens"} · 1920×1080 · 30 fps · 0.4 s behind live</p>
    </div>
    <div class="actions">
      <div class="segmented" role="group" aria-label="Layout">
        {#each LAYOUTS as [id, name]}
          <button class:on={layout === id} aria-pressed={layout === id} onclick={() => (layout = id)}>{name}</button>
        {/each}
      </div>
      <button class="btn primary">Show on TV</button>
    </div>
  </header>

  <div class="frame">
    <div class="grid" class:focus={layout === "focus"} style="--cols:{grid.cols};--rows:{grid.rows}">
      {#each live as d, i (d.id)}
        <div
          class="cell"
          class:lead={layout === "focus" && i === 0}
          animate:flip={{ duration: 450, easing: cubicOut }}
          in:scale={{ start: 0.85, duration: 350, easing: cubicOut }}
          out:fade={{ duration: 200 }}
        >
          <Tile device={d} focused={i === 0} big={layout === "focus" && i === 0} src={tileSrc(d.id, layout === "focus" && i === 0)} />
        </div>
      {/each}
      {#each { length: empty } as _}
        <div class="slot"></div>
      {/each}
    </div>
    {#if !live.length}
      <div class="waiting" in:fade>
        <strong>{hub.live ? "Waiting for devices" : "No hub running on this device"}</strong>
        <span>{hub.live ? "Turn on sharing on any device and it appears here." : "Start the hub from the sidebar to see the wall."}</span>
      </div>
    {/if}
  </div>

  <div class="stats">
    <div class="card stat"><span class="label">Coming in</span><strong>{mbps} <small>Mbps</small></strong></div>
    <div class="card stat"><span class="label">Wall encoder</span><strong>{hub.encoder} <small>3.2 ms/frame</small></strong></div>
    <div class="card stat"><span class="label">Watching</span><strong>{watching} <small>{watching === 1 ? "screen" : "screens"}</small></strong></div>
    <div class="card stat log">
      <span class="label">Latest</span>
      {#each log.slice(0, 3) as e (e.t + e.text)}
        <div class="entry" in:fade={{ duration: 300 }}><span>{e.t}</span>{e.text}</div>
      {:else}
        <div class="entry">{hub.live ? `${live.length} on the wall · ${local.restarts} re-layouts` : "nothing yet"}</div>
      {/each}
    </div>
  </div>
</section>

<style>
  .wall-view { flex: 1; min-width: 0; padding: 28px 36px 32px; display: flex; flex-direction: column; gap: 22px; }
  header { display: flex; flex-wrap: wrap; align-items: flex-end; justify-content: space-between; gap: 16px; }
  h1 { margin: 0; font-size: 34px; font-weight: var(--title-weight); letter-spacing: -0.5px; }
  p { margin: 6px 0 0; font-size: 14px; color: var(--muted); }
  .actions { display: flex; flex-wrap: wrap; gap: 10px; align-items: center; }

  .frame { position: relative; aspect-ratio: 16 / 9; width: 100%; max-height: calc(100vh - 290px); margin: 0 auto; padding: 8px; border-radius: var(--r-lg); background: var(--panel); border: 1px solid var(--border); box-shadow: var(--shadow); }
  .grid { height: 100%; display: grid; gap: 8px; grid-template-columns: repeat(var(--cols), minmax(0, 1fr)); grid-template-rows: repeat(var(--rows), minmax(0, 1fr)); }
  .cell { display: flex; min-width: 0; min-height: 0; }
  .cell > :global(*) { flex: 1; }
  .grid.focus .lead { grid-column: span 2; grid-row: span 2; }
  .waiting { position: absolute; inset: 0; display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 6px; text-align: center; pointer-events: none; }
  .waiting strong { font-size: 20px; font-weight: 500; }
  .waiting span { font-size: 14px; color: var(--muted); }
  .slot { border-radius: var(--r-md); background: rgba(255, 255, 255, 0.02); border: 1px dashed var(--border); }

  .stats { display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)) minmax(0, 1.4fr); gap: 14px; }
  .stat { padding: 16px 18px; display: flex; flex-direction: column; gap: 6px; }
  .stat strong { font-size: 26px; font-weight: 300; }
  .stat small { font-size: 14px; color: var(--muted); }
  .entry { font-size: 13px; color: var(--text); }
  .entry span { color: var(--muted); margin-right: 8px; font-family: var(--mono); }

  :global([data-skin="control"]) h1 { font-size: 15px; letter-spacing: 2.4px; text-transform: uppercase; color: var(--muted); }
  :global([data-skin="control"]) .frame { padding: 4px; background: #000; }
  :global([data-skin="control"]) .grid { gap: 4px; }
  :global([data-skin="control"]) .stat strong { font-family: var(--mono); font-size: 22px; font-weight: 400; }
  :global([data-skin="daylight"]) h1 { font-size: 40px; letter-spacing: -1.2px; }
  :global([data-skin="daylight"]) .frame { padding: 10px; background: #fff; }
  :global([data-skin="daylight"]) .grid { gap: 10px; }
  :global([data-skin="daylight"]) .slot { background: #f7f8fa; border: 2px dashed #c9ceda; }
  :global([data-skin="daylight"]) .stat strong { font-weight: 700; }
</style>
