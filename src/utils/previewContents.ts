import { isCaption, sectionLevel } from './markdownHeadings'

const contentsTitle =
  /^(?:(?:table\s+of\s+)?contents(?:\s*[（(]目录[）)])?|目录(?:\s*[（(](?:table\s+of\s+)?contents[）)])?)[:：]?$/i

// Markdown-it wraps the link in a paragraph for loose lists. Reject a
// mixed-content row instead of hiding prose adjacent to a navigation link.
function navigationLink(item: HTMLLIElement): Element | null {
  const block = item.firstElementChild
  if (!block) return null
  const link = block.tagName === 'P' ? block.firstElementChild : block
  if (!link?.matches('a[href^="#"]')) return null
  const blank = (node: ChildNode): boolean =>
    node.nodeType === Node.TEXT_NODE && !node.textContent?.trim()
  if (link !== block && !Array.from(block.childNodes).every((n) => n === link || blank(n)))
    return null
  return Array.from(item.childNodes).every((n) => n === block || n.nodeName === 'UL' || blank(n))
    ? link
    : null
}

// Converted manuals may include their own navigation list in addition to
// the sidebar. Only filter a dedicated list of fragment links in preview.
// Keep the original Markdown, body headings and ordinary lists intact.
export function filterContentsLists(fragment: DocumentFragment, previous: Element | null): void {
  for (const list of Array.from(fragment.children)) {
    if (list.tagName !== 'UL') continue
    const heading = list.previousElementSibling ?? previous
    if (
      !heading ||
      !/^H[1-6]$/.test(heading.tagName) ||
      !contentsTitle.test(heading.textContent?.trim() ?? '')
    )
      continue

    const items = Array.from(list.querySelectorAll('li'))
    const links = items.map(navigationLink)
    if (links.some((link) => !link)) continue
    const excluded = items.filter((_, index) => !sectionLevel(links[index]?.textContent ?? ''))
    // A plain, unnumbered document may have a useful author-written index.
    // Keep it intact unless the entire list consists of figure/table links.
    if (
      excluded.length === items.length &&
      !links.every((link) => isCaption(link?.textContent ?? ''))
    )
      continue

    // Promote numbered descendants of unnumbered grouping labels.
    for (const row of excluded.reverse()) {
      const parent = row.parentElement
      row.replaceWith(...row.querySelectorAll(':scope > ul > li'))
      if (parent && !parent.children.length) parent.remove()
    }
  }
}
