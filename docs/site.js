const current = document.querySelector('.side a.page[aria-current="page"]')
const sections = [...document.querySelectorAll('article h2[id]')]
if (current && sections.length > 1) {
  const list = document.createElement('ul')
  list.className = 'toc'
  for (const h of sections) {
    const item = document.createElement('li')
    const link = document.createElement('a')
    link.href = `#${h.id}`
    link.textContent = h.textContent
    item.append(link)
    list.append(item)
  }
  current.parentElement.append(list)
}
