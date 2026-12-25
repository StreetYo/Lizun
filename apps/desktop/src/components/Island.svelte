<script lang="ts">
  import { onMount, tick as settled, untrack } from 'svelte';
  import { innerWidth as pageWidth } from 'svelte/reactivity/window';
  import { agents } from '../lib/agents.svelte';
  import { debug, frameStats } from '../lib/debug';
  import { eyes } from '../lib/eyes.svelte';
  import { fileTray } from '../lib/fileTray.svelte';
  import { keyboard } from '../lib/keyboard.svelte';
  import { MOUSE_NEAR, mouseZone } from '../lib/makeWay';
  import {
    CLOSE_DELAY_MS,
    COLLAPSED_HEIGHT,
    COLLAPSED_RADIUS,
    CAPSULE_MIN_WIDTH,
    CONCEALED_WIDTH_SCALE,
    DROP_SIZE,
    EXPANDED_RADIUS,
    HOT_ZONE_HEIGHT,
    HOVER_MARGIN,
    NOTICE_MS,
    PILL_TOP_GAP,
    PILL_WIDTH,
    QUESTION_CLOSE_DELAY_MS,
    SHADOW_MARGIN,
    SHORTCUT_CLOSE_DELAY_MS,
    STAGE_TOP,
    type IslandSize,
  } from '../lib/geometry';
  import { media } from '../lib/media.svelte';
  import { miniIsland } from '../lib/miniIsland.svelte';
  import { invoke, listen, onFileDrag, setHitRegion } from '../lib/platform';
  import { preferences } from '../lib/preferences.svelte';
  import {
    CLOSE_SPRING,
    CONTENT_HIDE_SPRING,
    CONTENT_IN_SPRING,
    CONTENT_OUT_SPRING,
    CONTENT_SCALE_IN_SPRING,
    HIDE_SPRING,
    MAKE_WAY_SPRING,
    OPEN_SPRING,
    Spring,
    type SpringParams,
  } from '../lib/spring';
  import { ui, type PanelTab } from '../lib/ui.svelte';
  import { announceIsland, inspectWidget, pretendOpen, widgetFrame } from '../lib/widgets/host';
  import AgentQuestion from './AgentQuestion.svelte';
  import DropZones from './DropZones.svelte';
  import LiveActivity from './LiveActivity.svelte';
  import Panel from './Panel.svelte';

  /** `asking` shows an AI agent's question whether it may install a widget. */
  type Mode = 'collapsed' | 'expanded' | 'dropping' | 'asking';

  let mode = $state<Mode>('collapsed');
  let tab = $state<PanelTab>('widgets');
  let dropZone = $state<string | null>(null);
  let panelSize = $state({ width: 640, height: 220 });
  let questionSize = $state({ width: 440, height: 220 });
  let capsuleWidth = $state(0);
  let island: HTMLDivElement;

  let peeking = $state(true);
  let peekTimer: ReturnType<typeof setTimeout> | undefined;
  /** Set while the panel closes into the mini island; the hide delay starts once it is there. */
  let peekAfterClose = false;

  /** When the mini island goes back into the edge, as far as is known. */
  let peekUntil = 0;

  /** In "hide after a delay" mode, shows the mini island for the configured time, or longer when
   * the eyes need more for what they have to show. */
  function peek(ms = 0): void {
    const now = performance.now();
    peekUntil = Math.max(peekUntil, now + ms, now + preferences.value.autoHideDelayMs);
    peeking = true;
    clearTimeout(peekTimer);
    peekTimer = setTimeout(() => (peeking = false), peekUntil - now);
  }

  /** The mouse is near the mini island, which stays in the edge until the mouse has gone. */
  let makingWay = $state(false);

  /** The closed island is pulled into the top edge (zero height) when it has nothing to show, when
   * the settings hide it or while it makes way for the mouse. Pointing at the edge still opens it,
   * and it then grows straight out of the edge without showing the mini island. */
  const concealed = $derived.by(() => {
    if (mode !== 'collapsed') return false;
    // Stay in the edge until the setting is known, so "Hidden" never flashes the island.
    if (!preferences.loaded || !miniIsland.content || makingWay) return true;
    const visibility = preferences.value.islandVisibility;
    if (visibility === 'autoHide') {
      return !peeking && !agents.question && !agents.announced && !(eyes.eager && preferences.value.showOnEyeMoods);
    }
    return visibility === 'hidden';
  });

  eyes.attach(() => {
    if (miniIsland.content?.kind !== 'eyes' && miniIsland.content?.kind !== 'notice') return 'nowhere';
    if (mode !== 'collapsed') return 'open';
    return concealed ? 'edge' : 'out';
  }, peek);

  // What an agent said stays for a while, not counting the time it cannot be seen because the
  // user is away or has the mouse there.
  $effect(() => {
    const notice = agents.announced;
    if (!notice || eyes.senses.away || makingWay) return;
    const timer = setTimeout(() => (agents.announced = null), NOTICE_MS[notice.event]);
    return () => clearTimeout(timer);
  });

  // What brings the mini island out: files added to the tray, a widget's activity coming up
  // and, unless turned off in the settings, a new track, play or pause. A widget updating its
  // activity (a timer ticking, a count changing) does not. With the eyes alone they come out to
  // the same things.
  const trayActivity = $derived(fileTray.files.length);
  const widgetActivity = $derived(miniIsland.activity?.kind === 'widget' ? miniIsland.activity.widgetId : '');
  const mediaActivity = $derived(
    [media.nowPlaying?.title, media.nowPlaying?.artist, media.nowPlaying?.playing].join('|'),
  );

  $effect(() => {
    void trayActivity;
    void widgetActivity;
    void preferences.value.islandVisibility;
    untrack(() => peek());
  });

  $effect(() => {
    void mediaActivity;
    untrack(() => {
      if (preferences.value.showOnMediaChange) peek();
    });
  });

  const pill = $derived(preferences.value.miniIslandShape === 'pill');
  const floating = $derived(pill && preferences.value.floatingPanel);

  const miniWidth = $derived(Math.max(CAPSULE_MIN_WIDTH, Math.ceil(capsuleWidth)));

  /** Where the mini island makes way for the mouse; null while it does not. */
  const makeWayZone = $derived.by(() => {
    const { makeWay, makeWayDistance, islandVisibility } = preferences.value;
    if (!preferences.loaded || !makeWay || islandVisibility === 'hidden' || mode !== 'collapsed') return null;
    return mouseZone((pageWidth.current ?? 0) / 2, miniWidth, pill, makeWayDistance);
  });

  $effect(() => {
    if (!makeWayZone) makingWay = false;
    watchMouse();
  });

  /** Asks the core to tell when the mouse comes and goes; it says at once where it is now. */
  function watchMouse(): void {
    invoke('island_watch_mouse', { zone: makeWayZone }).catch((err) => console.warn('mouse', err));
  }

  /** The pill-shaped mini island floats just below the top edge, rounded all round. As the
   * island opens it rises into the edge, unless the open island is set to float too. */
  const target: IslandSize = $derived.by(() => {
    const open = floating
      ? { radius: EXPANDED_RADIUS, topRadius: EXPANDED_RADIUS, top: PILL_TOP_GAP }
      : { radius: EXPANDED_RADIUS, topRadius: 0, top: 0 };
    if (mode === 'expanded') return { ...panelSize, ...open };
    if (mode === 'dropping') return { ...DROP_SIZE, ...open };
    if (mode === 'asking') return { ...questionSize, ...open };
    const width = miniWidth;
    const radius = pill ? COLLAPSED_HEIGHT / 2 : COLLAPSED_RADIUS;
    const topRadius = pill ? radius : 0;
    // Going into the edge it narrows while it rises, and comes back out the same way.
    if (concealed) return { width: Math.round(width * CONCEALED_WIDTH_SCALE), height: 0, radius, topRadius, top: 0 };
    return { width, height: COLLAPSED_HEIGHT, radius, topRadius, top: pill ? PILL_TOP_GAP : 0 };
  });

  // The island starts inside the top edge and comes out once the preferences are loaded.
  const width = new Spring(PILL_WIDTH);
  const height = new Spring(0);
  const radius = new Spring(0);
  const topRadius = new Spring(0);
  const top = new Spring(0);
  const shape = [width, height, radius, topRadius, top];
  let gap: HTMLDivElement;

  /** A content layer fades in, sharpens and grows to full size on springs that run in the same
   * frames as the shape, so a change of mind mid-way carries on from where it is. */
  class Layer {
    element!: HTMLDivElement;
    readonly shown = new Spring(0, CONTENT_IN_SPRING, 0.01);
    readonly scale: Spring;

    constructor(hiddenScale: number) {
      this.scale = new Spring(hiddenScale, CONTENT_IN_SPRING, 0.01);
    }

    show(shown: boolean, scale: number, params: SpringParams, scaleParams = params): void {
      this.shown.setTarget(shown ? 1 : 0, params);
      this.scale.setTarget(scale, scaleParams);
    }

    step(dt: number): boolean {
      return [this.shown.step(dt), this.scale.step(dt)].every(Boolean);
    }

    render(): void {
      const shown = Math.min(1, Math.max(0, this.shown.value));
      this.element.style.opacity = shown.toFixed(3);
      this.element.style.filter = shown > 0.999 ? 'none' : `blur(${(8 * (1 - shown)).toFixed(2)}px)`;
      this.element.style.scale = this.scale.value.toFixed(4);
    }
  }

  const LIVE_HIDDEN_SCALE = 0.82;
  const PANEL_HIDDEN_SCALE = 0.94;
  const live = new Layer(LIVE_HIDDEN_SCALE);
  const panel = new Layer(PANEL_HIDDEN_SCALE);
  const drop = new Layer(PANEL_HIDDEN_SCALE);
  const ask = new Layer(PANEL_HIDDEN_SCALE);
  const layers = [live, panel, drop, ask];

  let frameRequest = 0;
  let lastTime = 0;
  let timestamps: number[] = [];

  function render(): void {
    island.style.width = `${width.value}px`;
    island.style.height = `${Math.max(0, height.value)}px`;
    island.style.top = `${Math.max(0, top.value)}px`;
    const r = `${Math.max(0, radius.value)}px`;
    island.style.borderBottomLeftRadius = r;
    island.style.borderBottomRightRadius = r;
    const tr = `${Math.max(0, topRadius.value)}px`;
    island.style.borderTopLeftRadius = tr;
    island.style.borderTopRightRadius = tr;
    // The gap above the pill counts as the island, so pointing at the very edge still opens it.
    gap.style.width = `${width.value}px`;
    gap.style.height = `${Math.max(0, top.value)}px`;
    // The shadow grows with the height, so the collapsed pill stays flat.
    const openness = Math.min(1, Math.max(0, (height.value - COLLAPSED_HEIGHT) / 80));
    island.style.setProperty('--shadow-alpha', (0.55 * openness).toFixed(3));
    for (const layer of layers) layer.render();
  }

  function tick(now: number): void {
    const dt = lastTime ? Math.min((now - lastTime) / 1000, 0.064) : 1 / 60;
    lastTime = now;
    timestamps.push(now);
    const still = [...shape, ...layers].map((part) => part.step(dt)).every(Boolean);
    render();
    // Clicks reach what is behind as soon as nothing is left to see.
    if (concealed && !onlyEdge && height.value < 1) updateRegion();
    if (still) {
      frameRequest = 0;
      lastTime = 0;
      debug.lastAnimation = frameStats(mode, timestamps);
      timestamps = [];
      if (peekAfterClose && mode === 'collapsed') {
        peekAfterClose = false;
        peek();
      }
      updateRegion();
    } else {
      frameRequest = requestAnimationFrame(tick);
    }
  }

  /** Whether the input region is down to the strip along the top edge. */
  let onlyEdge = false;

  /** Input region, which also clips what is drawn: it covers both the current and the target
   * size so animations are never cut off, plus room for the shadow (or a small hover margin
   * when flat). Only once the island has fully retracted into the edge does it shrink to the
   * strip along the top edge. */
  function updateRegion(): void {
    const w = Math.max(width.value, target.width);
    const h = Math.max(height.value, target.height);
    const offset = Math.max(top.value, target.top);
    onlyEdge = concealed && h < 1;
    if (onlyEdge) {
      setHitRegion([
        {
          x: Math.floor((window.innerWidth - PILL_WIDTH) / 2 - HOVER_MARGIN),
          y: 0,
          width: PILL_WIDTH + HOVER_MARGIN * 2,
          height: HOT_ZONE_HEIGHT,
        },
      ]);
      return;
    }
    const x = (window.innerWidth - w) / 2;
    const open = h > COLLAPSED_HEIGHT + 1;
    const side = open ? SHADOW_MARGIN.side : HOVER_MARGIN;
    const bottom = open ? SHADOW_MARGIN.bottom : HOVER_MARGIN;
    setHitRegion([
      {
        x: Math.floor(x - side),
        y: 0,
        width: Math.ceil(w + side * 2),
        height: Math.ceil(offset + h + bottom),
      },
    ]);
  }

  $effect(() => {
    // A panel that closes near the mouse takes its time.
    const hide = makingWay && isMini() ? MAKE_WAY_SPRING : HIDE_SPRING;
    const params = mode !== 'collapsed' ? OPEN_SPRING : concealed ? hide : CLOSE_SPRING;
    width.setTarget(target.width, params);
    height.setTarget(target.height, params);
    radius.setTarget(target.radius, params);
    topRadius.setTarget(target.topRadius, params);
    top.setTarget(target.top, params);
    // Grow the input region before the island grows into it; it shrinks once settled.
    untrack(updateRegion);
    animate();
  });

  // Content comes in behind the shape and goes at once. The mini island's content shrinks into
  // the edge with it; under the open panel it only fades.
  $effect(() => {
    const showLive = mode === 'collapsed' && !concealed;
    if (showLive) live.show(true, 1, CONTENT_IN_SPRING, CONTENT_SCALE_IN_SPRING);
    else if (concealed) live.show(false, LIVE_HIDDEN_SCALE, makingWay ? MAKE_WAY_SPRING : CONTENT_HIDE_SPRING);
    else live.show(false, 1, CONTENT_OUT_SPRING);
    for (const [layer, shown] of [
      [panel, mode === 'expanded'],
      [drop, mode === 'dropping'],
      [ask, mode === 'asking'],
    ] as const) {
      if (shown) layer.show(true, 1, CONTENT_IN_SPRING, CONTENT_SCALE_IN_SPRING);
      else layer.show(false, PANEL_HIDDEN_SCALE, CONTENT_OUT_SPRING);
    }
    untrack(animate);
  });

  function animate(): void {
    if (frameRequest) return;
    timestamps = [];
    frameRequest = requestAnimationFrame(tick);
  }

  $effect(() => {
    void concealed;
    untrack(() => updateRegion());
  });

  $effect(() => {
    ui.expanded = mode === 'expanded';
    untrack(() => announceIsland(ui.expanded));
  });

  let openTimer: ReturnType<typeof setTimeout> | undefined;
  let closeTimer: ReturnType<typeof setTimeout> | undefined;
  let hovering = false;
  /** Whether the pointer was at the very top of the screen when it was last seen. */
  let atEdge = false;

  // While a widget's text field has the keyboard the island stays open, even if the cursor
  // leaves; once the keyboard is released it closes unless the cursor is over it.
  $effect(() => {
    const held = keyboard.held;
    untrack(() => {
      clearTimeout(closeTimer);
      if (!held && !hovering && mode === 'expanded') {
        closeTimer = setTimeout(() => setMode('collapsed'), CLOSE_DELAY_MS);
      }
    });
  });

  function setMode(next: Mode): void {
    clearTimeout(openTimer);
    clearTimeout(closeTimer);
    peekAfterClose = false;
    // An agent's question that came up while the island was in use follows when it closes.
    if (next === 'collapsed' && agents.question && !asked) {
      showQuestion();
      return;
    }
    if (next === 'collapsed' && mode === 'expanded') agents.noticesSeen();
    if (next === 'collapsed' && mode !== 'collapsed') {
      tab = 'widgets';
      void keyboard.set(false);
      // "Hide after a delay": the panel closes into the mini island, which stays for the
      // configured time before going into the edge. "Hidden" goes straight into the edge.
      if (preferences.value.islandVisibility === 'autoHide') {
        peeking = true;
        clearTimeout(peekTimer);
        peekAfterClose = true;
      }
    }
    mode = next;
  }

  /** Whether the question that is open has been shown, and whether the user put it off; it then
   * waits behind a button in the panel. */
  let asked = false;
  let putOff = false;

  /** Shows an agent's question, for a while if the pointer never comes to it. */
  function showQuestion(): void {
    asked = true;
    putOff = false;
    setMode('asking');
    if (!hovering) closeTimer = setTimeout(() => setMode('collapsed'), QUESTION_CLOSE_DELAY_MS);
  }

  const questionOpen = $derived(agents.question !== null);
  $effect(() => {
    const open = questionOpen;
    untrack(() => {
      asked = putOff = false;
      if (open && mode === 'collapsed') showQuestion();
      else if (!open && mode === 'asking') setMode('collapsed');
    });
  });

  function answerLater(): void {
    putOff = true;
    setMode('expanded');
  }

  /** The user agreed to an agent's widget: opens the island with it in view. */
  async function showInstalled(widgetId: string): Promise<void> {
    tab = 'widgets';
    setMode('expanded');
    if (!hovering) closeTimer = setTimeout(() => setMode('collapsed'), SHORTCUT_CLOSE_DELAY_MS);
    // The widget comes in once the list of widgets has been read again.
    for (let tries = 0; tries < 40 && mode === 'expanded'; tries++) {
      const frame = widgetFrame(widgetId);
      if (frame) {
        // Its place in the row is known after the row has been laid out.
        await sleep(300);
        centre(frame);
        return;
      }
      await sleep(50);
    }
  }

  const sleep = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));
  const nextFrame = () => new Promise((resolve) => requestAnimationFrame(resolve));

  /** Scrolls the row of widgets so that this one is in the middle; returns the row and where it
   * was. */
  function centre(frame: HTMLElement): { row: HTMLElement; left: number } | null {
    const row = frame.closest<HTMLElement>('.row');
    if (!row) return null;
    const left = row.scrollLeft;
    const [outer, inner] = [row.getBoundingClientRect(), frame.getBoundingClientRect()];
    row.scrollLeft += inner.left + inner.width / 2 - (outer.left + outer.width / 2);
    return { row, left };
  }

  /** Set while the panel is laid out for a picture of a widget. */
  let staging = $state(false);
  const staged = $derived(staging && mode === 'collapsed');

  /**
   * Takes a picture of a widget for the AI agent that writes it (see
   * src-tauri/src/agents/picture.rs). With the island closed the user does not see it: the
   * panel is drawn below the input region, which also clips what gets on the screen.
   */
  async function photograph(widgetId: string, waitMs: number, token: number): Promise<void> {
    // A closing island still shows more than the mini island.
    for (let tries = 0; mode === 'collapsed' && frameRequest && tries < 120; tries++) await nextFrame();
    const inPlace = mode === 'expanded' && tab === 'widgets';
    if (!inPlace && mode !== 'collapsed') throw new Error(BUSY);
    const frame = widgetFrame(widgetId);
    if (!frame) throw new Error('the widget is not in the island; it may have been stopped, see widget_logs');

    let scrolled: ReturnType<typeof centre> = null;
    if (!inPlace) {
      staging = true;
      await settled();
      scrolled = centre(frame);
      pretendOpen(widgetId, true);
    }
    try {
      await sleep(waitMs);
      const contents = await inspectWidget(widgetId);
      await nextFrame();
      await nextFrame();
      if (inPlace ? mode !== 'expanded' || tab !== 'widgets' || !inView(frame) : !staged) throw new Error(BUSY);
      const { x, y, width, height } = frame.getBoundingClientRect();
      await invoke('agents_picture_take', {
        token,
        place: { x, y, width, height, pageWidth: window.innerWidth },
        contents,
      });
    } finally {
      if (!inPlace) {
        staging = false;
        if (scrolled) scrolled.row.scrollLeft = scrolled.left;
        pretendOpen(widgetId, false);
      }
    }
  }

  const BUSY = 'the user is using the island right now; try again in a minute';

  function inView(frame: HTMLElement): boolean {
    const row = frame.closest('.row')?.getBoundingClientRect();
    const box = frame.getBoundingClientRect();
    return !!row && box.left >= row.left && box.right <= row.right;
  }

  /** The island opens only once the cursor has stayed on it for the configured time; leaving
   * earlier cancels it, so passing over the top edge does not open it by accident. */
  function openSoon(): void {
    clearTimeout(openTimer);
    openTimer = setTimeout(() => {
      if (agents.question && !putOff) showQuestion();
      else setMode('expanded');
    }, preferences.value.openDelayMs);
  }

  /** Whether the pointer here opens the closed island. When the mini island makes way for the
   * mouse, only the very edge does, where there is little else to click, and a finger, which
   * touches what it means. A panel that is still closing is wanted back. */
  function opens(event: PointerEvent): boolean {
    return !preferences.value.makeWay || atEdge || event.pointerType === 'touch' || !isMini();
  }

  /** Whether the closed island is down to the mini island, or nearly. */
  const isMini = () => height.value < COLLAPSED_HEIGHT + 8;

  function pointerEnter(event: PointerEvent): void {
    hovering = true;
    atEdge = event.clientY < HOT_ZONE_HEIGHT;
    clearTimeout(closeTimer);
    if (mode === 'collapsed' && opens(event)) openSoon();
  }

  function pointerMove(event: PointerEvent): void {
    clearTimeout(closeTimer);
    const before = atEdge;
    atEdge = event.clientY < HOT_ZONE_HEIGHT;
    if (mode !== 'collapsed' || atEdge === before || !preferences.value.makeWay) return;
    if (atEdge) openSoon();
    else if (!opens(event)) clearTimeout(openTimer);
  }

  function pointerLeave(): void {
    hovering = atEdge = false;
    clearTimeout(openTimer);
    if (mode === 'asking' || (mode === 'expanded' && !keyboard.held)) closeTimer = setTimeout(() => setMode('collapsed'), CLOSE_DELAY_MS);
  }

  /** The island's shortcut opens and closes it. Opened that way it stays while the pointer is on
   * it and closes as usual when the pointer leaves; if the pointer never comes, it closes after
   * a while, so it does not keep covering the top of the screen. */
  function toggleFromShortcut(): void {
    if (mode === 'dropping') return;
    if (mode === 'expanded' || mode === 'asking') {
      setMode('collapsed');
      return;
    }
    setMode('expanded');
    if (!hovering) closeTimer = setTimeout(() => setMode('collapsed'), SHORTCUT_CLOSE_DELAY_MS);
  }

  function zoneAt(x: number, y: number): string | null {
    const element = document.elementFromPoint(x, y)?.closest<HTMLElement>('[data-drop-zone]');
    return element?.dataset.dropZone ?? null;
  }

  /** After a drag ends over the island no pointerenter fires, so close on a timer unless the
   * user moves inside the island. */
  function closeSoon(): void {
    clearTimeout(closeTimer);
    closeTimer = setTimeout(() => setMode('collapsed'), 1600);
  }

  onMount(() => {
    let stopListening = () => {};
    // Files dragged out of the tray pass over the island first; that is not a drop.
    void onFileDrag({
      enter: (_paths, x, y) => {
        if (fileTray.draggingOut) return;
        setMode('dropping');
        dropZone = zoneAt(x, y);
      },
      over: (x, y) => {
        if (fileTray.draggingOut) return;
        dropZone = zoneAt(x, y);
      },
      drop: (paths, x, y) => {
        if (fileTray.draggingOut) return;
        const zone = zoneAt(x, y) ?? dropZone;
        dropZone = null;
        if (zone === 'tray') {
          void fileTray.add(paths);
          eyes.react('joy');
          setMode('expanded');
          tab = 'tray';
          closeSoon();
        } else {
          setMode('collapsed');
        }
      },
      leave: () => {
        if (fileTray.draggingOut) return;
        dropZone = null;
        setMode('collapsed');
      },
    }).then((stop) => (stopListening = stop));

    let stopShortcut = () => {};
    void listen('hotkeys://toggle-island', toggleFromShortcut).then((stop) => (stopShortcut = stop));
    let stopMouse = () => {};
    void listen<boolean>(MOUSE_NEAR, (near) => (makingWay = near && makeWayZone !== null)).then((stop) => {
      stopMouse = stop;
      // The first answer may have come before anyone listened.
      watchMouse();
    });
    let stopPictures = () => {};
    void listen<{ widgetId: string; waitMs: number; token: number }>('agents://picture', ({ widgetId, waitMs, token }) => {
      photograph(widgetId, waitMs, token).catch((err) => {
        const reason = err instanceof Error ? err.message : String(err);
        invoke('agents_picture_refuse', { token, reason }).catch(() => {});
      });
    }).then((stop) => (stopPictures = stop));

    window.addEventListener('lizun:drag-out-finished', closeSoon);
    debug.setMode = setMode;
    debug.getMode = () => mode;
    return () => {
      stopListening();
      stopShortcut();
      stopMouse();
      stopPictures();
      window.removeEventListener('lizun:drag-out-finished', closeSoon);
    };
  });
