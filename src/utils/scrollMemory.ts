import type { EditorMode } from '../stores/uiStore'

/**
 * Reading position per open document, kept outside the zustand stores on
 * purpose: scroll fires at display rate and a reactive map would re-render the
 * tree on every tick.
 *
 * Keyed by document ref id AND view mode, because preview / edit / source each
 * have their own scroll height. Entries outlive `closeDocument`, so reopening a
 * file lands back where you left it.
 */
const offsets = new Map<string, number>()

export function scrollMemoryKey(refId: string, mode: EditorMode): string {
  return `${refId}:${mode}`
}

export function rememberScroll(key: string, top: number): void {
  offsets.set(key, top)
}

export function recallScroll(key: string): number {
  return offsets.get(key) ?? 0
}

/** Snapshot for persistence (View ▸ restore last session). */
export function snapshotScrolls(): Record<string, number> {
  return Object.fromEntries(offsets)
}

/**
 * Seed offsets saved by a previous run. Existing entries win: a document the
 * user already scrolled in this session must not be dragged back to an older
 * position by the restore.
 */
export function seedScrolls(saved: Record<string, number>): void {
  for (const [key, top] of Object.entries(saved)) {
    if (!offsets.has(key)) offsets.set(key, top)
  }
}
