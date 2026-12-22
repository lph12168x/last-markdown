import test from 'node:test'
import assert from 'node:assert/strict'
import {
  isCaption,
  parseMarkdownHeadings,
  parseNumberedSections,
  renderMarkdown,
  sectionLevel
} from '../src/utils/markdownHeadings.ts'

test('headings follow Markdown syntax and preserve zero-based source positions', () => {
  const doc = [
    '**标题** [link](https://example.com)',
    '===',
    '',
    '   ### A `code` ###',
    '',
    '~~~md',
    '# not a heading',
    '~~~',
    '',
    '````',
    '```',
    '# still code',
    '````',
    '',
    '    # indented code',
    '',
    '> ## Quote',
    '',
    '## Quote',
    '',
    '#no-space',
    '',
    'End',
    '---'
  ].join('\r\n')
  assert.deepEqual(parseMarkdownHeadings(doc), [
    { level: 1, text: '标题 link', line: 0 },
    { level: 3, text: 'A code', line: 3 },
    { level: 2, text: 'Quote', line: 16 },
    { level: 2, text: 'Quote', line: 18 },
    { level: 2, text: 'End', line: 22 }
  ])
})

test('large preview keeps IDs, nested blocks and link references across batches', () => {
  const doc =
    '<!-- index -->\n\n' +
    '## Same\n\n> [ref]\n\n~~~js\nconst n = 1\n~~~\n\n'.repeat(1800) +
    '[ref]: https://example.org\n'
  const batches = renderMarkdown(doc)
  assert.ok(batches.length > 1)
  for (const part of batches) {
    assert.equal(part.match(/<blockquote>/g)?.length, part.match(/<\/blockquote>/g)?.length)
  }
  const html = batches.join('')
  assert.equal(html.match(/<h2 /g).length, 1800)
  assert.equal(html.match(/href="https:\/\/example.org"/g).length, 1800)
  assert.match(html, /id="same-1799"/)
  assert.match(renderMarkdown('## Same')[0], /id="same"/)
})

test('only numbered sections enter the outline, indented by their numbering', () => {
  const content = [
    '## Preface',
    '## 1. Introduction',
    '###### Figure 1-1',
    '###### 图 1-2',
    '#### 注意',
    '##### 1 GHz 时钟频率',
    '### 1.2 **Overview**',
    '## 1.2.3 Detail',
    '## 2、结论',
    '## 3 Summary',
    '## 4-1 Caption',
    '## 表 2-1'
  ].join('\n')
  assert.deepEqual(
    parseMarkdownHeadings(content).map((h) => sectionLevel(h.text)),
    [0, 1, 0, 0, 0, 0, 2, 3, 1, 1, 0, 0]
  )
})

test('ignore numeric caption ranges, image alt text and measurement labels', () => {
  const content = [
    '## Contents（目录）',
    '- [图 1-3](#img)',
    '',
    '## 1. 产品概述',
    '###### 图 1-1 例子',
    '## 1.1 **一般产品说明**',
    '### 1.1-2 Invalid',
    '### 1. 图 4-1 流程',
    '## 3.1 Table 5: limits',
    '### 1. [Figure 2](#fig)',
    '## 1.1.1 寄存器视图与访问',
    '## 1 GHz 频率',
    '## ![3. Figure](im.png)',
    '## 2. ![3. Figure](im.png)',
    '## 3.2.3',
    '### 2.4abc',
    '## 2. 实现',
    '~~~',
    '### 2.1 Hidden',
    '~~~',
    '',
    '2.1 配置',
    '---'
  ].join('\r\n')
  const sections = parseNumberedSections(content)
  assert.deepEqual(
    sections.map((h) => [h.line, h.level, h.text]),
    [
      [3, 1, '1. 产品概述'],
      [5, 2, '1.1 一般产品说明'],
      [10, 3, '1.1.1 寄存器视图与访问'],
      [16, 1, '2. 实现'],
      [21, 2, '2.1 配置']
    ]
  )
  const html = renderMarkdown(content).join('')
  for (const h of sections) assert.ok(html.includes('data-heading-line="' + h.line + '"'))
})

test('line mapping survives a large document, duplicates and references', () => {
  const content =
    '## 2.1 [重复][ref]\n\n###### 图 2-1 流程\n\n'.repeat(2000) + '[ref]: https://example.org'
  const sections = parseNumberedSections(content)
  assert.equal(sections.length, 2000)
  assert.deepEqual(sections.at(-1), { line: 7996, level: 2, text: '2.1 重复' })
  const rendered = renderMarkdown(content)
  assert.ok(rendered.length > 1)
  assert.match(rendered.at(-1), /data-heading-line="7996"/)
})

test('appendix figure and table labels do not turn into sections', () => {
  for (const title of [
    '3.2 图 T-10 队列',
    '2.4 表B-3',
    '1.2 Table A.1',
    '1. 图：示例',
    '3.1 Figure A-1',
    '3.2.1 Fig. T–12',
    '6.2 表 1',
    '1.2-1 图',
    '1 GHz 频率'
  ]) {
    assert.equal(sectionLevel(title), 0, title)
  }
  assert.equal(sectionLevel('3.5.1.2 寄存器视图与访问'), 4)
  assert.equal(sectionLevel('1. 图形处理'), 1)
})

test('recognize dedicated lists of captions with or without numbering', () => {
  for (const label of ['图 T-10', '1. 图 1-1', '2. 表 A-1', '4.3.2 Fig. 3']) {
    assert.ok(isCaption(label), label)
  }
  assert.equal(isCaption('3.5.1.2 寄存器视图与访问'), false)
  assert.equal(isCaption('1. 图形处理'), false)
})
