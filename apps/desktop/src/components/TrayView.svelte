<script lang="ts">
  import Check from 'phosphor-svelte/lib/Check';
  import FileText from 'phosphor-svelte/lib/FileText';
  import Tray from 'phosphor-svelte/lib/Tray';
  import X from 'phosphor-svelte/lib/X';
  import { fileTray, type TrayFile } from '../lib/fileTray.svelte';
  import { t } from '../lib/i18n.svelte';

  let { width }: { width: number } = $props();
  let broken = $state<Record<string, boolean>>({});
  let tray = $state<HTMLElement>();

  /** A press that moves this many pixels is a drag, not a click. */
  const DRAG_DISTANCE = 5;

  /** Finder-style middle ellipsis: "Emeral…om.png". */
  function shortName(name: string, max = 18): string {
    if (name.length <= max) return name;
    const keep = max - 1;
    return `${name.slice(0, Math.ceil(keep / 2))}…${name.slice(name.length - Math.floor(keep / 2))}`;
  }

  function showPreview(file: TrayFile): boolean {
    return Boolean(file.preview) && !broken[file.path];
  }

  // A click selects a file or lets it go; the island has no keyboard focus, so picking several
  // files must not need Ctrl. Shift picks everything since the last clicked file. A press that
  // moves starts a system drag of the file, or of the whole selection the file is part of.
  let pressed: { file: TrayFile; x: number; y: number } | null = null;
  let anchor: string | null = null;

  function press(event: PointerEvent, file: TrayFile): void {
    if (event.button !== 0 || (event.target as Element).closest('.remove')) return;
    pressed = { file, x: event.clientX, y: event.clientY };
  }

  function select(file: TrayFile, range: boolean): void {
    const from = fileTray.files.findIndex((other) => other.path === anchor);
    const to = fileTray.files.indexOf(file);
    if (range && from >= 0) {
      for (const other of fileTray.files.slice(Math.min(from, to), Math.max(from, to) + 1)) fileTray.selected.add(other.path);
    } else {
      fileTray.toggle(file.path);
    }
    anchor = file.path;
  }

  function selectWithKey(event: KeyboardEvent, file: TrayFile): void {
    if (event.target !== event.currentTarget || (event.key !== ' ' && event.key !== 'Enter')) return;
    event.preventDefault();
    select(file, event.shiftKey);
  }

  /** A frame drawn from an empty place, in pixels from the tray's scrolled content. */
  let frame = $state<{ x: number; y: number; toX: number; toY: number } | null>(null);
  /** What was selected before the frame; the frame adds to it. */
  let before: string[] = [];

  function inTray(event: PointerEvent): { x: number; y: number } {
    const box = tray!.getBoundingClientRect();
    return { x: event.clientX - box.left - tray!.clientLeft + tray!.scrollLeft, y: event.clientY - box.top - tray!.clientTop };
  }

  function startFrame(event: PointerEvent): void {
    if (event.button !== 0 || event.target !== tray || !fileTray.files.length) return;
    tray!.setPointerCapture(event.pointerId);
    const { x, y } = inTray(event);
    before = event.ctrlKey || event.shiftKey ? [...fileTray.selected] : [];
    if (!before.length) fileTray.selected.clear();
    frame = { x, y, toX: x, toY: y };
  }

  function moveFrame(event: PointerEvent): void {
    if (!frame || !tray) return;
    const { x, y } = inTray(event);
    frame.toX = Math.max(0, Math.min(tray.scrollWidth, x));
    frame.toY = Math.max(0, Math.min(tray.clientHeight, y));
    const [left, right] = [Math.min(frame.x, frame.toX), Math.max(frame.x, frame.toX)];
    const [top, bottom] = [Math.min(frame.y, frame.toY), Math.max(frame.y, frame.toY)];
    const selected = new Set(before);
    for (const element of tray.querySelectorAll<HTMLElement>('.file')) {
      const { offsetLeft: x0, offsetTop: y0, offsetWidth: w, offsetHeight: h } = element;
      if (x0 < right && x0 + w > left && y0 < bottom && y0 + h > top) selected.add(element.dataset.path!);
    }
    for (const path of fileTray.selected) if (!selected.has(path)) fileTray.selected.delete(path);
    for (const path of selected) fileTray.selected.add(path);
  }

  function pointerMove(event: PointerEvent): void {
    if (!pressed) return;
    if (!(event.buttons & 1)) {
      pressed = null;
      return;
    }
    if (Math.hypot(event.clientX - pressed.x, event.clientY - pressed.y) < DRAG_DISTANCE) return;
    const { file } = pressed;
    pressed = null;
    void fileTray
      .dragOut(fileTray.draggedWith(file))
      .then(() => window.dispatchEvent(new Event('lizun:drag-out-finished')));
  }

  function pointerUp(event: PointerEvent): void {
    if (pressed && event.button === 0) select(pressed.file, event.shiftKey);
    pressed = null;
  }

  /** The wheel scrolls the files sideways when they do not fit. */
  function wheel(event: WheelEvent): void {
    if (!tray || Math.abs(event.deltaY) <= Math.abs(event.deltaX)) return;
    event.preventDefault();
    tray.scrollLeft += event.deltaY;
  }
