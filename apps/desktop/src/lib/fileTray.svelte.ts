import { startDrag } from '@crabnebula/tauri-plugin-drag';
import { SvelteSet } from 'svelte/reactivity';
import { fileUrl, invoke, isTauri } from './platform';

const STORAGE_KEY = 'lizun.fileTray';
const IMAGE_EXTENSIONS = new Set(['png', 'jpg', 'jpeg', 'gif', 'webp', 'bmp', 'svg', 'avif']);

export interface TrayFile {
  path: string;
  name: string;
  extension: string;
  preview: string | null;
}

/** Files dropped onto the island. Only paths are kept; the files stay where they are. */
class FileTray {
  files = $state<TrayFile[]>([]);
  /** True while a file is being dragged out, so the island ignores its own drag. */
  draggingOut = false;

  /** Paths of the files picked to be dragged out or removed together. */
  readonly selected = new SvelteSet<string>();

  /** What a drag that starts on `file` takes along: the whole selection when the file is part
   * of it, otherwise just that file. */
  draggedWith(file: TrayFile): TrayFile[] {
    return this.selected.has(file.path) ? this.files.filter((other) => this.selected.has(other.path)) : [file];
  }

  /** Starts a system drag of the files, so they can be dropped into any app. */
  async dragOut(files: TrayFile[]): Promise<void> {
    if (!isTauri || this.draggingOut) return;
    this.draggingOut = true;
    try {
      const existing = new Set(await invoke<string[]>('file_tray_existing', { paths: files.map((file) => file.path) }));
      const present = files.filter((file) => existing.has(file.path));
      if (!present.length) return;
      let dropped = false;
      await startDrag(
        { item: present.map((file) => file.path), icon: await dragIcon(present), mode: 'copy' },
        ({ result }) => (dropped = result === 'Dropped'),
      );
      // The files are where they were headed; a cancelled drag keeps the selection for another try.
      if (dropped) for (const file of files) this.selected.delete(file.path);
    } catch (err) {
      console.warn('drag out failed', err);
    } finally {
      this.draggingOut = false;
    }
  }

  async restore(): Promise<void> {
    let saved: string[] = [];
    try {
      saved = JSON.parse(localStorage.getItem(STORAGE_KEY) ?? '[]');
    } catch {
      saved = [];
    }
    if (saved.length) await this.add(saved);
  }

  async add(paths: string[]): Promise<void> {
    const fresh = [...new Set(paths)].filter((path) => !this.files.some((file) => file.path === path));
    if (!fresh.length) return;
    await invoke('file_tray_allow', { paths: fresh });
    this.files = [...this.files, ...fresh.map(describeFile)];
    this.#save();
  }

  remove(path: string): void {
    this.files = this.files.filter((file) => file.path !== path);
    this.selected.delete(path);
    this.#save();
  }

  removeSelected(): void {
    this.files = this.files.filter((file) => !this.selected.has(file.path));
    this.selected.clear();
    this.#save();
  }

  toggle(path: string): void {
    if (!this.selected.delete(path)) this.selected.add(path);
  }

  selectAll(): void {
    for (const file of this.files) this.selected.add(file.path);
  }

  #save(): void {
    try {
      localStorage.setItem(STORAGE_KEY, JSON.stringify(this.files.map((file) => file.path)));
    } catch {
      // Storage can be unavailable; the tray then simply does not survive a restart.
    }
  }
}

/** PNG shown under the cursor while dragging: the first file, on a stack and with a count when
 * there are several. */
async function dragIcon(files: TrayFile[]): Promise<string> {
  const several = files.length > 1;
  const canvas = document.createElement('canvas');
  canvas.width = canvas.height = several ? 80 : 64;
  const ctx = canvas.getContext('2d')!;
  if (several) {
    // Cards peeking out from behind the first file, and room for the count in the corner.
    ctx.translate(0, 8);
    ctx.fillStyle = '#4a4950';
    for (const offset of files.length > 2 ? [8, 4] : [4]) {
      ctx.beginPath();
      ctx.roundRect(8 + offset, 2 + offset, 48, 60, 8);
      ctx.fill();
    }
  }
  await drawFile(ctx, files[0]);
  if (several) {
    const count = String(files.length);
    ctx.font = 'bold 13px sans-serif';
    const width = Math.max(22, ctx.measureText(count).width + 12);
    ctx.fillStyle = '#0a84ff';
    ctx.beginPath();
    ctx.roundRect(78 - width, -8, width, 22, 11);
    ctx.fill();
    ctx.fillStyle = '#fff';
    ctx.textAlign = 'center';
    ctx.textBaseline = 'middle';
    ctx.fillText(count, 78 - width / 2, 3.5);
  }
  return canvas.toDataURL('image/png');
}

/** Draws the picture itself, or a labelled file card, into a 64 px square. */
async function drawFile(ctx: CanvasRenderingContext2D, file: TrayFile): Promise<void> {
  const size = 64;
  if (file.preview) {
    try {
      // Drawing an <img> from the asset origin would taint the canvas; a fetched blob does not.
      const bitmap = await createImageBitmap(await (await fetch(file.preview)).blob());
      const scale = Math.min(size / bitmap.width, size / bitmap.height);
      const w = bitmap.width * scale;
      const h = bitmap.height * scale;
      ctx.drawImage(bitmap, (size - w) / 2, (size - h) / 2, w, h);
      bitmap.close();
      return;
    } catch {
      // Fall through to the generic card.
    }
  }
  ctx.fillStyle = '#26252a';
  ctx.beginPath();
  ctx.roundRect(8, 2, 48, 60, 8);
  ctx.fill();
  ctx.fillStyle = '#0a84ff';
  ctx.font = 'bold 13px sans-serif';
  ctx.textAlign = 'center';
  ctx.fillText((file.extension || 'file').slice(0, 4).toUpperCase(), size / 2, 38);
}

/** Name, extension and, for pictures, the preview URL of a file the backend has allowed. */
export function describeFile(path: string): TrayFile {
  const name = path.split(/[\\/]/).pop() || path;
  const dot = name.lastIndexOf('.');
  const extension = dot > 0 ? name.slice(dot + 1).toLowerCase() : '';
  return { path, name, extension, preview: IMAGE_EXTENSIONS.has(extension) ? fileUrl(path) : null };
}

export const fileTray = new FileTray();
