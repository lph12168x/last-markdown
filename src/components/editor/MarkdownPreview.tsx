import { filterContentsLists } from '../../utils/previewContents'
import { markdownTask } from '../../utils/markdownTask'
import { useEffect, useRef } from 'react'
import DOMPurify from 'dompurify'
import mermaid from 'mermaid'
import type { FileRef } from '../../types/file'
import { fileSystemClient } from '../../services/fileSystemClient'
import '../../styles/markdown-preview.css'
import type { FindController } from './FindBar'

interface MarkdownPreviewProps {
  content: string
  baseRef?: FileRef
  /**
   * Called once when the preview is ready with a `FindController` backed
   * by a DOM walker that wraps matches in `<span class="editor-find-match">`.
   * The FindBar calls these methods to drive in-document search.
   */
  onFindController?: (controller: FindController) => void
}

mermaid.initialize({
  startOnLoad: false,
  securityLevel: 'strict',
  theme: 'default',
  htmlLabels: false
})

const SVG_MAX_SIZE = 1024 * 1024 // 1 MiB

function sanitizeHtml(html: string): DocumentFragment {
  return DOMPurify.sanitize(html, {
    RETURN_DOM_FRAGMENT: true,
    ADD_TAGS: [
      'svg',
      'g',
      'defs',
      'marker',
      'rect',
      'circle',
      'ellipse',
      'line',
      'polyline',
      'polygon',
      'path',
      'text',
      'textPath',
      'tspan',
      'use',
      'foreignObject',
      'title',
      'desc',
      'style'
    ],
    ADD_ATTR: [
      'xmlns',
      'xmlns:xlink',
      'viewBox',
      'class',
      'style',
      'id',
      'transform',
      'fill',
      'stroke',
      'stroke-width',
      'stroke-linecap',
      'stroke-linejoin',
      'stroke-dasharray',
      'marker-end',
      'marker-start',
      'd',
      'x',
      'y',
      'x1',
      'y1',
      'x2',
      'y2',
      'cx',
      'cy',
      'r',
      'rx',
      'ry',
      'points',
      'width',
      'height',
      'text-anchor',
      'dominant-baseline',
      'font-size',
      'font-family',
      'font-weight',
      'fill-opacity',
      'stroke-opacity',
      'dy'
    ],
    // Keep '-' last in both classes so the slash in images/foo.png is a delimiter.
    ALLOWED_URI_REGEXP:
      /^(?:(?:(?:f|ht)tps?|mailto|tel|callto|cid|xmpp|xxx|data):|[^a-z]|[a-z+.-]+(?:[^a-z+.:-]|$))/i,
    // Mark SVG `d` (path data) as URI-safe so DOMPurify does not reject it
    // through the URL regex. Without this, mermaid/flowchart edge paths lose
    // their `d` attribute during sanitize and the connectors disappear.
    ADD_URI_SAFE_ATTR: ['d']
  })
}

function resolveImagePath(src: string, baseRef?: FileRef): string | null {
  if (!baseRef) return null
  if (/^(https?:|data:|file:|\/)/i.test(src)) return null

  const isAbsoluteUnix = baseRef.path.startsWith('/')
  const separator = baseRef.type === 'ssh' ? '/' : /[/\\]/
  const baseParts = baseRef.path.split(separator).filter((part) => part.length > 0)
  baseParts.pop() // remove file name, keep directory

  // Windows absolute drive handling
  if (baseParts[0] && /^[a-zA-Z]:$/.test(baseParts[0])) {
    return `${baseParts[0]}\\${[...baseParts.slice(1), ...src.split(/[/\\]/).filter(Boolean)].join('\\')}`
  }

  const relativeParts = src.split('/').filter((part) => part.length > 0)
  const resolved = [...baseParts, ...relativeParts]
  return baseRef.type === 'ssh' || isAbsoluteUnix ? '/' + resolved.join('/') : resolved.join('/')
}

