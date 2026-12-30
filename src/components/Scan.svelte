<script lang="ts">
  import { onMount } from 'svelte'
  let { found }: { found: (text: string) => void } = $props()
  let video: HTMLVideoElement
  let error = $state('')
  onMount(() => {
    let closed = false,
      stop = () => {}
    async function start() {
      try {
        const { BrowserMultiFormatReader } = await import('@zxing/browser')
        if (closed) return
        const reader = new BrowserMultiFormatReader()
        const controls = await reader.decodeFromConstraints(
          { video: { facingMode: { ideal: 'environment' } }, audio: false },
          video,
          (r) => {
            if (r && !closed) found(r.getText())
          },
        )
        stop = () => controls.stop()
        if (closed) stop()
      } catch {
        error = 'Camera unavailable. Allow camera access or enter the code manually.'
      }
    }
    start()
    return () => {
      closed = true
      stop()
      ;(video?.srcObject as MediaStream | null)?.getTracks().forEach((t) => t.stop())
    }
  })
</script>

<video bind:this={video} autoplay muted playsinline hidden={!!error}></video>
{#if error}<p role="alert">{error}</p>{/if}

<style>
  video {
    width: 100%;
    max-height: 240px;
    border-radius: 20px;
    background: black;
  }
</style>
