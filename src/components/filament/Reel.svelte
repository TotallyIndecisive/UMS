<script lang="ts">
  import { drawSpool } from './spool.js'
  interface Props {
    color: string
    fill: number
  }

  let { color, fill }: Props = $props()
  let canvas: HTMLCanvasElement = $state()!
  $effect(() => {
    if (canvas) drawSpool(canvas, color, 0, -0.38, Math.min(1, Math.max(0, fill || 0)))
  })
</script>

<div class="art"><canvas bind:this={canvas} aria-hidden="true"></canvas></div>
