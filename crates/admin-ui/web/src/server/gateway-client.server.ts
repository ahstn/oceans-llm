import createClient from 'openapi-fetch'
import { getRequest, setResponseHeader } from '@tanstack/react-start/server'

import type { GatewayPaths, JsonSafe } from '@/types/live-api'

// Requests that reach this server without `x-forwarded-origin` did not come through the gateway
// proxy, so they hit the UI port directly and the gateway lives on GATEWAY_PORT of the same host.
function gatewayPort() {
  return process.env.GATEWAY_PORT ?? '8080'
}

function trimOrigin(value: string) {
  return value.replace(/\/$/, '')
}

function isLoopbackHostname(hostname: string) {
  return hostname === 'localhost' || hostname === '::1' || hostname.startsWith('127.')
}

function parseRequestTarget(request: Request) {
  const requestUrl = new URL(request.url)
  const protocol = request.headers.get('x-forwarded-proto') ?? requestUrl.protocol.replace(/:$/, '')
  const forwardedHost = request.headers.get('x-forwarded-host') ?? request.headers.get('host')

  if (forwardedHost) {
    try {
      return new URL(`${protocol}://${forwardedHost}`)
    } catch {
      // Fall back to the request URL when the forwarded host is malformed.
    }
  }

  return requestUrl
}

export function resolveGatewayOriginFromRequest(request: Request, explicitOrigin?: string) {
  const explicit = explicitOrigin?.trim()
  if (explicit) {
    return trimOrigin(explicit)
  }

  const forwardedOrigin = request.headers.get('x-forwarded-origin')
  if (forwardedOrigin) {
    return trimOrigin(forwardedOrigin)
  }

  const gatewayOrigin = parseRequestTarget(request)
  if (isLoopbackHostname(gatewayOrigin.hostname)) {
    gatewayOrigin.hostname = '127.0.0.1'
  }
  gatewayOrigin.port = gatewayPort()
  return trimOrigin(gatewayOrigin.origin)
}

export function resolveBrowserGatewayOriginFromRequest(request: Request, explicitOrigin?: string) {
  const explicit = explicitOrigin?.trim()
  if (explicit) {
    return trimOrigin(explicit)
  }

  const forwardedOrigin = request.headers.get('x-forwarded-origin')
  if (forwardedOrigin) {
    return trimOrigin(forwardedOrigin)
  }

  const gatewayOrigin = parseRequestTarget(request)
  gatewayOrigin.port = gatewayPort()
  return trimOrigin(gatewayOrigin.origin)
}

export function resolveBrowserGatewayOrigin() {
  const request = getRequest()
  return resolveBrowserGatewayOriginFromRequest(request, process.env.ADMIN_GATEWAY_BROWSER_ORIGIN)
}

function resolveGatewayOrigin() {
  const request = getRequest()
  return resolveGatewayOriginFromRequest(request, process.env.ADMIN_GATEWAY_ORIGIN)
}

export function forwardRequestHeadersFromRequest(request: Request, initHeaders?: HeadersInit) {
  const headers = new Headers(initHeaders)
  const requestTarget = parseRequestTarget(request)
  const requestProto =
    request.headers.get('x-forwarded-proto') ?? requestTarget.protocol.replace(/:$/, '')
  const requestHost = request.headers.get('x-forwarded-host') ?? requestTarget.host
  const requestOrigin = request.headers.get('x-forwarded-origin') ?? requestTarget.origin

  const cookie = request.headers.get('cookie')
  if (cookie && !headers.has('cookie')) {
    headers.set('cookie', cookie)
  }

  if (!headers.has('x-forwarded-origin')) {
    headers.set('x-forwarded-origin', requestOrigin)
  }

  if (!headers.has('x-forwarded-proto')) {
    headers.set('x-forwarded-proto', requestProto)
  }

  if (!headers.has('x-forwarded-host')) {
    headers.set('x-forwarded-host', requestHost)
  }

  // The gateway proxy signs the browser's address; the gateway records it, and the
  // browser's agent, on admin audit entries.
  const clientIp = request.headers.get('x-oceans-client-ip')
  if (clientIp && !headers.has('x-oceans-client-ip')) {
    headers.set('x-oceans-client-ip', clientIp)
  }

  const userAgent = request.headers.get('user-agent')
  if (userAgent && !headers.has('user-agent')) {
    headers.set('user-agent', userAgent)
  }

  // The gateway keeps an incoming request ID, so the audit entry can be matched to
  // the browser's request. The gateway redacts and bounds it before storing it.
  const requestId = request.headers.get('x-request-id')
  if (requestId && !headers.has('x-request-id')) {
    headers.set('x-request-id', requestId)
  }

  return headers
}

