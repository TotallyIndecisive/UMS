<script lang="ts">
  interface Props {
    path: string
  }

  let { path }: Props = $props()
</script>

<svg
  width="19"
  height="19"
  aria-hidden="true"
  viewBox="0 0 24 24"
  fill="none"
  stroke="currentColor"
  stroke-width="1.7"
  stroke-linecap="round"
  stroke-linejoin="round"
>
  <path d={path} />
</svg>
