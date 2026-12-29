import '@fontsource-variable/instrument-sans'
import '@fontsource-variable/jetbrains-mono'
import type { Theme } from 'vitepress'
import DefaultTheme from 'vitepress/theme-without-fonts'
import Desk from './Desk.vue'
import Film from './Film.vue'
import Loop from './Loop.vue'
import './style.css'

export default {
  extends: DefaultTheme,
  enhanceApp: ({ app }) => {
    app.component('Desk', Desk)
    app.component('Film', Film)
    app.component('Loop', Loop)
  }
} satisfies Theme
