import { useEffect, useLayoutEffect, useRef, useState } from 'react'
import { EditorView } from 'codemirror'
import type { EditorMode } from '../../stores/uiStore'
import { sectionLevel } from '../../utils/markdownHeadings'
import { markdownTask } from '../../utils/markdownTask'

interface Heading {
  level: number
  text: string
  line?: number
  node?: HTMLElement
}

const ROW_HEIGHT = 26
const OVERSCAN = 6

export function TocPanel({ source, mode }: { source?: string; mode: EditorMode }): JSX.Element {
  const [loading, setLoading] = useState(source !== undefined)
  const [failed, setFailed] = useState(false)
  const initial = useRef(true)
  const markdown = mode === 'edit' ? undefined : source
  const [headings, setHeadings] = useState<Heading[]>([])
  const [active, setActive] = useState(-1)
  const [top, setTop] = useState(0)
  const [height, setHeight] = useState(800)
  const list = useRef<HTMLDivElement>(null)
  const jump = useRef<(index: number) => void>(() => {})

  useEffect(() => {
    const holder = document.querySelector<HTMLElement>('[data-editor-pane] [data-editor-scroll]')
    if (!holder) return
    const view = mode === 'source' ? EditorView.findFromDOM(holder) : null
    const scroller = view?.scrollDOM ?? holder
    const task = new AbortController()
    const nodes = new Map<number, HTMLElement>()
    let entries: Heading[] = []
    let frame = 0
    let timer: ReturnType<typeof setTimeout>
    let pendingJump: number | undefined
    let clickedUntil = 0

    const unlock = (): void => {
      pendingJump = undefined
      clickedUntil = 0
    }

    function nodeFor(entry: Heading): HTMLElement | undefined {
      return entry.node ?? (entry.line !== undefined ? nodes.get(entry.line) : undefined)
    }

    // A click can arrive before the preview has appended its target. Keep the
    // latest request until its block arrives, unless the reader scrolls away.
    function applyJump(): void {
      if (pendingJump === undefined) return
      const entry = entries[pendingJump]
      if (view && entry.line !== undefined && entry.line < view.state.doc.lines) {
        const pos = view.state.doc.line(entry.line + 1).from
        view.dispatch({ effects: EditorView.scrollIntoView(pos, { y: 'start', yMargin: 16 }) })
      } else {
        const node = nodeFor(entry)
        if (!node?.isConnected) {
          if (!scroller.hasAttribute('aria-busy')) unlock()
          return
        }
        const top =
          scroller.scrollTop +
          node.getBoundingClientRect().top -
          scroller.getBoundingClientRect().top -
          16
        if (
          scroller.hasAttribute('aria-busy') &&
          top > scroller.scrollHeight - scroller.clientHeight
        )
          return
        scroller.scrollTop = top
      }
      pendingJump = undefined
      clickedUntil = performance.now() + 150
    }

    function pickActive(): void {
      frame = 0
      if (!entries.length || performance.now() < clickedUntil) return
      if (pendingJump !== undefined) {
        applyJump()
        return
      }
      const y = scroller.getBoundingClientRect().top + 24
      const line = view
        ? view.state.doc.lineAt(view.lineBlockAtHeight(y - view.documentTop).from).number - 1
        : 0
      let lo = 0
      let hi = entries.length
      while (lo < hi) {
        const mid = (lo + hi) >>> 1
        const entry = entries[mid]
        const before = view
          ? (entry.line ?? 0) <= line
          : (nodeFor(entry)?.getBoundingClientRect().top ?? Infinity) <= y
        if (before) lo = mid + 1
        else hi = mid
      }
      const atEnd =
        !scroller.hasAttribute('aria-busy') &&
        scroller.scrollTop > 0 &&
        scroller.scrollTop + scroller.clientHeight >= scroller.scrollHeight - 1
      setActive(atEnd ? entries.length - 1 : Math.max(0, lo - 1))
    }

    function schedule(): void {
      if (!frame) frame = requestAnimationFrame(pickActive)
    }

    function update(next: Heading[]): void {
      if (task.signal.aborted) return
      entries = next
      setHeadings(next)
      setFailed(false)
      setLoading(false)
      if (!next.length) setActive(-1)
      schedule()
    }

    function readEdited(): void {
      const body = scroller.querySelector('.ProseMirror')
      if (!body) return
      const headings: Heading[] = []
      for (const node of body.querySelectorAll<HTMLElement>('h1,h2,h3,h4,h5,h6')) {
        const text = node.textContent?.trim() ?? ''
        const level = sectionLevel(text)
        if (level) headings.push({ node, level, text })
      }
      update(headings)
    }

    function indexNodes(batch: NodeListOf<HTMLElement>): void {
      for (const node of batch) {
        if (/^H[1-6]$/.test(node.tagName)) nodes.set(Number(node.dataset.headingLine), node)
      }
      if (pendingJump !== undefined) schedule()
    }

    function indexBatch(event: Event): void {
      indexNodes((event as CustomEvent<NodeListOf<HTMLElement>>).detail)
    }

    const changes = new MutationObserver(() => {
      clearTimeout(timer)
      timer = setTimeout(readEdited, 80)
    })

    if (mode === 'edit') {
      changes.observe(holder, { subtree: true, childList: true, characterData: true })
      timer = setTimeout(readEdited, 0)
    } else if (markdown !== undefined) {
      if (mode === 'preview') {
        // Cover reopening the sidebar during or after a render.
        indexNodes(holder.querySelectorAll<HTMLElement>('[data-heading-line]'))
        holder.addEventListener('preview-batch', indexBatch)
        holder.addEventListener('preview-ready', schedule)
      }
      const parse = async (): Promise<void> => {
        try {
          update(await markdownTask(markdown, true, task.signal))
        } catch (error) {
          if (task.signal.aborted) return
          console.error('Failed to load outline', error)
          setFailed(true)
          setLoading(false)
        }
      }
      if (initial.current || mode === 'preview') void parse()
      else timer = setTimeout(parse, 120)
      initial.current = false
    }

    jump.current = (index) => {
      if (!entries[index]) return
      scroller.dispatchEvent(new Event('outline-jump', { bubbles: true }))
      clickedUntil = 0
      pendingJump = index
      setActive(index)
      applyJump()
    }

    const resize = new ResizeObserver(schedule)
    resize.observe(scroller)
    scroller.addEventListener('load', schedule, true)
    scroller.addEventListener('wheel', unlock, { passive: true })
    scroller.addEventListener('pointerdown', unlock)
    scroller.addEventListener('keydown', unlock)
    scroller.addEventListener('outline-jump', unlock)
    scroller.addEventListener('scroll', schedule, { passive: true })
    return () => {
      task.abort()
      clearTimeout(timer)
      cancelAnimationFrame(frame)
      changes.disconnect()
      resize.disconnect()
      holder.removeEventListener('preview-batch', indexBatch)
      holder.removeEventListener('preview-ready', schedule)
      scroller.removeEventListener('load', schedule, true)
      scroller.removeEventListener('wheel', unlock)
      scroller.removeEventListener('pointerdown', unlock)
      scroller.removeEventListener('keydown', unlock)
      scroller.removeEventListener('outline-jump', unlock)
      scroller.removeEventListener('scroll', schedule)
    }
  }, [mode, markdown])

  useEffect(() => {
    const el = list.current
    if (!el) return
    const resize = new ResizeObserver(() => setHeight(el.clientHeight))
    resize.observe(el)
    return () => resize.disconnect()
  }, [])

  useLayoutEffect(() => {
    const el = list.current
    if (!el || active < 0) return
    const y = active * ROW_HEIGHT
    if (y < el.scrollTop || y + ROW_HEIGHT > el.scrollTop + el.clientHeight) {
      el.scrollTop = y - (el.clientHeight - ROW_HEIGHT) / 2
      setTop(el.scrollTop)
    }
  }, [active, height])

  // Only mount visible rows, including when the outline has thousands of headings.
  const start = Math.max(0, Math.floor(top / ROW_HEIGHT) - OVERSCAN)
  const end = Math.ceil((top + height) / ROW_HEIGHT) + OVERSCAN
  return (
    <div className="flex h-full min-h-0 flex-col p-3">
      <div className="mb-2 text-xs font-semibold uppercase tracking-wider text-neutral-500 dark:text-neutral-400">
        Outline{' '}
        {headings.length > 0 && <span className="ml-1 tabular-nums">{headings.length}</span>}
      </div>
      <div
        ref={list}
        className="min-h-0 flex-1 overflow-auto"
        onScroll={(event) => setTop(event.currentTarget.scrollTop)}
      >
        {!headings.length && (
          <div role="status" className="text-xs text-neutral-500 dark:text-neutral-400">
            {loading ? 'Loading outline…' : failed ? 'Outline unavailable' : 'No numbered headings'}
          </div>
        )}
        <ul
          style={{
            height: headings.length * ROW_HEIGHT,
            paddingTop: Math.min(start, headings.length) * ROW_HEIGHT
          }}
        >
          {headings.slice(start, end).map(({ text, level }, offset) => {
            const index = start + offset
            return (
              <li key={index} style={{ height: ROW_HEIGHT, paddingLeft: (level - 1) * 12 }}>
                <button
                  onClick={() => jump.current(index)}
                  aria-current={index === active ? 'location' : undefined}
                  className="w-full truncate text-left text-xs text-neutral-700 hover:text-blue-600 aria-[current=location]:font-semibold aria-[current=location]:text-blue-600 dark:text-neutral-300 dark:hover:text-blue-400 dark:aria-[current=location]:text-blue-400"
                  title={text}
                >
                  {text || '(Untitled)'}
                </button>
              </li>
            )
          })}
        </ul>
      </div>
    </div>
  )
}
