<script>
  import { devices, hub, viewers } from "./state.svelte.js";
  import { SKINS } from "./platform.js";
  import { local, setHub, inApp } from "./hub.svelte.js";

  let { view = $bindable(), skin, onSkin } = $props();
</script>

<aside>
  <div class="brand">
    <svg width="26" height="26" viewBox="0 0 26 26" aria-hidden="true">
      <rect x="1" y="1" width="11" height="11" rx="3" fill="var(--accent)"></rect>
      <rect x="14" y="1" width="11" height="11" rx="3" fill="currentColor" opacity="0.35"></rect>
      <rect x="1" y="14" width="11" height="11" rx="3" fill="currentColor" opacity="0.35"></rect>
      <rect x="14" y="14" width="11" height="11" rx="3" fill="currentColor" opacity="0.6"></rect>
    </svg>
    <span>multiview</span>
  </div>

  <div class="card hub">
    <div class="row">
      <span class="label">Hub</span>
      {#if hub.live}<span class="live"><span class="dot live"></span>Live</span>{/if}
    </div>
    {#if inApp()}
      <strong>{local.state === "live" ? "Running on this device" : local.state === "starting" ? "Starting…" : local.state === "error" ? "Couldn't start" : "Not running here"}</strong>
      {#if local.state === "live"}
        <span class="addr">rtsp://{hub.address}/wall</span>
        {#if local.external}<span class="addr note">Started at login. Stopping it lasts until the next login.</span>{/if}
      {:else if local.state === "error"}
        <span class="addr err">{local.message}</span>
      {:else}
        <span class="addr">Run the hub here, or point this device at another one.</span>
      {/if}
      <button class="btn" class:primary={local.state !== "live"} disabled={local.busy || local.state === "starting"} onclick={() => setHub(local.state !== "live")}>
        {local.state === "live" ? "Stop hub" : "Start hub here"}
      </button>
    {:else}
      <strong>{hub.name}</strong>
      <span class="addr">rtsp://{hub.address}</span>
    {/if}
  </div>

  <nav class="segmented" aria-label="View">
    <button class:on={view === "wall"} aria-pressed={view === "wall"} onclick={() => (view = "wall")}>The wall</button>
    <button class:on={view === "device"} aria-pressed={view === "device"} onclick={() => (view = "device")}>This device</button>
  </nav>

  <div class="group">
    <div class="row head"><span class="label">Devices</span><span class="label">{devices.filter((d) => d.live).length} live</span></div>
    {#each devices as d (d.id)}
      <div class="device" class:off={!d.live}>
        <span class="dot" class:live={d.live}></span>
        <div class="text">
          <span class="name">{d.id}</span>
          <span class="meta">{d.live ? [d.os, `${d.fps} fps`, d.encoder].filter(Boolean).join(" · ") : "reconnecting…"}</span>
        </div>
      </div>
    {/each}
  </div>

  {#if viewers.length}
  <div class="group">
    <div class="row head"><span class="label">Viewers</span></div>
    {#each viewers as v (v.id)}
      <div class="device" class:off={!v.on}>
        <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" aria-hidden="true"><rect x="2" y="4" width="20" height="13" rx="2"></rect><path d="M8 21h8M12 17v4"></path></svg>
        <div class="text"><span class="name">{v.name}</span><span class="meta">{v.via}</span></div>
      </div>
    {/each}
  </div>
  {/if}

  <div class="skins">
    <span class="label">Look</span>
    <div class="segmented" role="group" aria-label="Look">
      {#each SKINS as s}
        <button class:on={skin === s.id} aria-pressed={skin === s.id} title="{s.name} (default on {s.os})" onclick={() => onSkin(s.id)}>{s.name}</button>
      {/each}
    </div>
  </div>
</aside>

<style>
  aside { width: 300px; flex: none; padding: 28px 22px; display: flex; flex-direction: column; gap: 22px; border-right: 1px solid var(--border); overflow-y: auto; }
  .brand { display: flex; align-items: center; gap: 10px; font-size: 20px; font-weight: 500; }
  .hub { padding: 16px; display: flex; flex-direction: column; gap: 6px; }
  .hub strong { font-size: 17px; font-weight: 500; }
  .addr { font-size: 13px; color: var(--muted); font-family: var(--mono); word-break: break-all; }
  .addr.err { color: #ff8a8a; font-family: var(--font); }
  .addr.note { font-family: var(--font); }
  .hub .btn { margin-top: 8px; padding: 9px 14px; }
  .hub .btn:disabled { opacity: 0.6; cursor: progress; }
  .row { display: flex; justify-content: space-between; align-items: center; }
  .live { display: flex; align-items: center; gap: 6px; font-size: 12px; color: var(--live); }
  nav button { flex: 1; }
  .group { display: flex; flex-direction: column; gap: 2px; }
  .head { padding: 0 8px 8px; }
  .device { display: flex; align-items: center; gap: 12px; padding: 9px 8px; border-radius: var(--r-sm); transition: opacity 0.3s ease, background 0.2s ease; }
  .device:hover { background: var(--panel); }
  .device.off { opacity: 0.55; }
  .text { display: flex; flex-direction: column; min-width: 0; }
  .name { font-size: 15px; font-weight: 500; }
  .meta { font-size: 12px; color: var(--muted); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .skins { margin-top: auto; display: flex; flex-direction: column; gap: 8px; }
  .skins button { flex: 1; padding: 8px 6px; font-size: 12px; }

  :global([data-skin="control"]) .brand span { font-weight: 600; letter-spacing: 3px; text-transform: uppercase; font-size: 16px; }
  :global([data-skin="control"]) .name { font-family: var(--mono); font-size: 13px; letter-spacing: 1px; text-transform: uppercase; }
  :global([data-skin="control"]) .brand rect { rx: 0; }
  :global([data-skin="daylight"]) aside { border-right: 0; }
  :global([data-skin="daylight"]) .brand span { font-weight: 700; letter-spacing: -0.3px; }
  :global([data-skin="daylight"]) .device { background: #fff; border-radius: var(--r-md); padding: 12px; margin-bottom: 6px; }
</style>
