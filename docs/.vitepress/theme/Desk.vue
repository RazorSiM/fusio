<script setup lang="ts">
// The top of the home page: a keyset file and the keyboard it makes. What it shows is what
// `docs/images/make.mjs` renders, from the same file.
import { withBase } from 'vitepress'
import { computed, onMounted, ref } from 'vue'
import colourways from '../../images/source/colourways.json'

type Colour = string | { hex: string }

const pictures = import.meta.glob<string>('../../images/home-*.webp', {
  eager: true,
  query: '?url',
  import: 'default'
})

const hex = (colour: Colour) => (typeof colour === 'string' ? colour : colour.hex)

const sets = colourways.map((set) => {
  const palette = set.palette as Record<string, Colour>
  const of = (name: string) => hex(palette[name])
  const picture = pictures[`../../images/home-${set.name.toLowerCase().replaceAll(' ', '-')}.webp`]
  return {
    name: set.name,
    picture,
    desk: of(set.backdrop),
    key: { '--cap': of(set.styles.mod.cap), '--legend': of(set.styles.accent.cap) },
    accent: { '--cap': of(set.styles.accent.cap), '--legend': of(set.styles.accent.legend) },
    colours: Object.entries(palette).map(([name, colour]) => ({
      name,
      hex: hex(colour),
      value: typeof colour === 'string' ? JSON.stringify(colour) : `{"hex": "${colour.hex}", "finish": "metallic"}`
    }))
  }
})

const chosen = ref(0)
const set = computed(() => sets[chosen.value])

// The first picture is part of the page. The others come when the page is done.
const ready = ref(false)
onMounted(() => {
  const load = () => (ready.value = true)
  if (document.readyState === 'complete') load()
  else window.addEventListener('load', load, { once: true })
})
</script>

