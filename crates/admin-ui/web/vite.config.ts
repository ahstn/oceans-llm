import { defineConfig } from 'vite'
import tsConfigPaths from 'vite-tsconfig-paths'
import { tanstackStart } from '@tanstack/react-start/plugin/vite'
import viteReact from '@vitejs/plugin-react'
import autoprefixer from 'autoprefixer'
import tailwindcss from '@tailwindcss/postcss'

const port = Number(process.env.PORT ?? 3001)

export default defineConfig(({ command }) => ({
  base: '/admin/',
  environments: {
    client: {
      build: {
        rolldownOptions: {
          output: {
            // Group only static entry dependencies. Route pages and charts stay lazy.
            codeSplitting: { groups: [{ name: 'app-start', tags: ['$initial'] }] },
          },
        },
      },
    },
  },
  css: {
    postcss: {
      plugins: [tailwindcss(), autoprefixer()],
    },
  },
  // Bundle the icons used during SSR so the first render skips the full icon catalog import.
  ssr: command === 'build' ? { noExternal: ['@hugeicons/core-free-icons'] } : undefined,
  server: {
    port,
    strictPort: true,
    hmr: {
      host: 'localhost',
      port,
      clientPort: port,
    },
  },
  plugins: [tsConfigPaths(), tanstackStart(), viteReact()],
}))
