<script setup lang="ts">
// The silent loop on the home page. It plays while it is in sight, and stands still for those who asked
// their system for less motion, or press the button.
import { onBeforeUnmount, onMounted, ref, useTemplateRef } from 'vue'
import film from '../../images/studio-loop.mp4?url'
import poster from '../../images/studio-loop.webp?url'

defineProps<{ title: string }>()

const video = useTemplateRef('video')
const wanted = ref(false)
let sight: IntersectionObserver | undefined
let seen = false

const follow = () => {
  if (wanted.value && seen) video.value?.play().catch(() => (wanted.value = false))
  else video.value?.pause()
}
const toggle = () => {
  wanted.value = !wanted.value
  follow()
}
onMounted(() => {
  wanted.value = !matchMedia('(prefers-reduced-motion: reduce)').matches
  sight = new IntersectionObserver(([entry]) => {
    seen = entry.isIntersecting
    follow()
  }, { threshold: 0.25 })
  sight.observe(video.value!)
})
onBeforeUnmount(() => sight?.disconnect())
</script>

<template>
  <div class="loop">
    <video ref="video" muted loop playsinline preload="none" width="1280" height="720" :poster="poster" :aria-label="title">
      <source :src="film" type="video/mp4" />
    </video>
    <button type="button" @click="toggle">{{ wanted ? 'Pause' : 'Play' }}</button>
  </div>
</template>
