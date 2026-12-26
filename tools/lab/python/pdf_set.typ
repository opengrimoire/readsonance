// The template of the PDF files that `pdf_set.py` makes with Typst.
#let data = json("data.json")
#let layout = data.layout
#let small(body) = text(size: 0.8em, body)

#let chapter() = {
  let found = query(selector(heading).before(here()))
  if found.len() > 0 { emph(found.last().body) }
}

#let running() = context {
  let number = counter(page).get().first()
  let words = if layout.header == "title" { data.title } else if layout.header == "running" {
    if calc.even(number) { data.title } else { chapter() }
  }
  let digits = if layout.number == "top" { str(number) }
  small(if calc.even(number) [#digits #h(1fr) #words #h(1fr)] else [#h(1fr) #words #h(1fr) #digits])
}

#set document(title: data.title)
#set page(
  width: layout.page.at(0) * 1mm,
  height: layout.page.at(1) * 1mm,
  margin: (y: layout.margin.at(0) * 1mm, x: layout.margin.at(1) * 1mm),
  columns: layout.columns,
  header: running(),
  footer: if layout.number == "bottom" { context small(align(center, counter(page).display())) },
)
#set columns(gutter: 6mm)
#set text(
  font: layout.font,
  size: layout.size * 1pt,
  lang: data.language,
  hyphenate: layout.hyphenate,
)
#set par(
  justify: layout.justify,
  leading: layout.leading * 1em,
  spacing: if layout.paragraphs == "space" { 1.3em } else { layout.leading * 1em },
  first-line-indent: if layout.paragraphs == "indent" { 1.4em } else { 0pt },
)
#show heading: it => {
  if layout.chapter_page { pagebreak(weak: true) }
  let body = it.body
  block(above: 2em, below: 1.2em, sticky: true, {
    set par(justify: false, first-line-indent: 0pt)
    if layout.heading == "large" {
      align(center, text(size: 1.5em, weight: "regular", hyphenate: false, body))
    } else if layout.heading == "bold" {
      text(size: 1em, weight: "bold", hyphenate: false, body)
    } else {
      text(size: 1.1em, weight: "regular", hyphenate: false, upper(body))
    }
  })
}

#let styled(run) = {
  if run.style == "italic" { emph(run.text) } else if run.style == "bold" { strong(run.text) } else {
    run.text
  }
}

#for part in data.blocks {
  let body = part.runs.map(styled).join()
  if part.kind == "heading" {
    heading(level: part.level, body)
  } else if part.kind == "picture" {
    align(center, block(above: 1.4em, below: 0.8em, image(part.picture, width: 80%)))
  } else if part.kind == "caption" {
    align(center, block(below: 1.4em, text(size: 0.85em, body)))
  } else {
    par(body + if part.note != "" { footnote(part.note) })
  }
}
