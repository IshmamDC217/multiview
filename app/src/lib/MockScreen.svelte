<script>
  // Stand-in screen art for the UI phase; replaced by the live WebRTC preview once the core is wired.
  let { kind = "code" } = $props();
</script>

<div class="screen {kind}" aria-hidden="true">
  {#if kind === "code"}
    <div class="lines">
      <i style="width:38%;background:#c792ea"></i><i style="width:62%;background:#82aaff;margin-left:6%"></i>
      <i style="width:48%;background:#c3e88d;margin-left:6%"></i><i style="width:70%;background:#3a4256;margin-left:12%"></i>
      <i style="width:30%;background:#f78c6c;margin-left:6%"></i><i style="width:55%;background:#3a4256"></i>
    </div>
  {:else if kind === "game"}
    <div class="sun"></div><div class="hud"></div>
  {:else if kind === "design"}
    <div class="window"><i style="background:#ffb4a2"></i><i style="background:#b5c7ff"></i><i style="background:#c9f0d9"></i></div>
  {:else if kind === "deck"}
    <div class="ring"></div><div class="bar a"></div><div class="bar b"></div>
  {:else}
    <div class="term">pi@kitchen:~ $ htop<br />load 0.42 0.38 0.31<br /><span class="cursor">█</span></div>
  {/if}
</div>

<style>
  .screen { position: absolute; inset: 0; overflow: hidden; }
  .code { background: #0d1117; }
  .lines { position: absolute; inset: 12% 8% 22%; display: flex; flex-direction: column; gap: 9%; }
  .lines i { display: block; height: 7%; min-height: 4px; border-radius: 4px; }
  .game { background: linear-gradient(180deg, #1c2c4f 0%, #4b6fa8 60%, #2a3b2e 60%, #18241b 100%); }
  .sun { position: absolute; right: 18%; top: 20%; width: 14%; aspect-ratio: 1; border-radius: 50%; background: #ffd58a; box-shadow: 0 0 40px #ffd58a; }
  .hud { position: absolute; left: 6%; bottom: 12%; width: 30%; height: 4%; border-radius: 3px; background: rgba(255,255,255,0.5); }
  .design { background: #e7eaf0; }
  .window { position: absolute; inset: 14% 10% 26%; border-radius: 10px; background: #fff; box-shadow: 0 10px 30px rgba(0,0,0,0.12); display: flex; gap: 6%; padding: 4%; }
  .window i { flex: 1; border-radius: 8px; }
  .deck { background: radial-gradient(circle at 50% 120%, #6b2c91 0%, #1a0f2b 55%, #0b0714 100%); }
  .ring { position: absolute; left: 50%; top: 46%; width: 18%; aspect-ratio: 1; transform: translate(-50%, -50%); border: 2px solid rgba(255,255,255,0.6); border-radius: 50%; animation: spin 6s linear infinite; border-top-color: transparent; }
  .bar { position: absolute; left: 8%; height: 5%; border-radius: 4px; }
  .bar.a { top: 10%; width: 22%; background: #ff6b8a; }
  .bar.b { top: 18%; width: 16%; background: #6bd6ff; }
  .terminal { background: #101410; }
  .term { position: absolute; inset: 12% 8%; font-family: "JetBrains Mono", monospace; font-size: clamp(9px, 1.4vw, 15px); line-height: 1.6; color: #7ee787; }
  .cursor { animation: blink 1.1s steps(1) infinite; }
  @keyframes spin { to { transform: translate(-50%, -50%) rotate(360deg); } }
  @keyframes blink { 50% { opacity: 0; } }
</style>