function forwardRequestHeaders(initHeaders?: HeadersInit) {
  return forwardRequestHeadersFromRequest(getRequest(), initHeaders)
}

function mergeRequestHeaders(input: RequestInfo | URL, initHeaders?: HeadersInit) {
  const headers = new Headers(input instanceof Request ? input.headers : undefined)

  if (initHeaders) {
    const overrides = new Headers(initHeaders)
    overrides.forEach((value, key) => {
      headers.set(key, value)
    })
  }

  return headers
}

function readGatewayErrorBody(error: unknown, status: number) {
  if (
    error &&
    typeof error === 'object' &&
    'error' in error &&
    error.error &&
    typeof error.error === 'object' &&
    'message' in error.error &&
    typeof error.error.message === 'string'
  ) {
    return error.error.message
  }

  return `Gateway request failed with ${status}`
}

export function mergeAbortSignals(
  input: RequestInfo | URL,
  initSignal?: AbortSignal | null,
  requestSignal?: AbortSignal | null,
): AbortSignal | undefined {
  const callerSignal = initSignal ?? (input instanceof Request ? input.signal : undefined)
  if (callerSignal && requestSignal && callerSignal !== requestSignal) {
    return AbortSignal.any([callerSignal, requestSignal])
  }
  return callerSignal ?? requestSignal ?? undefined
}

async function gatewayFetch(input: RequestInfo | URL, init?: RequestInit) {
  let requestSignal: AbortSignal | undefined
  try {
    requestSignal = currentRequestSignal()
  } catch {
    // Outside an active TanStack Start request context (for example in unit tests).
  }
  const signal = mergeAbortSignals(input, init?.signal, requestSignal)
  const request = new Request(input, {
    ...init,
    signal,
    headers: forwardRequestHeaders(mergeRequestHeaders(input, init?.headers)),
  })
  const response = await fetch(request)

  const setCookie = response.headers.get('set-cookie')
  if (setCookie) {
    setResponseHeader('set-cookie', setCookie)
  }

  return response
}

export async function fetchGatewayJson<T>(path: string, init?: RequestInit): Promise<T> {
  const response = await gatewayFetch(new URL(path, resolveGatewayOrigin()), init)
  if (!response.ok) {
    let errorBody: unknown
    try {
      errorBody = await response.json()
    } catch {
      errorBody = undefined
    }
    throw new Error(readGatewayErrorBody(errorBody, response.status))
  }

  return (await response.json()) as T
}

/**
 * Aborts when the browser cancels the server function call this request serves, for example
 * when a selector unmounts mid-load. Pass it to a gateway call so the gateway stops work too.
 */
export function currentRequestSignal(): AbortSignal {
  return getRequest().signal
}

export function createGatewayApiClient() {
  return createClient<GatewayPaths>({
    baseUrl: resolveGatewayOrigin(),
    fetch: gatewayFetch,
  })
}

export function unwrapGatewayResponse<TData>(result: {
  data?: TData
  error?: unknown
  response: Response
}): JsonSafe<TData> {
  if (result.data !== undefined) {
    // Parsed JSON, so free-form `unknown` fields can only hold JSON values.
    return result.data as JsonSafe<TData>
  }

  throw new Error(readGatewayErrorBody(result.error, result.response.status))
}
