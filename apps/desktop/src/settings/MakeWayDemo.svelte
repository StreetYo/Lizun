<script lang="ts">
  import { onMount } from 'svelte';
  import { prefersReducedMotion } from 'svelte/motion';
  import { CAPSULE_MIN_WIDTH, COLLAPSED_HEIGHT, COLLAPSED_RADIUS, PILL_TOP_GAP } from '../lib/geometry';
  import { isNear, mouseZone } from '../lib/makeWay';

  /** The user's screen, to scale, with the half circle in which the mini island makes way for the
   * mouse. A cursor shows how it goes until the user tries it with their own. */
  let { distance, pill, label }: { distance: number; pill: boolean; label: string } = $props();

  const screenWidth = window.screen.width;
  const screenHeight = window.screen.height;
  const middle = screenWidth / 2;
  const top = $derived(pill ? PILL_TOP_GAP : 0);
  const zone = $derived(mouseZone(middle, CAPSULE_MIN_WIDTH, pill, distance));

  let picture: SVGSVGElement;
  /** Where the user's own mouse is in the picture. */
  let mouse = $state<[number, number] | null>(null);
  let seconds = $state(0);

  /** There, a moment at the mini island, and back. */
  const ROUND_S = 5;
  const REST = [middle + screenWidth * 0.2, screenHeight * 0.62] as const;
  const GOAL = [middle + 14, 22] as const;
  const cursor = $derived.by((): [number, number] => {
    if (prefersReducedMotion.current) return [...REST];
    const at = (seconds % ROUND_S) / ROUND_S;
    const way = at < 0.35 ? at / 0.35 : at < 0.6 ? 1 : at < 0.9 ? (0.9 - at) / 0.3 : 0;
    const eased = way * way * (3 - 2 * way);
    return [REST[0] + (GOAL[0] - REST[0]) * eased, REST[1] + (GOAL[1] - REST[1]) * eased];
  });
  const near = $derived(isNear(zone, ...(mouse ?? cursor)));

  onMount(() => {
    let request = requestAnimationFrame(function frame(now) {
      seconds = now / 1000;
      request = requestAnimationFrame(frame);
    });
    return () => cancelAnimationFrame(request);
  });

  function follow({ clientX, clientY }: PointerEvent): void {
    const box = picture.getBoundingClientRect();
    mouse = [((clientX - box.left) / box.width) * screenWidth, ((clientY - box.top) / box.height) * screenHeight];
  }
</script>

<svg
  bind:this={picture}
  viewBox="0 0 {screenWidth} {screenHeight}"
  role="img"
  aria-label={label}
  onpointermove={follow}
  onpointerleave={() => (mouse = null)}
>
  <defs>
    <linearGradient id="make-way-sky" x1="0" y1="0" x2="1" y2="1">
      <stop offset="0" stop-color="#2b3a67" />
      <stop offset="1" stop-color="#5b3a78" />
    </linearGradient>
  </defs>
  <rect width={screenWidth} height={screenHeight} fill="url(#make-way-sky)" />

  <!-- A browser window, whose tabs are what the island is in the way of. -->
  <g>
    <rect x={screenWidth * 0.12} width={screenWidth * 0.76} height={screenHeight * 0.86} rx="14" fill="#26252a" />
    {#each [0, 1, 2, 3, 4] as tab (tab)}
      <rect x={screenWidth * (0.135 + tab * 0.105)} y="10" width={screenWidth * 0.098} height="34" rx="10" fill={tab === 3 ? '#4a4950' : '#35343a'} />
    {/each}
    <rect x={screenWidth * 0.12} y="52" width={screenWidth * 0.76} height={screenHeight * 0.86 - 52} fill="#36353b" />
    {#each [0.3, 0.44, 0.38, 0.41, 0.26] as line, index (index)}
      <rect x={screenWidth * 0.17} y={130 + index * 74} width={screenWidth * line} height="26" rx="13" fill="#4a4950" />
    {/each}
  </g>

  <g class="zone" class:near>
    <circle cx={middle} cy="0" r={distance} />
    <rect x={middle - zone.width / 2} width={zone.width} height={zone.height} rx={COLLAPSED_RADIUS} />
  </g>
  <circle class="border" cx={middle} cy="0" r={distance} />

  <g class="island" class:near>
    <!-- Joined to the edge, its upper corners are beyond the screen. -->
    <rect
      x={middle - CAPSULE_MIN_WIDTH / 2}
      y={pill ? top : -COLLAPSED_RADIUS}
      width={CAPSULE_MIN_WIDTH}
      height={pill ? COLLAPSED_HEIGHT : COLLAPSED_HEIGHT + COLLAPSED_RADIUS}
      rx={pill ? COLLAPSED_HEIGHT / 2 : COLLAPSED_RADIUS}
    />
    {#each [-15, 15] as eye (eye)}
      <rect class="eye" x={middle + eye - 6} y={top + 8} width="12" height="16" rx="6" />
    {/each}
  </g>

  {#if !mouse}
    <path class="cursor" d="M0 0V68L17 54L28 80L41 74L30 49H52Z" transform="translate({cursor[0]} {cursor[1]})" />
  {/if}
</svg>

<style>
  svg {
    display: block;
    width: 100%;
    height: auto;
    border-radius: 9px;
    outline: 1px solid rgba(255, 255, 255, 0.14);
    outline-offset: -1px;
  }

  /* One see-through shape, so the circle and the mini island do not add up where they overlap. */
  .zone {
    fill: var(--accent);
    opacity: 0.3;
    transition: opacity 0.15s;
  }

  .zone.near {
    opacity: 0.5;
  }

  .border {
    fill: none;
    stroke: var(--accent);
    stroke-width: 1.5;
    stroke-dasharray: 4 3;
    vector-effect: non-scaling-stroke;
  }

  .island {
    fill: var(--island-bg);
    transition: transform 0.35s cubic-bezier(0.3, 1.3, 0.6, 1);
  }

  .island.near {
    transform: translateY(-60px);
    transition: transform 0.13s ease-out;
  }

  .eye {
    fill: #fff;
  }

  .cursor {
    fill: #fff;
    stroke: #000;
    stroke-width: 5;
    stroke-linejoin: round;
  }
</style>
