import { mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import path from 'node:path'
import { brotliCompressSync, constants, gzipSync } from 'node:zlib'

// Keep encoded files outside the public tree. Clients request the original hashed URL.
const assets = path.join(import.meta.dir, 'dist/client/assets')
const encoded = path.join(import.meta.dir, 'dist/precompressed')
rmSync(encoded, { recursive: true, force: true })

for (const name of new Bun.Glob('**/*.{js,mjs,css}').scanSync(assets)) {
  const bytes = readFileSync(path.join(assets, name))
  const destination = path.join(encoded, name)
  mkdirSync(path.dirname(destination), { recursive: true })
  writeFileSync(
    destination + '.br',
    brotliCompressSync(bytes, { params: { [constants.BROTLI_PARAM_QUALITY]: 8 } }),
  )
  writeFileSync(destination + '.gz', gzipSync(bytes, { level: 9 }))
}
