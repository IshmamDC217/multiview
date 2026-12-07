<script>
  import { fly } from "svelte/transition";
  import { cubicOut } from "svelte/easing";
  import MockScreen from "./MockScreen.svelte";
  import LivePicture from "./LivePicture.svelte";
  import { previewUrl } from "./preview.svelte.js";
  import { onMount } from "svelte";
  import { checks, runChecks } from "./checks.svelte.js";
  import { sender, setSharing, poll, headline, isOn } from "./sender.svelte.js";

  let { hostname } = $props();
  let on = $derived(isOn(sender.state));
  let live = $derived(sender.state === "live");
  let detail = $derived(
    sender.external ? "Started at login. Turning it off lasts until the next login."
      : sender.state === "live" ? sender.url
      : sender.state === "stopped" ? "Turn on to put this screen on the wall"
      : sender.message || "",
  );

  let passing = $derived(checks.list.filter((c) => c.status === "PASS" || c.status === "WARN").length);
  onMount(() => {
    if (!checks.list.length) runChecks("sender");
    return poll();
  });

  function toggle() {
    if (!sender.busy) setSharing(!on);
  }
</script>

<section in:fly={{ y: 12, duration: 300, easing: cubicOut }}>
  <header>
    <span class="label">This device · {hostname}</span>
    <h1>{sender.name || hostname}</h1>
    <div class="roles"><span class="role on">Sender</span><span class="role">Viewer</span><span class="role">Hub</span></div>
  </header>

  <div class="layout">
    <div class="preview-wrap">
      <div class="preview" class:paused={!live}>
        <MockScreen kind="code" />
        <!-- What the hub actually receives from this device, not a local capture. -->
        <LivePicture src={live ? previewUrl(sender.url, 960) : null} alt="This device as the hub sees it" />
        <span class="badge"><span class="dot" class:live></span>{live ? "On the wall" : headline(sender.state)}</span>
      </div>
    </div>

    <div class="side">
      <button class="card share" class:on class:error={sender.state === "error"} class:external={sender.external} aria-pressed={on} disabled={sender.busy} onclick={toggle}>
        <span class="text">
          <strong>{headline(sender.state)}</strong>
          <span class="detail">{detail}</span>
        </span>
        <span class="switch"><span class="knob"></span></span>
      </button>

      <div class="numbers">
        <div class="card"><strong>30</strong><span>fps</span></div>
        <div class="card"><strong>3.0</strong><span>Mbps</span></div>
        <div class="card"><strong>{sender.encoder?.startsWith("libx264") ? "CPU" : sender.encoder ? "GPU" : "--"}</strong><span>{sender.encoder?.replace("h264_", "") ?? "encoder"}</span></div>
        <div class="card"><strong title={sender.recipe ?? ""}>{sender.recipe ? sender.recipe.split("-").at(-1) : "--"}</strong><span>capture</span></div>
      </div>

      <div class="card checks">
        <div class="checks-head">
          <span class="label">Setup checks</span>
          {#if checks.running}
            <span class="pass running">checking…</span>
          {:else}
            <button class="rerun" onclick={() => runChecks()} title="Last run {checks.ran}">{passing}/{checks.list.length} passing · run again</button>
          {/if}
        </div>
        <ul>
          {#each checks.list as c (c.id)}
            <li class={c.status.toLowerCase()} title={c.fix || c.detail}>
              {#if c.status === "PASS"}
                <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="var(--live)" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round" aria-label="pass" role="img"><path d="M5 12.5l4.5 4.5L19 7.5"></path></svg>
              {:else if c.status === "WARN"}
                <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="var(--warn)" stroke-width="2.4" stroke-linecap="round" aria-label="warning" role="img"><path d="M12 7v6M12 17v.5"></path></svg>
              {:else if c.status === "FAIL"}
                <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="#ff5c5c" stroke-width="2.4" stroke-linecap="round" aria-label="fail" role="img"><path d="M7 7l10 10M17 7L7 17"></path></svg>
              {:else}
                <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="var(--muted)" stroke-width="2.4" stroke-linecap="round" aria-label="skipped" role="img"><path d="M6 12h12"></path></svg>
              {/if}
              <code>{c.id}</code><span class="title">{c.title}</span>
            </li>
          {:else}
            {#each { length: 5 } as _}<li class="ghost"><span></span></li>{/each}
          {/each}
        </ul>
        <p class="next">Sender, hub and viewer checks join this list as they move to Rust.</p>
      </div>
    </div>
  </div>
</section>

<style>
  section { flex: 1; min-width: 0; padding: 28px 36px 32px; display: flex; flex-direction: column; gap: 22px; overflow-y: auto; }
  header { display: flex; flex-direction: column; gap: 4px; }
  h1 { margin: 0; font-size: 34px; font-weight: var(--title-weight); }
  .roles { display: flex; gap: 6px; margin-top: 8px; }
  .role { padding: 5px 11px; border-radius: var(--r-pill); font-size: 12px; border: 1px solid var(--border); color: var(--muted); }
  .role.on { background: var(--accent-soft); color: var(--text); border-color: transparent; }
  .layout { display: flex; flex-wrap: wrap; gap: 22px; align-items: flex-start; }
  .preview-wrap { flex: 3 1 420px; min-width: 0; }
  .preview { position: relative; aspect-ratio: 16 / 9; border-radius: var(--r-lg); overflow: hidden; box-shadow: var(--shadow), 0 0 0 1px var(--border); transition: filter 0.4s ease, opacity 0.4s ease; }
  .preview.paused { filter: grayscale(1) brightness(0.5); }
  .badge { position: absolute; left: 12px; top: 12px; display: flex; align-items: center; gap: 7px; padding: 6px 12px; border-radius: var(--r-pill); font-size: 13px; background: rgba(7, 10, 18, 0.62); backdrop-filter: blur(10px); color: #e8ecf5; }
  .side { flex: 2 1 320px; display: flex; flex-direction: column; gap: 14px; }

  .share { display: flex; align-items: center; justify-content: space-between; gap: 12px; padding: 16px 18px; text-align: left; }
  .share .text { display: flex; flex-direction: column; gap: 3px; }
  .share strong { font-size: 16px; font-weight: 500; }
  .share .text span { font-size: 13px; color: var(--muted); }
  .share .detail { font-family: var(--mono); word-break: break-all; }
  .share:disabled { cursor: progress; opacity: 0.8; }
  .share.error .detail { color: #ff8a8a; font-family: var(--font); }
  .share.external .detail { font-family: var(--font); }
  .switch { width: 50px; height: 30px; flex: none; border-radius: 999px; padding: 3px; background: var(--panel-strong); box-shadow: inset 0 0 0 1px var(--border); display: flex; transition: background 0.25s ease; }
  .knob { box-shadow: 0 1px 3px rgba(0, 0, 0, 0.3); }
  .share:not(.on) .knob { background: var(--muted); }
  .knob { width: 24px; height: 24px; border-radius: 50%; background: #fff; transition: transform 0.25s cubic-bezier(0.3, 1.4, 0.5, 1); }
  .share.on .switch { background: var(--accent); }
  .share.on .knob { transform: translateX(20px); }

  .numbers { display: grid; grid-template-columns: repeat(4, minmax(0, 1fr)); gap: 8px; }
  .numbers .card { padding: 12px 8px; text-align: center; display: flex; flex-direction: column; gap: 2px; }
  .numbers strong { font-size: 19px; font-weight: 400; }
  .numbers span { font-size: 11px; color: var(--muted); }

  .checks { padding: 14px 16px; }
  .checks-head { display: flex; justify-content: space-between; margin-bottom: 8px; }
  .pass { font-size: 12px; color: var(--live); font-weight: 600; }
  ul { list-style: none; margin: 0; padding: 0; display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 6px 14px; }
  li { display: flex; align-items: center; gap: 8px; font-size: 13px; }
  code { font-family: var(--mono); font-size: 11px; color: var(--muted); width: 22px; flex: none; }
  .title { white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  li.fail .title { color: #ff8a8a; }
  li.ghost span { display: block; height: 14px; width: 80%; border-radius: 4px; background: var(--panel-strong); animation: pulse 1.2s ease-in-out infinite alternate; }
  .running { color: var(--muted); animation: pulse 0.9s ease-in-out infinite alternate; }
  .rerun { border: 0; background: none; padding: 0; font-size: 12px; font-weight: 600; color: var(--live); }
  .rerun:hover { text-decoration: underline; }
  .next { margin: 10px 0 0; font-size: 12px; color: var(--muted); }
  @keyframes pulse { from { opacity: 0.45; } to { opacity: 1; } }

  :global([data-skin="control"]) h1 { letter-spacing: 2px; text-transform: uppercase; font-weight: 600; }
  :global([data-skin="control"]) .role, :global([data-skin="control"]) .badge { border-radius: 0; font-family: var(--mono); letter-spacing: 1px; text-transform: uppercase; }
  :global([data-skin="control"]) .switch, :global([data-skin="control"]) .knob { border-radius: 0; }
  :global([data-skin="control"]) .numbers strong { font-family: var(--mono); }
  :global([data-skin="daylight"]) h1 { font-size: 40px; letter-spacing: -1.2px; }
  :global([data-skin="daylight"]) .share.on { background: var(--accent); color: #fff; }
  :global([data-skin="daylight"]) .share.on .text span { color: rgba(255, 255, 255, 0.85); }
  :global([data-skin="daylight"]) .share.on .switch { background: rgba(255, 255, 255, 0.3); }
  :global([data-skin="daylight"]) .badge { background: #fff; color: #10131a; font-weight: 600; }
  :global([data-skin="daylight"]) .numbers .card { background: #f2f4f7; box-shadow: none; }
  :global([data-skin="daylight"]) .numbers strong { font-weight: 700; }
</style>
