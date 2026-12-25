<script lang="ts">
  import { prefersReducedMotion } from 'svelte/motion';
  import { eyes } from '../lib/eyes.svelte';

  /** The eyes of the mini island (see lib/eyes.svelte.ts for what moves them). They pop in each
   * time the mini island comes out; animations pause while it is not. `beside` a text they take
   * less room and look less far to the sides. */
  let { active, beside = false }: { active: boolean; beside?: boolean } = $props();

  /** Calm eyes look aside now and then. */
  let aside = $state(0);
  const gaze = $derived.by(() => {
    const { x, y } = eyes.gaze ?? { x: aside, y: 0 };
    return { x: beside ? x / 4 : x, y };
  });

  $effect(() => {
    if (!active || eyes.mood !== 'calm' || prefersReducedMotion.current) return;
    let timer: ReturnType<typeof setTimeout>;
    const wait = (then: () => void, from: number, to: number) => {
      timer = setTimeout(then, from + Math.random() * (to - from));
    };
    const rest = () => wait(look, 5000, 12_000);
    const look = () => {
      aside = Math.random() < 0.5 ? -14 : 14;
      wait(() => {
        // Often the other side is worth a look too.
        aside = Math.random() < 0.6 ? -aside : 0;
        wait(() => {
          aside = 0;
          rest();
        }, 900, 1800);
      }, 900, 1800);
    };
    rest();
    return () => {
      clearTimeout(timer);
      aside = 0;
    };
  });
</script>

