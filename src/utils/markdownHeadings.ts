import hljs from 'highlight.js/lib/common'
import markdownItContainer from 'markdown-it-container'
import markdownIt from 'markdown-it'

export const LARGE_DOCUMENT_CHARS = 64 * 1024

// Independent escape helper so the highlight() callback doesn't have to
// reference `md` inside its own initializer (which would trip
// `noImplicitAny`).
const escapeHtml = (input: string): string =>
  input.replace(/[&<>]/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;' })[c] as string)

const md = markdownIt({
  html: true,
  linkify: true,
  typographer: true,
  // Run fenced code blocks through highlight.js when a known language is
  // requested. We return the full <pre><code> wrapper so the hljs theme CSS
  // can match on `.hljs` (hljs needs the class on the root element to apply
  // its token colors). For unknown languages we still wrap with the hljs
  // class so the theme's base background/text colors apply, then fall back
  // to a basic HTML escape. `mermaid` is intentionally NOT routed through
  // hljs — it is consumed later by `renderMermaidBlocks`, which looks up
  // blocks via `pre code.language-mermaid`.
  highlight: (str, lang) => {
    if (lang === 'mermaid') {
      return `<pre class="hljs"><code class="hljs language-mermaid">${escapeHtml(str)}</code></pre>`
    }
    if (lang && hljs.getLanguage(lang)) {
      try {
        const result = hljs.highlight(str, { language: lang, ignoreIllegals: true })
        return `<pre class="hljs"><code class="hljs language-${lang}">${result.value}</code></pre>`
      } catch {
        // Fall through to the escaped default below.
      }
    }
    return `<pre class="hljs"><code class="hljs${lang ? ` language-${lang}` : ''}">${escapeHtml(str)}</code></pre>`
  }
})

/**
 * GitHub-style slug for heading anchors. Keeps the existing in-document
 * anchor stable (same input → same id), preserves CJK characters, and
 * de-duplicates collisions by appending `-1`, `-2`, ... in document order.
 */
function slugify(text: string): string {
  // Strip markdown syntax roughly so the rendered text becomes the anchor
  // base. We don't try to be perfect — markdown-it doesn't expose the
  // plain-text rendering of inline tokens here without a full pass.
  const stripped = text
    .toLowerCase()
    .replace(/[`*_~]/g, '')
    .replace(/[^\p{L}\p{N}\s-]/gu, '')
    .trim()
    .replace(/\s+/g, '-')
  return stripped || 'section'
}

const usedSlugs = new Map<string, number>()
function uniqueSlug(text: string): string {
  const base = slugify(text)
  if (!usedSlugs.has(base)) {
    usedSlugs.set(base, 1)
    return base
  }
  let n = usedSlugs.get(base) ?? 1
  while (usedSlugs.has(`${base}-${n}`)) n += 1
  const out = `${base}-${n}`
  usedSlugs.set(base, n + 1)
  usedSlugs.set(out, 1)
  return out
}

// Override heading_open to emit a stable `id` on every <hN>. The matching
// inline tokens follow and contain the heading text; we resolve the slug
// from those. Token stream is walked forward from `idx` to find the next
// `inline` token belonging to this heading.
const defaultHeadingOpen =
  md.renderer.rules.heading_open ??
  ((tokens, idx, options, _env, self) => self.renderToken(tokens, idx, options))
md.renderer.rules.heading_open = (tokens, idx, options, env, self) => {
  const openToken = tokens[idx]
  const inlineToken = tokens[idx + 1]
  const text = inlineToken && inlineToken.type === 'inline' ? inlineToken.content : ''
  const id = uniqueSlug(text)
  // Splice the id onto the opening tag so DOMPurify keeps it (id is in
  // ADD_ATTR already).
  openToken.attrJoin('id', id)
  if (openToken.map) openToken.attrSet('data-heading-line', String(openToken.map[0]))
  return defaultHeadingOpen(tokens, idx, options, env, self)
}

const ADMONITION_TYPES = ['tip', 'warning', 'danger', 'info', 'details']

for (const name of ADMONITION_TYPES) {
  md.use(markdownItContainer, name, {
    render(tokens: Token[], idx: number) {
      const token = tokens[idx]
      const title = token.info.trim().slice(name.length).trim() || name.toUpperCase()

      if (token.nesting === 1) {
        return `<div class="admonition admonition-${name}"><p class="admonition-title">${md.utils.escapeHtml(title)}</p>\n`
      }
      return '</div>\n'
    }
  })
}

export interface ParsedHeading {
  level: number
  text: string
  line: number
}

export function isCaption(title: string): boolean {
  return /^(?:图表?|表|插图|附图|附表|fig(?:ure)?\.?|table)\s*(?:[:：]|(?:[A-Z]\s*[-–—.．]?\s*)?\d)/i.test(
    title.trim().replace(/^\d+(?:[.．]\d+)*(?:[.．、)）]\s*|\s+)/, '')
  )
}

// Use chapter numbers for both inclusion and indentation. Markdown depth
// often reflects font size (e.g. captions are H6 in converted manuals).
export function sectionLevel(text: string): number {
  // Consume the full numeric prefix before checking the separator. Treating
  // the first dot of "2.4-1" as a separator would admit a figure number.
  const label = text.trim()
  const number = /^\d+(?:[.．]\d+)*/.exec(label)?.[0]
  if (!number) return 0
  const rest = label.slice(number.length)
  const separator = /^(?:[.．、)）]\s*|\s+)/.exec(rest)
  if (!separator) return 0
  const title = rest.slice(separator[0].length).trim()
  if (!title || /^[-–—]/.test(title)) return 0
  if (isCaption(title)) return 0
  if (/^(?:[kmg]?hz|[kmgt]?b(?:it|ps)?|gb\/s|gt\/s)(?![a-z])/i.test(title) && /^\s/.test(rest))
    return 0
  return number.split(/[.．]/).length
}

type Token = ReturnType<typeof md.parse>[number]

function plainText(tokens: Token[]): string {
  return tokens
    .map((token) => {
      if (token.type === 'image') return ''
      if (token.children) return plainText(token.children)
      if (token.type === 'softbreak' || token.type === 'hardbreak') return ' '
      return token.type === 'html_inline' ? '' : token.content
    })
    .join('')
}

// Parse block structure separately from preview so the outline never waits for
// highlighting, HTML insertion, images or diagrams. Only headings need inline
// processing. Use the same block rules and reference definitions as preview.
export function parseMarkdownHeadings(content: string): ParsedHeading[] {
  const headings: ParsedHeading[] = []
  const tokens: Token[] = []
  const env = {}
  md.block.parse(content.replace(/\r\n?/g, '\n').replace(/\0/g, '\uFFFD'), md, env, tokens)
  tokens.forEach((token, index) => {
    if (token.type !== 'heading_open' || !token.map) return
    const inline = md.parseInline(tokens[index + 1].content, env)[0]
    const text = plainText(inline.children ?? []).trim()
    headings.push({ level: Number(token.tag.slice(1)), line: token.map[0], text })
  })
  return headings
}

export function parseNumberedSections(content: string): ParsedHeading[] {
  return parseMarkdownHeadings(content).flatMap((heading) => {
    const level = sectionLevel(heading.text)
    return level ? [{ ...heading, level }] : []
  })
}

// Parse once so references, nested containers and heading IDs span all batches.
// Raw HTML can span several Markdown blocks, so keep it in a single fragment.
export function renderMarkdown(content: string): string[] {
  usedSlugs.clear()
  const env = {}
  const tokens = md.parse(content, env)
  const batches: string[] = []
  let start = 0
  const hasRawBlocks = tokens.some(
    (t) => t.type === 'html_block' && !/^\s*<!--(?:(?!-->)[\s\S])*-->\s*$/.test(t.content)
  )
  if (content.length >= LARGE_DOCUMENT_CHARS && !hasRawBlocks) {
    for (let i = 1; i < tokens.length; i++) {
      if (tokens[i].level === 0 && tokens[i].nesting !== -1 && i - start >= 360) {
        batches.push(md.renderer.render(tokens.slice(start, i), md.options, env))
        start = i
      }
    }
  }
  batches.push(md.renderer.render(tokens.slice(start), md.options, env))
  return batches
}