async function renderMermaidBlocks(container: HTMLElement, signal: AbortSignal): Promise<void> {
  const blocks = container.querySelectorAll('pre code.language-mermaid')
  for (let i = 0; i < blocks.length; i++) {
    if (signal.aborted) return
    const block = blocks[i]
    const code = block.textContent || ''
    const id = `mermaid-${Date.now()}-${i}`
    try {
      const { svg } = await mermaid.render(id, code)
      const wrapper = document.createElement('div')
      wrapper.className = 'mermaid-diagram my-4 flex justify-center'
      wrapper.innerHTML = svg
      const pre = block.closest('pre')
      if (pre && pre.parentNode) {
        pre.parentNode.replaceChild(wrapper, pre)
      }
    } catch (err) {
      console.error('Failed to render mermaid diagram:', err)
      const errorDiv = document.createElement('div')
      errorDiv.className =
        'my-2 rounded border border-red-800 bg-red-900/20 p-2 text-xs text-red-400'
      errorDiv.textContent = 'Failed to render Mermaid diagram'
      const pre = block.closest('pre')
      if (pre && pre.parentNode) {
        pre.parentNode.replaceChild(errorDiv, pre)
      }
    }
  }
}

// Keep file IPC out of the rendering loop. A manual can refer to hundreds of
// SFTP images. Observe only placeholders and discard queued work on fast scroll.
function previewImages(root: HTMLElement, signal: AbortSignal, baseRef?: FileRef) {
  const refs = new WeakMap<HTMLImageElement, FileRef>()
  const pending = new Set<HTMLImageElement>()
  let running = 0

  async function load(img: HTMLImageElement, ref: FileRef): Promise<void> {
    try {
      if (ref.path.toLowerCase().endsWith('.svg')) {
        const source = await fileSystemClient.readFile(ref)
        if (signal.aborted || source.length > SVG_MAX_SIZE) return
        const svg = sanitizeHtml(source).querySelector('svg')
        if (svg) {
          svg.setAttribute('class', 'max-w-full h-auto')
          img.replaceWith(svg)
        }
      } else {
        const url = await fileSystemClient.readFileAsDataUrl(ref)
        if (signal.aborted) return
        img.decoding = 'async'
        img.src = url
        await img.decode()
      }
    } catch (err) {
      if (!signal.aborted) console.error('Failed to load image', ref.path, err)
    } finally {
      img.classList.remove('pending-image')
    }
  }

  function drain(): void {
    while (!signal.aborted && running < 4 && pending.size) {
      const img = pending.values().next().value!
      pending.delete(img)
      observer.unobserve(img)
      const ref = refs.get(img)
      if (!ref || !img.isConnected) continue
      running++
      void load(img, ref).finally(() => {
        running--
        drain()
      })
    }
  }

  const observer = new IntersectionObserver((entries) => {
    for (const entry of entries) {
      const img = entry.target as HTMLImageElement
      if (entry.isIntersecting) pending.add(img)
      else pending.delete(img)
    }
    drain()
  }, { root, rootMargin: '1000px 0px' })

  signal.addEventListener('abort', () => {
    observer.disconnect()
    pending.clear()
  }, { once: true })

  return (fragment: DocumentFragment): void => {
    if (!baseRef) return
    for (const img of fragment.querySelectorAll('img')) {
      const src = img.getAttribute('src')
      const path = src && resolveImagePath(src, baseRef)
      if (!path) continue
      refs.set(img, {
        ...baseRef, path, name: path.split(/[/\\]/).pop() || path,
        id: baseRef.rootId + ':' + path, isDirectory: false
      })
      // Remove the relative URL before attaching to avoid a request relative
      // to the application's own file:// URL.
      img.removeAttribute('src')
      img.classList.add('pending-image')
      observer.observe(img)
    }
  }
}

