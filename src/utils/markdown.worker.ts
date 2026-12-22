import { parseNumberedSections, renderMarkdown } from './markdownHeadings'

self.onmessage = ({ data }: MessageEvent<{ content: string; outline: boolean }>) => {
  self.postMessage(
    data.outline ? parseNumberedSections(data.content) : renderMarkdown(data.content)
  )
}
