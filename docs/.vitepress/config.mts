import { copyFileSync } from 'node:fs'
import { join } from 'node:path'
import { defineConfig, type DefaultTheme, type HeadConfig } from 'vitepress'
import llmstxt from 'vitepress-plugin-llms'

/** Where the site is, for search engines and for links to it that show a picture. */
const SITE = 'https://fusio.raz.wtf'

/** Where the repository is. Links to files outside `docs/` go there. */
const REPOSITORY = 'https://github.com/RazorSiM/fusio'

/** The picture that goes with a link to the site. Its name does not change from build to build. */
const PICTURE = 'keyboard.webp'

const sidebar: DefaultTheme.SidebarItem[] = [
  {
    text: 'Start here',
    items: [
      { text: 'Install', link: '/install' },
      { text: 'Your first keyset', link: '/getting-started' },
      { text: 'Pictures', link: '/pictures' },
      { text: 'Problems', link: '/problems' },
      { text: 'Fusio Studio', link: '/studio' }
    ]
  },
  {
    text: 'Designing a keyset',
    items: [
      { text: 'Project files', link: '/format' },
      { text: 'Legends, icons and novelties', link: '/surface' },
      { text: 'Materials and colour', link: '/materials' },
      { text: 'Profiles, caps and meshes', link: '/profiles' },
      { text: 'Keyboards', link: '/layouts' }
    ]
  },
  {
    text: 'Using it from other programs',
    items: [
      { text: 'For AI agents', link: '/agents' },
      { text: 'Command line', link: '/cli' },
      { text: 'The export', link: '/export' },
      { text: 'The Rust library', link: '/library' },
      { text: 'The Blender scripts', link: '/blender' }
    ]
  },
  {
    text: 'Working on Fusio',
    items: [
      { text: 'Working on Fusio', link: '/CONTRIBUTING' },
      { text: 'Architecture', link: '/architecture' },
      { text: 'Design decisions', link: '/decisions' },
      { text: 'Glossary', link: '/glossary' }
    ]
  }
]

// The site can be in a folder of its host: `DOCS_BASE=/fusio/ pnpm build`.
const base = process.env.DOCS_BASE ?? '/'

export default defineConfig({
  title: 'Fusio',
  description: 'Design mechanical keycaps in plain text: check, draw, model and render a keyset from JSON.',
  lang: 'en-GB',
  base,
  cleanUrls: true,
  srcExclude: ['images/**'],
  head: [
    ['link', { rel: 'icon', type: 'image/svg+xml', href: `${base}icon.svg` }],
    ['meta', { name: 'theme-color', content: '#9C9088' }],
    ['meta', { property: 'og:type', content: 'website' }],
    ['meta', { property: 'og:site_name', content: 'Fusio' }],
    ['meta', { property: 'og:locale', content: 'en_GB' }],
    ['meta', { property: 'og:image', content: `${SITE}/${PICTURE}` }],
    ['meta', { property: 'og:image:alt', content: 'A 60% keyboard with cream, purple and orange keycaps' }],
    ['meta', { name: 'twitter:card', content: 'summary_large_image' }]
  ],
  sitemap: { hostname: SITE },
  vite: {
    plugins: [llmstxt({ title: 'Fusio' })]
  },
  transformHead({ pageData, title, description }): HeadConfig[] {
    if (pageData.isNotFound) return []
    const url = `${SITE}/${pageData.relativePath.replace(/(index)?\.md$/, '')}`
    return [
      ['link', { rel: 'canonical', href: url }],
      ['meta', { property: 'og:url', content: url }],
      ['meta', { property: 'og:title', content: title }],
      ['meta', { property: 'og:description', content: description }]
    ]
  },
  buildEnd({ srcDir, outDir }) {
    copyFileSync(join(srcDir, 'images', PICTURE), join(outDir, PICTURE))
  },
  themeConfig: {
    logo: { light: '/logo.svg', dark: '/logo-dark.svg', alt: 'Fusio' },
    siteTitle: false,
    nav: [
      { text: 'Guide', link: '/getting-started', activeMatch: '^/(getting-started|install|pictures|problems|format|surface|materials|profiles|layouts)' },
      { text: 'Command line', link: '/cli' }
    ],
    sidebar,
    outline: [2, 3],
    search: { provider: 'local' },
    docFooter: { prev: 'Previous', next: 'Next' },
    socialLinks: [{ icon: 'github', link: REPOSITORY, ariaLabel: 'Fusio on GitHub' }],
    editLink: { pattern: `${REPOSITORY}/edit/main/docs/:path`, text: 'Suggest a change to this page' },
    footer: {
      message: `Free software under the <a href="${REPOSITORY}/blob/main/LICENSE">Apache License 2.0</a>`,
      copyright: 'Copyright 2026 Fusio Contributors'
    }
  },
  markdown: {
    image: { lazyLoad: true },
    languageAlias: { svg: 'xml' },
    config(md) {
      md.core.ruler.push('fusio', ({ tokens }) => {
        for (const token of tokens) {
          if (token.type === 'fence') {
            // `json kits/base.json` is a file's name, and `rust,no_run` is for rustdoc.
            const [language, file] = token.info.trim().split(/\s+/)
            token.info = language.split(',')[0]
            token.meta = { ...token.meta, file }
          }
          for (const child of token.children ?? []) {
            const outside = child.type === 'link_open' && child.attrGet('href')?.match(/^\.\.\/(.*)$/)
            if (outside) child.attrSet('href', `${REPOSITORY}/blob/main/${outside[1]}`)
          }
        }
      })
      const fence = md.renderer.rules.fence!
      md.renderer.rules.fence = (tokens, index, ...rest) => {
        const code = fence(tokens, index, ...rest)
        const file = tokens[index].meta?.file
        if (!file) return code
        return `<figure class="file"><figcaption>${md.utils.escapeHtml(file)}</figcaption>${code}</figure>`
      }
    }
  }
})
