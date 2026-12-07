<script>
  // A live MJPEG picture over the stand-in art: fades in once the first frame arrives, and stays out of
  // the way (stand-in visible) if the stream can't be opened.
  let { src = null, alt = "" } = $props();
  let shown = $state(false);
  $effect(() => {
    src; // a new stream starts hidden again
    shown = false;
  });
</script>

{#if src}
  {#key src}
    <img {src} {alt} class:shown onload={() => (shown = true)} onerror={() => (shown = false)} />
  {/key}
{/if}

<style>
  img { position: absolute; inset: 0; width: 100%; height: 100%; object-fit: contain; background: #000; opacity: 0; transition: opacity 0.5s ease; }
  img.shown { opacity: 1; }
</style>