</script>

<!-- The core fits the window to the primary monitor again when the displays or their scaling
     change; the input region is in physical pixels from the window's corner, so it is sent again. -->
<svelte:window onresize={updateRegion} />

<!-- Hover is tracked on a wrapper so that moving from the edge sensor into the growing island
     does not count as leaving. -->
<div
  class="hover-root"
  onpointerenter={pointerEnter}
  onpointerleave={pointerLeave}
  onpointermove={pointerMove}
  onpointerdown={() => {
    void keyboard.set(false);
    if (mode === 'collapsed') eyes.poke();
  }}
  role="region"
  aria-label="Lizun"
>
  {#if concealed}
    <div class="sensor" style:width="{PILL_WIDTH + 2 * HOVER_MARGIN}px" style:height="{HOT_ZONE_HEIGHT}px"></div>
  {/if}
  <div class="gap" bind:this={gap}></div>
  <div class="island" class:staged style:--stage-top="{STAGE_TOP}px" bind:this={island}>
    <div class="layer live" class:visible={mode === 'collapsed' && !concealed} bind:this={live.element}>
      <LiveActivity active={mode === 'collapsed' && !concealed} bind:width={capsuleWidth} />
      {#if agents.question || (agents.notices.length && !agents.announced)}<span class="waiting"></span>{/if}
    </div>
    <div
      class="layer centered panel"
      class:visible={mode === 'expanded'}
      bind:this={panel.element}
      bind:clientWidth={panelSize.width}
      bind:clientHeight={panelSize.height}
    >
      <Panel bind:tab onquestion={showQuestion} />
    </div>
    <div class="layer centered" class:visible={mode === 'dropping'} bind:this={drop.element}>
      <DropZones active={dropZone} />
    </div>
    <div
      class="layer centered"
      class:visible={mode === 'asking'}
      bind:this={ask.element}
      bind:clientWidth={questionSize.width}
      bind:clientHeight={questionSize.height}
    >
      {#if agents.question}
        <AgentQuestion
          question={agents.question}
          visible={mode === 'asking'}
          oninstalled={showInstalled}
          onlater={answerLater}
        />
      {/if}
    </div>
  </div>
</div>

<style>
  .hover-root {
    display: contents;
  }

  .sensor,
  .gap {
    position: absolute;
    top: 0;
    left: 50%;
    translate: -50% 0;
  }

  .island {
    position: absolute;
    top: 0;
    left: 50%;
    translate: -50% 0;
    width: 200px;
    height: 0;
    overflow: hidden;
    background: var(--island-bg);
    border-radius: 0 0 12px 12px;
    box-shadow: 0 14px 34px rgba(0, 0, 0, var(--shadow-alpha, 0));
  }

  /* Opacity, blur and scale are driven by springs in the script. */
  .layer {
    position: absolute;
    top: 0;
    opacity: 0;
    pointer-events: none;
    transform-origin: top center;
  }

  .layer.visible {
    pointer-events: auto;
  }

  .layer.live {
    left: 0;
    right: 0;
    height: 32px;
  }

  /* An agent waits for an answer or has said something the user has not seen. */
  .waiting {
    position: absolute;
    top: 13px;
    right: 11px;
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: var(--accent);
  }

  /* The panel as if the island were open, for a picture; the springs set the other values. */
  .staged {
    overflow: visible;
  }

  .staged .panel {
    top: var(--stage-top);
    opacity: 1 !important;
    filter: none !important;
    scale: 1 !important;
  }

  .layer.centered {
    left: 50%;
    translate: -50% 0;
    width: max-content;
  }
</style>