</script>

<svelte:window onpointermove={pointerMove} onpointerup={pointerUp} onpointercancel={() => (pressed = null)} />

<div
  class="tray"
  role="listbox"
  aria-multiselectable="true"
  aria-label={t('island.dropTray')}
  tabindex="-1"
  style:width={width ? `${width}px` : null}
  bind:this={tray}
  onpointerdown={startFrame}
  onpointermove={moveFrame}
  onpointerup={() => (frame = null)}
  onpointercancel={() => (frame = null)}
  onlostpointercapture={() => (frame = null)}
  onwheel={wheel}
>
  {#each fileTray.files as file (file.path)}
    {@const selected = fileTray.selected.has(file.path)}
    <div
      class="file"
      class:selected
      data-path={file.path}
      title={file.path}
      role="option"
      aria-selected={selected}
      tabindex="0"
      onpointerdown={(event) => press(event, file)}
      onkeydown={(event) => selectWithKey(event, file)}
      ondragstart={(event) => event.preventDefault()}
    >
      <div class="thumb">
        {#if showPreview(file)}
          <img src={file.preview} alt="" draggable="false" onerror={() => (broken[file.path] = true)} />
        {:else}
          <FileText size={34} weight="fill" />
          {#if file.extension}<span class="ext">{file.extension}</span>{/if}
        {/if}
      </div>
      <span class="name">{shortName(file.name)}</span>
      <span class="mark" aria-hidden="true">{#if selected}<Check size={10} weight="bold" />{/if}</span>
      <button class="remove" title={t('island.removeFromTray')} onclick={() => fileTray.remove(file.path)}>
        <X size={9} weight="bold" />
      </button>
    </div>
  {:else}
    <div class="hint">
      <Tray size={22} weight="fill" />
      <span>{t('island.trayEmpty')}</span>
    </div>
  {/each}
  {#if frame}
    <div
      class="frame"
      style:left="{Math.min(frame.x, frame.toX)}px"
      style:top="{Math.min(frame.y, frame.toY)}px"
      style:width="{Math.abs(frame.toX - frame.x)}px"
      style:height="{Math.abs(frame.toY - frame.y)}px"
    ></div>
  {/if}
</div>

<style>
  .tray {
    position: relative;
    display: flex;
    align-items: flex-start;
    gap: 6px;
    min-width: 560px;
    height: 164px;
    padding: 12px;
    box-sizing: border-box;
    overflow-x: auto;
    overflow-y: hidden;
    scrollbar-width: none;
    border: 1.5px dashed rgba(255, 255, 255, 0.2);
    border-radius: 18px;
    outline: none;
  }

  .file {
    position: relative;
    flex: none;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 6px;
    width: 82px;
    padding: 6px 0;
    border-radius: 10px;
    outline: none;
  }

  .file:hover,
  .file:focus-visible {
    background: rgba(255, 255, 255, 0.05);
  }

  .file.selected {
    background: rgba(10, 132, 255, 0.22);
    box-shadow: inset 0 0 0 1px rgba(10, 132, 255, 0.55);
  }

  .thumb {
    position: relative;
    display: grid;
    place-items: center;
    width: 56px;
    height: 56px;
    color: var(--text-secondary);
  }

  .thumb img {
    -webkit-user-drag: none;
    max-width: 56px;
    max-height: 56px;
    border-radius: 4px;
    box-shadow: 0 0 0 1.5px rgba(255, 255, 255, 0.85);
  }

  .ext {
    position: absolute;
    bottom: 6px;
    padding: 0 4px;
    border-radius: 3px;
    font-size: 8.5px;
    font-weight: 700;
    text-transform: uppercase;
    background: var(--accent);
    color: white;
  }

  .name {
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
    padding: 0 4px;
    font-size: 11.5px;
    line-height: 1.25;
    text-align: center;
    overflow-wrap: anywhere;
  }

  /* An empty circle on the file under the pointer shows that files can be picked. */
  .mark {
    position: absolute;
    top: 4px;
    left: 5px;
    display: none;
    place-items: center;
    width: 16px;
    height: 16px;
    box-sizing: border-box;
    border-radius: 8px;
    border: 1.5px solid rgba(255, 255, 255, 0.6);
    background: rgba(0, 0, 0, 0.45);
    color: white;
  }

  .file:hover .mark,
  .selected .mark {
    display: grid;
  }

  .selected .mark {
    border-color: transparent;
    background: var(--accent);
  }

  .remove {
    position: absolute;
    top: 4px;
    right: 5px;
    display: none;
    place-items: center;
    width: 16px;
    height: 16px;
    border-radius: 8px;
    background: var(--card-raised);
    color: var(--text);
  }

  .file:hover .remove {
    display: grid;
  }

  .frame {
    position: absolute;
    border-radius: 3px;
    background: rgba(10, 132, 255, 0.18);
    box-shadow: inset 0 0 0 1px rgba(10, 132, 255, 0.8);
    pointer-events: none;
  }

  .hint {
    margin: auto;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 8px;
    font-size: 13px;
    color: var(--text-secondary);
  }
</style>