{#snippet eye()}
  <span class="eye">
    <span class="open"></span>
    <span class="lid"></span>
    <svg class="smile" viewBox="0 0 20 20"><path d="M5.5 12.6Q10 4.4 14.5 12.6" /></svg>
    <svg class="shut" viewBox="0 0 20 20"><path d="M5.5 9.6Q10 14 14.5 9.6" /></svg>
    <svg class="spiral" viewBox="0 0 20 20">
      <path d="M10 10a1.5 1.5 0 0 1 3 .4a3.4 3.4 0 0 1-6.4 1.3a5 5 0 0 1 4.6-6.9a6 6 0 0 1 4.4 2.4" />
    </svg>
    <svg class="heart" viewBox="0 0 20 20">
      <path d="M10 16.4 4.2 10.5a3.6 3.6 0 0 1 5.8-4.1a3.6 3.6 0 0 1 5.8 4.1z" />
    </svg>
  </span>
{/snippet}

<div class="eyes {eyes.mood}" class:awake={active} class:beside>
  <div class="gaze" class:led={eyes.gaze !== null} style:translate="{gaze.x.toFixed(1)}px {gaze.y.toFixed(1)}px">
    <div class="body">{@render eye()}{@render eye()}</div>
  </div>
  {#if eyes.mood === 'asleep'}
    <svg class="snore" viewBox="0 0 8 8"><path d="M1 1h6L1 7h6" /></svg>
  {/if}
</div>

<style>
  /* With the capsule's padding the eyes make it 3.5 times as wide as it is high, like the logo. */
  .eyes {
    position: relative;
    display: grid;
    flex: none;
    place-items: center;
    width: 87px;
    height: 100%;
  }

  .eyes.beside {
    width: 48px;
  }

  .gaze {
    transition: translate 340ms cubic-bezier(0.45, 0, 0.2, 1);
  }

  /* Following something: just enough to smooth the steps between the mouse's reported places. */
  .gaze.led {
    transition: translate 130ms ease-out;
  }

  .body {
    display: flex;
    gap: 5px;
  }

  .eye {
    position: relative;
    width: 20px;
    height: 20px;
  }

  .eye > * {
    position: absolute;
    inset: 0;
    margin: auto;
    transition:
      scale 180ms ease,
      translate 180ms ease,
      rotate 180ms ease,
      opacity 120ms ease;
  }

  .open {
    width: 7px;
    height: 11px;
    border-radius: 50%;
    background: var(--text);
  }

  .eye svg {
    width: 20px;
    height: 20px;
    opacity: 0;
    scale: 0.4;
  }

  path {
    fill: none;
    stroke: var(--text);
    stroke-width: 2.7;
    stroke-linecap: round;
    stroke-linejoin: round;
  }

  .spiral path {
    stroke-width: 1.6;
  }

  .heart path {
    fill: #ff5c8a;
    stroke: none;
  }

  /* A piece of the island that comes down over the eye. */
  .lid {
    inset: -7px 0 auto;
    width: 22px;
    height: 12px;
    margin-left: -1px;
    background: var(--island-bg);
    opacity: 0;
    translate: 0 -6px;
  }

  /* Shapes in place of the open eyes. The wink is one smiling eye. */
  :is(.joy, .groove, .asleep, .love, .dizzy) .open,
  .wink .eye:last-child .open {
    opacity: 0;
    scale: 1.2 0.2;
  }

  :is(.joy, .groove) .smile,
  .wink .eye:last-child .smile,
  .asleep .shut,
  .love .heart,
  .dizzy .spiral {
    opacity: 1;
    scale: 1;
  }

  .eager .open {
    scale: 1.25;
  }

  .surprise .open {
    scale: 1.4;
    transition: scale 260ms cubic-bezier(0.3, 1.9, 0.5, 1);
  }

  :is(.focus, .sad, .suspicious) .lid {
    opacity: 1;
    translate: 0 3px;
  }

  .suspicious .lid {
    translate: 0 4.5px;
  }

  .focus .eye:first-child .lid,
  .sad .eye:last-child .lid {
    rotate: 25deg;
  }

  .focus .eye:last-child .lid,
  .sad .eye:first-child .lid {
    rotate: -25deg;
  }

  .snore {
    position: absolute;
    top: 7px;
    left: calc(50% + 26px);
    width: 7px;
    height: 7px;
    opacity: 0;
  }

  .snore path {
    stroke-width: 1.5;
  }

  /* Pure CSS on the compositor, and only while the mini island is out. */
  .awake .eye {
    animation: pop 0.42s ease-out backwards;
  }

  .awake .eye:last-child {
    animation-delay: 0.07s;
  }

  .awake .open {
    animation: blink 11s linear infinite;
  }

  /* A blink would spoil these. */
  .awake:is(.wink, .surprise) .open {
    animation: none;
  }

  .awake.joy .body {
    animation: hop 0.65s ease infinite;
  }

  .awake.groove .body {
    animation: sway 1.15s ease-in-out infinite;
  }

  .awake.asleep .body {
    animation: breathe 3.8s ease-in-out infinite;
  }

  .awake .snore {
    animation: snore 3.8s ease-out infinite;
  }

  .awake.sad .body {
    animation: breathe 2.6s ease-in-out infinite;
  }

  .awake.focus .body {
    animation: scan 2.4s ease-in-out infinite;
  }

  .awake.love .heart {
    animation: beat 0.9s ease infinite;
  }

  .awake.dizzy .spiral {
    animation: spin 1.5s linear infinite;
  }

  @keyframes pop {
    from {
      scale: 0;
    }
    60% {
      scale: 1.25;
    }
    to {
      scale: 1;
    }
  }

  /* One blink, and later a double one. */
  @keyframes blink {
    0%,
    35%,
    36.2%,
    88%,
    89.2%,
    90.2%,
    91.4%,
    100% {
      transform: none;
    }
    35.6%,
    88.6%,
    90.8% {
      transform: scaleY(0.08);
    }
  }

  @keyframes hop {
    0%,
    70%,
    100% {
      transform: none;
    }
    30% {
      transform: translateY(-4px);
    }
  }

  @keyframes sway {
    0%,
    100% {
      transform: translateX(-5px) rotate(-7deg);
    }
    25%,
    75% {
      transform: translateY(2px);
    }
    50% {
      transform: translateX(5px) rotate(7deg);
    }
  }

  @keyframes breathe {
    50% {
      transform: translateY(1.8px);
    }
  }

  @keyframes snore {
    0% {
      opacity: 0;
      transform: translate(-3px, 5px) scale(0.6);
    }
    40% {
      opacity: 0.9;
    }
    85%,
    100% {
      opacity: 0;
      transform: translate(4px, -4px);
    }
  }

  @keyframes scan {
    0%,
    100% {
      transform: translateX(-2px);
    }
    50% {
      transform: translateX(2px);
    }
  }

  @keyframes beat {
    0%,
    45%,
    100% {
      transform: none;
    }
    20% {
      transform: scale(1.22);
    }
  }

  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .eyes *,
    .gaze {
      animation: none;
      transition: none;
    }
  }
</style>
