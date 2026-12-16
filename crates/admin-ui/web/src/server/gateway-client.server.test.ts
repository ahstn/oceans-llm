import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'

import {
  forwardRequestHeadersFromRequest,
  mergeAbortSignals,
  resolveBrowserGatewayOriginFromRequest,
  resolveGatewayOriginFromRequest,
} from '@/server/gateway-client.server'

beforeEach(() => {
  vi.stubEnv('GATEWAY_PORT', '')
  delete process.env.GATEWAY_PORT
})

afterEach(() => {
  vi.unstubAllEnvs()
})

describe('resolveGatewayOriginFromRequest', () => {
  it('targets the default gateway port when the UI is accessed directly on the dev server', () => {
    const request = new Request('http://localhost:3001/admin/identity/users', {
      headers: { host: 'localhost:3001' },
    })

    expect(resolveGatewayOriginFromRequest(request)).toBe('http://127.0.0.1:8080')
  })

  it('targets GATEWAY_PORT when the stack runs on alternate ports', () => {
    vi.stubEnv('GATEWAY_PORT', '8095')
    const request = new Request('http://localhost:3005/admin/identity/users', {
      headers: { host: 'localhost:3005' },
    })

    expect(resolveGatewayOriginFromRequest(request)).toBe('http://127.0.0.1:8095')
    expect(resolveBrowserGatewayOriginFromRequest(request)).toBe('http://localhost:8095')
  })

  it('prefers an explicit origin over request-derived values', () => {
    const request = new Request('http://localhost:3001/admin/identity/users', {
      headers: { host: 'localhost:3001', 'x-forwarded-origin': 'http://localhost:8080' },
    })

    expect(resolveGatewayOriginFromRequest(request, 'http://gateway:9000/')).toBe(
      'http://gateway:9000',
    )
  })

  it('prefers forwarded origin when the UI is accessed through the gateway proxy', () => {
    const request = new Request('http://localhost:3001/admin/identity/users', {
      headers: {
        host: 'localhost:3001',
        'x-forwarded-origin': 'http://localhost:8090',
      },
    })

    expect(resolveGatewayOriginFromRequest(request)).toBe('http://localhost:8090')
  })

  it('normalizes loopback IPv6 requests to the IPv4 gateway listener', () => {
    const request = new Request('http://[::1]:3001/admin/login', {
      headers: { host: 'localhost:3001' },
    })

    expect(resolveGatewayOriginFromRequest(request)).toBe('http://127.0.0.1:8080')
  })
})

describe('resolveBrowserGatewayOriginFromRequest', () => {
  it('targets the default gateway port when the UI is accessed on its own port', () => {
    const request = new Request('http://localhost:3003/admin/login', {
      headers: { host: 'localhost:3003' },
    })

    expect(resolveBrowserGatewayOriginFromRequest(request)).toBe('http://localhost:8080')
  })

  it('keeps the forwarded origin when the UI is accessed through the gateway proxy', () => {
    const request = new Request('http://localhost:3001/admin/login', {
      headers: { host: 'localhost:3001', 'x-forwarded-origin': 'http://localhost:8090' },
    })

    expect(resolveBrowserGatewayOriginFromRequest(request)).toBe('http://localhost:8090')
  })
})

describe('forwardRequestHeadersFromRequest', () => {
  it('forwards a synthetic origin for direct dev-server requests', () => {
    const request = new Request('http://localhost:3001/admin/identity/users', {
      headers: {
        host: 'localhost:3001',
        cookie: 'ogw_session=test',
      },
    })

    const headers = forwardRequestHeadersFromRequest(request)

    expect(headers.get('cookie')).toBe('ogw_session=test')
    expect(headers.get('x-forwarded-origin')).toBe('http://localhost:3001')
    expect(headers.get('x-forwarded-proto')).toBe('http')
    expect(headers.get('x-forwarded-host')).toBe('localhost:3001')
  })

  it('preserves existing request headers while adding forwarded metadata', () => {
    const request = new Request('http://localhost:3001/admin/login', {
      headers: {
        host: 'localhost:3001',
        cookie: 'ogw_session=test',
      },
    })

    const headers = forwardRequestHeadersFromRequest(request, {
      'content-type': 'application/json',
      accept: 'application/json',
    })

    expect(headers.get('content-type')).toBe('application/json')
    expect(headers.get('accept')).toBe('application/json')
    expect(headers.get('cookie')).toBe('ogw_session=test')
    expect(headers.get('x-forwarded-origin')).toBe('http://localhost:3001')
  })

  it('forwards the signed client address, user agent and request ID for audit attribution', () => {
    const request = new Request('http://localhost:3001/admin/identity/users', {
      headers: {
        host: 'localhost:3001',
        'x-oceans-client-ip': '203.0.113.9;1800000000;abcd',
        'x-forwarded-for': '198.51.100.1',
        'user-agent': 'Browser/1.0',
        'x-request-id': 'req-123',
      },
    })

    const headers = forwardRequestHeadersFromRequest(request)

    expect(headers.get('x-oceans-client-ip')).toBe('203.0.113.9;1800000000;abcd')
    expect(headers.get('x-forwarded-for')).toBeNull()
    expect(headers.get('user-agent')).toBe('Browser/1.0')
    expect(headers.get('x-request-id')).toBe('req-123')
  })

  it('derives forwarded origin from the host header for loopback IPv6 requests', () => {
    const request = new Request('http://[::1]:3001/admin/login', {
      headers: {
        host: 'localhost:3001',
        cookie: 'ogw_session=test',
      },
    })

    const headers = forwardRequestHeadersFromRequest(request)

    expect(headers.get('cookie')).toBe('ogw_session=test')
    expect(headers.get('x-forwarded-origin')).toBe('http://localhost:3001')
    expect(headers.get('x-forwarded-host')).toBe('localhost:3001')
  })
})

describe('mergeAbortSignals', () => {
  it('honors both Request.signal from openapi-fetch and the active request signal', () => {
    const caller = new AbortController()
    const activeRequest = new AbortController()
    const request = new Request('http://127.0.0.1:8080/api/v1/admin/models', {
      signal: caller.signal,
    })

    const combined = mergeAbortSignals(request, undefined, activeRequest.signal)
    expect(combined).toBeDefined()
    expect(combined?.aborted).toBe(false)

    caller.abort('caller-timeout')
    expect(combined?.aborted).toBe(true)
    expect(combined?.reason).toBe('caller-timeout')
  })

  it('aborts when the active request cancels even when the caller passed a Request.signal', () => {
    const caller = new AbortController()
    const activeRequest = new AbortController()
    const request = new Request('http://127.0.0.1:8080/api/v1/admin/models', {
      signal: caller.signal,
    })

    const combined = mergeAbortSignals(request, undefined, activeRequest.signal)
    expect(combined?.aborted).toBe(false)

    activeRequest.abort('navigation-cancelled')
    expect(combined?.aborted).toBe(true)
    expect(combined?.reason).toBe('navigation-cancelled')
  })

  it('preserves caller signal outside an active request context', () => {
    const caller = new AbortController()
    const combined = mergeAbortSignals('http://127.0.0.1:8080/health', caller.signal, undefined)
    expect(combined).toBe(caller.signal)
  })
})
