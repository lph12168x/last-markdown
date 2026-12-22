import {
  LARGE_DOCUMENT_CHARS,
  parseNumberedSections,
  renderMarkdown,
  type ParsedHeading
} from './markdownHeadings'

// A document switch must cancel CPU work as well as ignore its result.
export function markdownTask(
  content: string,
  outline: true,
  signal: AbortSignal
): Promise<ParsedHeading[]>
export function markdownTask(
  content: string,
  outline: false,
  signal: AbortSignal
): Promise<string[]>
export async function markdownTask(
  content: string,
  outline: boolean,
  signal: AbortSignal
): Promise<ParsedHeading[] | string[]> {
  if (content.length >= LARGE_DOCUMENT_CHARS) {
    try {
      const worker = new Worker(new URL('./markdown.worker.ts', import.meta.url), {
        type: 'module'
      })
      try {
        return await new Promise<ParsedHeading[] | string[]>((resolve, reject) => {
          signal.addEventListener('abort', () => resolve([]), { once: true })
          worker.onmessage = ({ data }) => resolve(data)
          worker.onerror = reject
          worker.postMessage({ content, outline })
        })
      } finally {
        worker.terminate()
      }
    } catch (err) {
      console.warn('Markdown worker unavailable, using local parser', err)
    }
  }
  return outline ? parseNumberedSections(content) : renderMarkdown(content)
}
