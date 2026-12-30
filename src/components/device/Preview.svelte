<script lang="ts">
  import { invoke } from '@tauri-apps/api/core'
  import type { Printer } from '../../services/devices'
  import { onMount } from 'svelte'
  import { android, mock } from '../../services/storage'
  import Model from './Model.svelte'
  let { printer, source = $bindable() }: { printer: Printer; source: string } = $props()
  let expanded = $state(false)
  let visible = $state(true)
  function landscape(enabled: boolean) {
    expanded = enabled
    if (android && !mock) void invoke('viewer_fullscreen', { enabled }).catch(() => {})
  }
  function toggle() {
    if (!android && document.fullscreenEnabled) {
      if (document.fullscreenElement) void document.exitFullscreen()
      else void container.requestFullscreen()
      return
    }
    if (android) {
      if (expanded) {
        history.back()
        return
      }
      history.pushState({ viewer: true }, '')
    }
    landscape(!expanded)
  }
  onMount(() => {
    if (!android) return
    function back() {
      if (expanded) landscape(false)
    }
    function visibility() {
      visible = !document.hidden
    }
    visibility()
    document.addEventListener('visibilitychange', visibility)
    window.addEventListener('popstate', back)
    return () => {
      window.removeEventListener('popstate', back)
      document.removeEventListener('visibilitychange', visibility)
      if (expanded) {
        landscape(false)
        if (history.state?.viewer) history.back()
      }
    }
  })
  let container: HTMLDivElement,
    frame = $state(''),
    error = $state(''),
    retry = $state(0)
  const serial = $derived(printer.serial)
  const status = $derived(printer.status)
  const job = $derived(
    JSON.stringify([
      status.file,
      status.title,
      status.start,
      status.plate,
      !!status.state && status.state !== 'IDLE',
    ]),
  )
  $effect(() => {
    const id = serial,
      mode = source
    void retry
    if (mode === 'model' || !visible) return
    let closed = false,
      timer: ReturnType<typeof setTimeout>,
      url = ''
    const session = crypto.randomUUID()
    const stop = () => invoke('stop_camera', { session }).catch(() => {})
    error = ''
    frame = ''
    if (mock) {
      error = 'Simulated device · Live video requires a connected camera.'
      return
    }
    async function poll() {
      try {
        const bytes = await invoke<ArrayBuffer>('camera_frame', { session })
        if (closed) return
        if (bytes.byteLength) {
          const next = URL.createObjectURL(new Blob([bytes], { type: 'image/jpeg' }))
          URL.revokeObjectURL(url)
          url = frame = next
        }
        timer = setTimeout(poll, 95)
      } catch (e) {
        if (!closed) {
          error = String(e)
          stop()
        }
      }
    }
    invoke('start_camera', { serial: id, source: mode, session })
      .then(() => (closed ? stop() : poll()))
      .catch((e) => {
        if (!closed) error = String(e)
      })
    return () => {
      closed = true
      clearTimeout(timer)
      URL.revokeObjectURL(url)
      stop()
    }
  })
</script>

<svelte:window
  onkeydown={(e) => {
    if (e.key === 'Escape' && expanded) toggle()
  }}
/>
<div class={{ viewer: true, expanded }} bind:this={container}>
  <div class="bar">
    <button aria-pressed={source === 'model'} onclick={() => (source = 'model')}>3D model</button>
    <button aria-pressed={source === 'builtin'} onclick={() => (source = 'builtin')}>
      Built-in
    </button>
    {#if printer.cameras?.length}
      <select
        aria-label="External camera"
        value={printer.cameras.some((c) => c.id === source) ? source : ''}
        onchange={(e) => (source = e.currentTarget.value)}
      >
        <option disabled value="">External</option>
        {#each printer.cameras as c}<option value={c.id}>{c.name}</option>{/each}
      </select>
    {/if}
    <button class="expand" aria-label="Toggle full screen" onclick={toggle} aria-pressed={expanded}>
      ⛶
    </button>
  </div>
  {#if source === 'model'}
    {#key job}<Model {printer} />{/key}
  {:else}
    <div class="video">
      {#if error}<p>{error}</p>
        <button onclick={() => retry++}>Retry</button>
      {:else if frame}<img src={frame} alt={printer.name + ' live camera'} />
      {:else}Connecting to camera…{/if}
    </div>
  {/if}
</div>

<style>
  .viewer {
    display: flex;
    flex-direction: column;
    flex: 1;
    gap: 12px;
    min-width: 0;
  }
  .viewer.expanded {
    position: fixed;
    inset: 0;
    z-index: 100;
    background: #19191e;
    padding: 24px;
  }
  .viewer:fullscreen {
    background: #19191e;
    padding: 24px;
  }
  .bar {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-wrap: wrap;
  }
  button,
  select {
    color: #fff;
    background: #ffffff14;
    border: 0;
    border-radius: 22px;
    padding: 8px 13px;
    font: inherit;
    font-size: 14px;
    cursor: pointer;
    width: auto;
    max-width: 155px;
    margin: 0;
  }
  button[aria-pressed='true'],
  select:valid:not(:has(option:disabled:checked)) {
    background: var(--lime);
    color: #111;
  }
  .expand {
    margin-left: auto;
    font-size: 20px;
    padding: 4px 10px;
  }
  .video {
    flex: 1;
    min-height: 220px;
    position: relative;
    display: grid;
    place-items: center;
    align-content: center;
    text-align: center;
    gap: 12px;
  }
  .video p {
    color: #ddd;
    max-width: 40ch;
  }
  img {
    position: absolute;
    width: 100%;
    height: 100%;
    object-fit: contain;
    inset: 0;
  }
</style>
