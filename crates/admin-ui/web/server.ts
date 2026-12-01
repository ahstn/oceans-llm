import { existsSync, readdirSync } from 'node:fs'
import path from 'node:path'
import { fileURLToPath, pathToFileURL } from 'node:url'
import Negotiator from 'negotiator'

const PORT = Number(process.env.PORT ?? 3000)
const HOSTNAME = process.env.HOST ?? '0.0.0.0'

const rootDirectory = path.dirname(fileURLToPath(import.meta.url))
const clientDirectory = path.join(rootDirectory, 'dist', 'client')
const assetsDirectory = path.join(clientDirectory, 'assets')
const encodedDirectory = path.join(rootDirectory, 'dist', 'precompressed')
// Production bundles are immutable for the lifetime of the process. Index the available
// variants once so a request can select a file without probing the disk for each encoding.
const encodedFiles = new Set(
  existsSync(encodedDirectory) ? readdirSync(encodedDirectory, { recursive: true }) : [],
)
const preferredEncodings = ['br', 'gzip', 'identity']
const serverEntryPoint = path.join(rootDirectory, 'dist', 'server', 'server.js')

const staticAssetExtensions: Record<string, true> = {
  '.avif': true,
  '.css': true,
  '.gif': true,
  '.ico': true,
  '.jpeg': true,
  '.jpg': true,
  '.js': true,
  '.json': true,
  '.map': true,
  '.mjs': true,
  '.png': true,
  '.svg': true,
  '.txt': true,
  '.webmanifest': true,
  '.webp': true,
  '.woff': true,
  '.woff2': true,
}

interface StaticAssetRequest {
  path: string
  terminal: boolean
}

const serverEntryModule = (await import(pathToFileURL(serverEntryPoint).href)) as {
  default: {
    fetch: (request: Request) => Response | Promise<Response>
  }
}

const appHandler = serverEntryModule.default

function serveBuiltAsset(request: Request, assetPath: string, source: Blob) {
  const headers = new Headers({
    'Cache-Control': 'public, max-age=31536000, immutable',
    'Content-Type': source.type,
    Vary: 'Accept-Encoding',
  })
  const name = path.relative(assetsDirectory, assetPath)
  const negotiator = new Negotiator({
    headers: { 'accept-encoding': request.headers.get('accept-encoding') ?? '' },
  })
  for (const encoding of negotiator.encodings(preferredEncodings, {
    preferred: preferredEncodings,
  })) {
    if (encoding === 'identity') return new Response(source, { headers })
    const variant = name + (encoding === 'br' ? '.br' : '.gz')
    if (!encodedFiles.has(variant)) continue
    headers.set('Content-Encoding', encoding)
    return new Response(Bun.file(path.join(encodedDirectory, variant)), { headers })
  }
  return new Response(null, {
    status: 406,
    headers: { Vary: 'Accept-Encoding', 'Cache-Control': 'no-store' },
  })
}

function resolveStaticAssetRequest(pathname: string): StaticAssetRequest | null {
  if (!pathname.startsWith('/admin/')) {
    return null
  }

  const relativePath = pathname.slice('/admin/'.length)
  if (!relativePath || relativePath.endsWith('/')) {
    return null
  }

  const normalizedPath = path.posix.normalize(relativePath)
  if (
    normalizedPath === '.' ||
    normalizedPath === '..' ||
    normalizedPath.startsWith('../') ||
    normalizedPath.includes('/../')
  ) {
    return null
  }

  const terminal =
    normalizedPath.startsWith('assets/') ||
    staticAssetExtensions[path.extname(normalizedPath)] === true

  return {
    path: path.join(clientDirectory, normalizedPath),
    terminal,
  }
}

const server = Bun.serve({
  hostname: HOSTNAME,
  port: PORT,
  async fetch(request) {
    const url = new URL(request.url)
    if (url.pathname === '/') {
      return Response.redirect('/admin', 302)
    }

    const candidate = resolveStaticAssetRequest(url.pathname)

    if (candidate) {
      const file = Bun.file(candidate.path)
      if (await file.exists()) {
        if (url.pathname.startsWith('/admin/assets/') && /\.(?:m?js|css)$/.test(candidate.path)) {
          return serveBuiltAsset(request, candidate.path, file)
        }
        return new Response(file, {
          headers: {
            'Cache-Control': url.pathname.includes('/assets/')
              ? 'public, max-age=31536000, immutable'
              : 'public, max-age=300',
          },
        })
      }

      if (candidate.terminal) {
        return new Response('Static asset not found', {
          status: 404,
          headers: {
            'Cache-Control': 'no-store',
            'Content-Type': 'text/plain; charset=utf-8',
          },
        })
      }
    }

    return appHandler.fetch(request)
  },
})

console.log(`Started production server: http://localhost:${server.port}`)