export function MarkdownPreview({ content, baseRef, onFindController }: MarkdownPreviewProps): JSX.Element {
  const containerRef = useRef<HTMLDivElement>(null)
  // Latest find query — re-applied automatically after each re-render so
  // search highlights survive content updates (e.g. mermaid swap-in).
  const currentQueryRef = useRef('')
  const activeIndexRef = useRef(0)
  // Re-entrancy guard. applyFind mutates the DOM (replaceChild +
  // scrollIntoView) which can re-trigger the render effect's applyFind
  // call (line 337). The guard short-circuits any re-entry while a
  // previous applyFind is still on the stack, eliminating the
  // synchronous re-entry loop. The render-effect call site is also
  // guarded by this flag, so a re-render during an in-flight applyFind
  // will skip the re-apply rather than queue a second one.
  const applyingRef = useRef(false)
  // Latest onFindController callback so the render effect can publish
  // a fresh controller whenever the DOM is rebuilt.
  const onFindControllerRef = useRef(onFindController)
  useEffect(() => {
    onFindControllerRef.current = onFindController
  }, [onFindController])

  useEffect(() => {
    const container = containerRef.current
    if (!container) return

    const task = new AbortController()
    const { signal } = task
    const observeImages = previewImages(container, signal, baseRef)

    const render = async (): Promise<void> => {
      container.replaceChildren()
      container.setAttribute('aria-busy', 'true')
      const batches = await markdownTask(content, false, signal)
      let started = performance.now()
      for (let html of batches) {
        if (signal.aborted) return
        if (html.includes('language-mermaid')) {
          const temp = document.createElement('div')
          temp.innerHTML = html
          await renderMermaidBlocks(temp, signal)
          if (signal.aborted) return
          html = temp.innerHTML
        }
        const fragment = sanitizeHtml(html)
        filterContentsLists(fragment, container.lastElementChild)
        observeImages(fragment)
        const nodes = fragment.querySelectorAll<HTMLElement>('[data-heading-line]')
        container.append(fragment)
        container.dispatchEvent(new CustomEvent('preview-batch', { detail: nodes }))
        if (performance.now() - started >= 10) {
          await new Promise<void>((resolve) => setTimeout(resolve, 0))
          started = performance.now()
        }
      }
      if (signal.aborted) return
      container.removeAttribute('aria-busy')
      container.dispatchEvent(new Event('preview-ready', { bubbles: true }))

      // After a fresh render, re-publish the FindController so it captures
      // the new container, and re-apply the active query so highlights
      // persist across re-renders (e.g. mermaid swap-in).
      publishFindController()
      if (currentQueryRef.current && !applyingRef.current) {
        applyFind(currentQueryRef.current)
      }
    }

    /**
     * Scroll the given match element to the vertical center of the preview
     * container. `Element.scrollIntoView({ block: 'center' })` also scrolls
     * ancestor scroll containers (the window, layout panels), which in this
     * Electron app produces no visible movement in the intended container
     * or jumps the whole page. Scrolling the container directly with a
     * computed offset is reliable and mirrors the anchor-click handler.
     * `behavior: 'smooth'` is silently ignored by the Chromium version
     * bundled with Electron, so we use `'auto'` for an instant jump.
     */
    const scrollMatchIntoView = (el: HTMLElement): void => {
      const containerEl = containerRef.current
      if (!containerEl) return
      const containerRect = containerEl.getBoundingClientRect()
      const matchTop = el.getBoundingClientRect().top - containerRect.top
      const target = containerEl.scrollTop + matchTop - containerEl.clientHeight / 2
      const maxScroll = Math.max(0, containerEl.scrollHeight - containerEl.clientHeight)
      containerEl.scrollTo({ top: Math.max(0, Math.min(target, maxScroll)), behavior: 'auto' })
    }

    /**
     * Walk all text nodes inside the container, wrap every case-insensitive
     * occurrence of `query` in a `<span class="editor-find-match">`, and
     * mark the active match with an additional `editor-find-active` class.
     * Unwraps any previously inserted marks first so consecutive searches
     * don't nest.
     */
    const applyFind = (query: string): number => {
      const containerEl = containerRef.current
      if (!containerEl) return 0
      // Re-entrancy guard: see the comment on `applyingRef` above.
      if (applyingRef.current) return 0
      applyingRef.current = true
      try {

      // 1) Unwrap previous marks in document order so we don't accumulate
      //    nested <span> elements across searches. Done before the empty-
      //    query early return so `close()` → `applyFind('')` clears
      //    existing highlights instead of leaving them on screen.
      const oldMarks = Array.from(containerEl.querySelectorAll('span.editor-find-match'))
      for (const mark of oldMarks) {
        const parent = mark.parentNode
        if (!parent) continue
        while (mark.firstChild) {
          parent.insertBefore(mark.firstChild, mark)
        }
        parent.removeChild(mark)
        parent.normalize()
      }

      if (!query) return 0
      // 2) Walk text nodes and wrap matches. We can't simply do
      //    `container.innerHTML.replace(...)` because that would re-parse
      //    the DOM and clobber any pending mermaid/svg nodes that finished
      //    rendering after our initial innerHTML assignment.
      const needle = query.toLowerCase()
      if (!needle) return 0

      const treeWalker = document.createTreeWalker(containerEl, NodeFilter.SHOW_TEXT)
      const textNodes: Text[] = []
      let node: Node | null = treeWalker.nextNode()
      while (node) {
        if (node instanceof Text && node.nodeValue && node.nodeValue.toLowerCase().includes(needle)) {
          textNodes.push(node)
        }
        node = treeWalker.nextNode()
      }

      for (const text of textNodes) {
        const original = text.nodeValue ?? ''
        const haystack = original.toLowerCase()
        let cursor = 0
        let firstHitAt: number | null = null
        while (cursor < haystack.length) {
          const hit = haystack.indexOf(needle, cursor)
          if (hit < 0) break
          if (firstHitAt === null) firstHitAt = hit
          cursor = hit + Math.max(1, needle.length)
        }
        if (firstHitAt === null) continue

        // Build replacement nodes: a sequence of text nodes interleaved
        // with <mark> wrappers. Done in one pass to keep DOM mutation cheap.
        const fragment = document.createDocumentFragment()
        let pos = 0
        cursor = 0
        while (cursor < haystack.length) {
          const hit = haystack.indexOf(needle, cursor)
          if (hit < 0) {
            fragment.appendChild(document.createTextNode(original.slice(pos)))
            break
          }
          if (hit > pos) fragment.appendChild(document.createTextNode(original.slice(pos, hit)))
          const mark = document.createElement('span')
          mark.className = 'editor-find-match'
          mark.textContent = original.slice(hit, hit + needle.length)
          fragment.appendChild(mark)
          pos = hit + needle.length
          cursor = pos
        }
        text.parentNode?.replaceChild(fragment, text)
      }

      // 3) Highlight the active match (if any) and scroll it into view.
      const marks = Array.from(containerEl.querySelectorAll('span.editor-find-match'))
      if (marks.length === 0) return 0
      const idx = ((activeIndexRef.current % marks.length) + marks.length) % marks.length
      const active = marks[idx] as HTMLElement
      active.classList.add('editor-find-active')
      scrollMatchIntoView(active)
      return marks.length
      } finally {
        applyingRef.current = false
      }
    }

    /**
     * Move the active-match indicator without rebuilding marks. Cheap path
     * for `next`/`prev` once the highlights already exist.
     */
    const setActive = (total: number): void => {
      const containerEl = containerRef.current
      if (!containerEl || total === 0) return
      const marks = containerEl.querySelectorAll('span.editor-find-match')
      const idx = ((activeIndexRef.current % total) + total) % total
      const active = marks[idx] as HTMLElement | undefined
      if (!active) return
      scrollMatchIntoView(active)
      active.classList.add('editor-find-active')
    }

    const publishFindController = (): void => {
      const callback = onFindControllerRef.current
      if (!callback) return
      const controller: FindController = {
        search(query) {
          currentQueryRef.current = query
          activeIndexRef.current = 0
          return applyFind(query)
        },
        next() {
          if (!currentQueryRef.current) return 0
          const containerEl = containerRef.current
          if (!containerEl) return 0
          const total = containerEl.querySelectorAll('span.editor-find-match').length
          if (total === 0) return 0
          // Drop the previous-active class, advance the cursor, highlight.
          containerEl.querySelectorAll('span.editor-find-active').forEach((m) => {
            m.classList.remove('editor-find-active')
          })
          activeIndexRef.current = (activeIndexRef.current + 1) % total
          setActive(total)
          return activeIndexRef.current + 1
        },
        prev() {
          if (!currentQueryRef.current) return 0
          const containerEl = containerRef.current
          if (!containerEl) return 0
          const total = containerEl.querySelectorAll('span.editor-find-match').length
          if (total === 0) return 0
          containerEl.querySelectorAll('span.editor-find-active').forEach((m) => {
            m.classList.remove('editor-find-active')
          })
          activeIndexRef.current =
            (activeIndexRef.current - 1 + total) % total
          setActive(total)
          return activeIndexRef.current + 1
        },
        close() {
          currentQueryRef.current = ''
          activeIndexRef.current = 0
          applyFind('')
        }
      }
      callback(controller)
    }

    void render().catch((error) => {
      if (signal.aborted) return
      console.error('Failed to render Markdown', error)
      container.removeAttribute('aria-busy')
      container.textContent = 'Preview failed. Switch to Source to view the document.'
    })

    return () => {
      task.abort()
    }
  }, [content, baseRef])

  /**
   * In-page anchor clicks: markdown renders `[text](#some-id)` as
   * `<a href="#some-id">…</a>`. Without interception the browser jumps
   * abruptly to the anchor and may leave the page scrolled above the
   * editor's own scroll container. We intercept hash links and scroll the
   * editor itself smoothly to the matching heading element.
   *
   * Using event delegation on the container so we don't need to re-bind
   * after every re-render.
   */
  useEffect(() => {
    const container = containerRef.current
    if (!container) return

    let pendingId: string | undefined
    const cancel = (): void => { pendingId = undefined }
    const jump = (id: string): void => {
      const heading = container.querySelector('#' + CSS.escape(id))
      if (!(heading instanceof HTMLElement)) {
        if (container.hasAttribute('aria-busy')) pendingId = id
        return
      }
      // Offset 16px matches the jump in TocPanel for the right-side
      // outline, so the two entry points land the heading at the same
      // visual position.
      const containerRect = container.getBoundingClientRect()
      const targetTop = heading.getBoundingClientRect().top - containerRect.top
      const scrollTop = container.scrollTop + targetTop - 16
      container.scrollTo({ top: Math.max(0, scrollTop), behavior: 'auto' })
      // Update the URL hash so the location bar reflects the destination —
      // useful for "copy link" workflows and back-button navigation.
      try {
        window.history.replaceState(null, '', `#${id}`)
      } catch {
        // replaceState can throw on file:// in some Electron versions; safe to ignore.
      }
    }

    const ready = (): void => {
      if (pendingId) jump(pendingId)
      cancel()
    }
    const handleClick = (event: MouseEvent): void => {
      if (!(event.target instanceof Element)) return
      const href = event.target.closest('a')?.getAttribute('href') ?? ''
      if (!href.startsWith('#') || href.length < 2) return
      let id: string
      try {
        id = decodeURIComponent(href.slice(1))
      } catch {
        return
      }
      event.preventDefault()
      container.dispatchEvent(new Event('outline-jump', { bubbles: true }))
      jump(id)
    }

    container.addEventListener('click', handleClick)
    container.addEventListener('preview-ready', ready)
    container.addEventListener('outline-jump', cancel)
    container.addEventListener('wheel', cancel, { passive: true })
    container.addEventListener('keydown', cancel)
    container.addEventListener('pointerdown', cancel)
    return () => {
      container.removeEventListener('click', handleClick)
      container.removeEventListener('preview-ready', ready)
      container.removeEventListener('outline-jump', cancel)
      container.removeEventListener('wheel', cancel)
      container.removeEventListener('keydown', cancel)
      container.removeEventListener('pointerdown', cancel)
    }
  }, [])

  return (
    <div
      ref={containerRef}
      data-editor-scroll="true"
      className="markdown-preview h-full w-full overflow-auto bg-neutral-50 p-6 text-neutral-900 dark:bg-neutral-900 dark:text-neutral-100"
    />
  )
}
