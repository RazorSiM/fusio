<script setup lang="ts">
// A film with sound, which plays when somebody asks for it. The films are not in the repository: each
// new cut would stay in its history. `site.yml` gets them from the release `films`.
import { computed } from 'vue'

const FILMS = 'https://fusio.raz.wtf/films'

const posters = import.meta.glob<string>('../../images/film-*.webp', { eager: true, query: '?url', import: 'default' })

const { name, title } = defineProps<{ name: string; title: string }>()
const poster = computed(() => posters[`../../images/film-${name}.webp`])
</script>

<template>
  <video class="film" controls playsinline preload="none" width="1920" height="1080" :poster="poster" :aria-label="title">
    <source :src="`${FILMS}/${name}.webm`" type='video/webm; codecs="av01.0.12M.10, opus"' />
    <source :src="`${FILMS}/${name}.mp4`" type="video/mp4" />
    <a :href="`${FILMS}/${name}.mp4`">{{ title }}</a>
  </video>
</template>