<template>
  <header class="desk" :style="{ '--desk': set.desk }">
    <div class="pictures">
      <template v-for="(item, index) in sets" :key="item.name">
        <img
          v-if="index === 0 || ready"
          :class="{ shown: index === chosen }"
          :src="item.picture"
          :alt="index === chosen ? `A 60% keyboard with the keyset ${item.name}, rendered by Fusio` : ''"
          :aria-hidden="index !== chosen"
          width="2560"
          height="1440"
        />
      </template>
    </div>

    <div class="words">
      <h1>Design keycaps in plain text</h1>
      <p>
        Write the colours, legends and kits of a keyset as JSON. Fusio checks it, draws it, tells which
        keyboards it covers and makes every cap in 3D.
      </p>
      <p class="links">
        <a class="key wide" :style="set.accent" :href="withBase('/getting-started')"><span>Make your first keyset</span></a>
        <a class="plain" :href="withBase('/install')">Install Fusio</a>
      </p>
    </div>

    <div class="source">
      <pre><code><span class="dim">{</span>
  "name": "{{ set.name }}",
  "palette": <span class="dim">{</span>
<template v-for="(colour, index) in set.colours" :key="index">    <i :style="{ background: colour.hex }" />"{{ colour.name }}": {{ colour.value }}<span class="dim">{{ index < set.colours.length - 1 ? ',' : '' }}</span>
</template>  <span class="dim">}, …</span></code></pre>
      <fieldset>
        <legend>Try another palette</legend>
        <label v-for="(item, index) in sets" :key="item.name">
          <input v-model="chosen" type="radio" name="colourway" :value="index" />
          <span class="key" :style="item.key" aria-hidden="true">
            <span>{{ index + 1 }}</span>
          </span>
          {{ item.name }}
        </label>
      </fieldset>
    </div>
  </header>
</template>

<style scoped>
.desk {
  position: relative;
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  gap: 2rem;
  overflow: hidden;
  margin-top: calc(-1 * var(--vp-nav-height, 4rem));
  padding: calc(var(--vp-nav-height, 4rem) + 1.5rem) 1.5rem 0;
  background: var(--desk);
  color: #221c28;
  transition: background-color 0.5s;
}

h1 {
  max-width: 11ch;
  font-size: clamp(2.75rem, 1.4rem + 5.2vw, 5.5rem);
  line-height: 0.98;
  letter-spacing: -0.02em;
}

.words p {
  max-width: 34rem;
  margin-top: 1.25rem;
  font-size: 1.1875rem;
  line-height: 1.5;
}

.links {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 1rem 1.75rem;
}

.plain {
  font-weight: 600;
  text-decoration: underline;
  text-decoration-thickness: 2px;
  text-underline-offset: 0.3em;
}

/* A cap from above: walls around a printed top that is nearer to the back. */
.key {
  --wall: color-mix(in srgb, var(--cap) 74%, black);
  display: inline-block;
  padding: 2px 6px 9px;
  border-radius: 5px;
  background: var(--wall);
  box-shadow: 0 7px 10px -3px rgb(20 12 24 / 0.45);
  transition: transform 0.12s, box-shadow 0.12s;
}

.key > span {
  display: block;
  border-radius: 6px;
  background: var(--cap);
  color: var(--legend);
}

.key.wide > span {
  padding: 0.5rem 1.25rem 0.75rem 0.75rem;
  font-size: 1.0625rem;
  font-weight: 600;
}

.key.wide:hover {
  transform: translateY(1px);
}

.key.wide:active,
input:checked + .key {
  transform: translateY(4px);
  box-shadow: 0 2px 4px -1px rgb(20 12 24 / 0.55);
}

.source {
  position: relative;
  min-width: 0;
}

pre {
  overflow-x: auto;
  font: 0.8125rem/1.8 var(--vp-font-family-mono);
}

.dim {
  opacity: 0.65;
}

i {
  display: inline-block;
  width: 0.85em;
  height: 0.85em;
  margin-right: 0.6em;
  border-radius: 3px;
  box-shadow: 0 0 0 1px rgb(34 28 40 / 0.3);
  vertical-align: -0.08em;
  transition: background-color 0.5s;
}

fieldset {
  display: flex;
  flex-wrap: wrap;
  gap: 0.75rem 1.25rem;
  margin-top: 1.25rem;
}

legend {
  margin-bottom: 0.625rem;
  font-weight: 600;
}

label {
  display: grid;
  justify-items: center;
  gap: 0.5rem;
  font-size: 0.9375rem;
  line-height: 1.2;
  cursor: pointer;
}

input {
  position: absolute;
  opacity: 0;
}

label .key > span {
  display: grid;
  width: 2.5rem;
  height: 2.75rem;
  padding: 0.25rem 0.5rem;
  font-size: 1.125rem;
  font-weight: 600;
  line-height: 1.2;
}

input:focus-visible + .key,
a:focus-visible {
  outline: 3px solid #221c28;
  outline-offset: 3px;
}

.pictures {
  position: relative;
  order: 3;
  margin: -1rem -1.5rem 0;
  aspect-ratio: 16 / 10;
}

img {
  position: absolute;
  inset: 0;
  width: 100%;
  height: 100%;
  object-fit: cover;
  opacity: 0;
  transition: opacity 0.5s;
  mask: linear-gradient(transparent, black 12%);
}

img.shown {
  opacity: 1;
}

@media (min-width: 60rem) {
  .desk {
    grid-template-columns: minmax(0, 1fr) minmax(0, 29.5rem);
    gap: 3rem;
    padding: calc(var(--vp-nav-height, 4rem) + 2.5rem) max(2rem, 50vw - 40rem) 49vw;
  }

  .pictures {
    position: absolute;
    right: 0;
    bottom: 0;
    left: 0;
    margin: 0;
    aspect-ratio: 16 / 9;
  }

  .words {
    position: relative;
  }

  img {
    mask: linear-gradient(transparent, black 15%);
  }
}

@media (prefers-reduced-motion: reduce) {
  .desk,
  .desk * {
    transition: none;
  }
}
</style>
