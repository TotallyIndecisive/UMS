<script lang="ts">
  import { invoke } from '@tauri-apps/api/core'
  import { onMount } from 'svelte'
  import { android, mock } from '../../services/storage'
  import type { Printer } from '../../services/devices'
  let { printer }: { printer: Printer } = $props()
  let canvas: HTMLCanvasElement, picker: HTMLInputElement
  let message = $state(''),
    label = $state(''),
    layers = $state(0),
    chosen = $state(0),
    busy = $state(false)
  let viewer = $state.raw<ReturnType<typeof import('./model/scene.js').scene>>()
  let worker: Worker | undefined
  let serial = 0
  const status = $derived(printer.status)
  const active = $derived(['RUNNING', 'PAUSE', 'PREPARE', 'SLICING'].includes(status.state || ''))
  const current = $derived(
    active
      ? Math.min(
          layers,
          Math.max(1, status.layer ?? Math.round((layers * (status.percent ?? 0)) / 100)),
        )
      : layers,
  )
  $effect(() => viewer?.update(chosen || current, active && !chosen))
  function clear() {
    serial++
    worker?.terminate()
    viewer?.destroy()
    busy = false
    viewer = undefined
    layers = chosen = 0
  }
  async function show(file?: File) {
    clear()
    const generation = serial
    message = ''
    label = ''
    if (!file && !mock && !active && status.state !== 'FINISH') {
      message = 'No current print'
      return
    }
    busy = true
    try {
      if (file && android && !/\.(3mf|gcode)$/i.test(file.name))
        throw Error('Choose a sliced .3mf or .gcode file.')
      if (file && file.size > 128 * 1024 * 1024) throw Error('Choose a sliced file under 128 MB.')
      const buffer = file
        ? await file.arrayBuffer()
        : mock
          ? null
          : await invoke<ArrayBuffer>('preview', { serial: printer.serial })
      if (generation !== serial) return
      const kind = buffer
        ? new Uint8Array(buffer)[0] === 80
          ? '3mf'
          : 'gcode'
        : printer.model === 'X2D'
          ? 'mock-organiser'
          : 'mock'
      const plate = Number(String(status.plate || status.file || '').match(/plate_(\d+)/)?.[1] ?? 1)
      worker = new Worker(new URL('./model/preview-worker.js', import.meta.url), { type: 'module' })
      worker.onerror = () => {
        message = 'Could not process the sliced file.'
        busy = false
      }
      worker.onmessage = async ({ data }) => {
        if (generation !== serial) return
        worker?.terminate()
        if (data.error) {
          message = data.error
          busy = false
          return
        }
        try {
          const { scene } = await import('./model/scene.js')
          if (generation !== serial) return
          viewer = scene(canvas, data.meta, data.bin)
          layers = data.meta.layers.length
          label = file?.name ?? (mock ? 'Demo print' : 'Printer file')
        } catch {
          message = 'Unable to render 3D. Check WebGL support.'
        }
        if (generation === serial) busy = false
      }
      worker.postMessage(
        { kind, buffer, plate, budget: android ? 120000 : undefined },
        buffer ? [buffer] : [],
      )
    } catch (e) {
      if (generation === serial) {
        message = String(e)
        busy = false
      }
    }
  }
  onMount(() => {
    show()
    return clear
  })
</script>

<div class="stage">
  <canvas bind:this={canvas} aria-label="Sliced print. Drag to rotate, scroll to zoom."></canvas>
  {#if message || busy}<div class="note">{busy ? 'Preparing model…' : message}</div>{/if}
</div>
<div class="controls">
  {#if layers}
    <button title={label + ' · Follow print'} onclick={() => (chosen = 0)}>
      {chosen
        ? 'Reset'
        : label !== 'Printer file' && !mock
          ? 'File'
          : active
            ? 'Live'
            : mock
              ? 'Demo'
              : 'Full'}
    </button>
    <input
      aria-label="Preview layer"
      type="range"
      min="1"
      max={layers}
      value={chosen || current}
      oninput={(e) => (chosen = Number(e.currentTarget.value))}
    />
    <span>{chosen || current} / {layers}</span>
  {:else if !busy && active}<button onclick={() => show()}>Retry</button>{/if}
  <input
    hidden
    type="file"
    accept={android ? '*/*' : '.3mf,.gcode'}
    bind:this={picker}
    onchange={() => {
      const f = picker.files?.[0]
      if (f) show(f)
      picker.value = ''
    }}
  />
  <button onclick={() => picker.click()} title="Open a sliced .3mf or .gcode file">
    Open file
  </button>
</div>

<style>
  .stage {
    flex: 1;
    position: relative;
    min-height: 195px;
  }
  canvas,
  .note {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
  }
  .note {
    display: grid;
    place-items: center;
    color: #ddd;
    text-align: center;
    pointer-events: none;
  }
  .controls {
    display: flex;
    gap: 10px;
    align-items: center;
    justify-content: center;
    font-size: 13px;
    flex-wrap: wrap;
  }
  input[type='range'] {
    min-width: 60px;
    flex: 1;
    width: 80px;
    accent-color: var(--lime);
    padding: 0;
  }
  button {
    color: white;
    border: 1px solid #ffffff40;
    border-radius: 22px;
    padding: 6px 11px;
  }
  button:hover {
    color: var(--lime);
  }
</style>
