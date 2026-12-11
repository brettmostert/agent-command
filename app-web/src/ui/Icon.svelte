<script module lang="ts">
  const ICONS = {
    folder: "M1.5 3.5h4l1.5 2h7.500v7h-13z",
    clock: "M8 1.500a6.500 6.500 0 1 0 .01 0zM8 4v4l2.500 1.500",
    fan: "M2 8h4M6 8l4-5h4M6 8h8M6 8l4 5h4",
    group: "M8 4a4 4 0 1 0 .01 0z",
    space: "M2 2.500h5v4.500h-5zM9 2.500h5v4.500h-5zM2 9h5v4.500h-5zM9 9h5v4.500h-5z",
    remote: "M2 3h12v7h-12zM5 13h6M8 10v3",
    bell: "M4 11v-4a4 4 0 0 1 8 0v4l1 1.500h-10zM7 14h2",
    muted: "M4 11v-4a4 4 0 0 1 8 0v4l1 1.500h-10zM7 14h2M2 2l12 12",
    speaker: "M2 6h3l3.500-3v10l-3.500-3h-3zM11 5.500a4 4 0 0 1 0 5M13 3.500a7 7 0 0 1 0 9",
    stop: "M4 4h8v8h-8z",
    warning: "M8 2l6.500 11.500h-13zM8 6.500v3.500M8 11.500v.8",
    columns: "M1.500 3h13v10h-13zM6 3v10M10.500 3v10",
    sidebar: "M1.500 3h13v10h-13zM6 3v10",
    terminal: "M1.500 3h13v10h-13zM4 6l2 2-2 2M8 10h3.500",
    rows: "M1.500 3h13v10h-13zM1.500 8.500h13",
    update: "M8 1.500a6.500 6.500 0 1 0 .01 0zM8 11v-6M5.500 7.500l2.500-2.500 2.500 2.500",
    pause: "M8 1.500a6.500 6.500 0 1 0 .01 0zM6.300 5.500v5M9.700 5.500v5",
    check: "M8 1.500a6.500 6.500 0 1 0 .01 0zM5 8.200l2.200 2.300 3.800-4.500",
    undo: "M3 6h7a3.500 3.500 0 0 1 0 7h-3M3 6l3-3M3 6l3 3",
    gear: "M8 5.500a2.500 2.500 0 1 0 .01 0zM8 1.500v2M8 12.500v2M1.500 8h2M12.500 8h2M3.400 3.400l1.400 1.400M11.200 11.200l1.400 1.400M3.400 12.600l1.400-1.400M11.200 4.800l1.400-1.400",
  } as const;
  export type IconName = keyof typeof ICONS;
</script>

<script lang="ts">
  let { name, title, color, size = 12 }: { name: IconName; title?: string; color?: string; size?: number } = $props();
</script>

<svg viewBox="0 0 16 16" width={size} height={size} style:color fill={name === "group" || name === "stop" ? "currentColor" : "none"} stroke="currentColor" stroke-width="1.400" stroke-linejoin="round" aria-label={title} aria-hidden={title ? undefined : "true"} role="img">
  {#if title}<title>{title}</title>{/if}
  <path d={ICONS[name]} />
</svg>

<style>
  svg { flex: none; display: block; }
</style>
