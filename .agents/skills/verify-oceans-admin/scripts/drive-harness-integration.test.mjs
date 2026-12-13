import assert from 'node:assert/strict'
import fs from 'node:fs/promises'
import os from 'node:os'
import path from 'node:path'
import test from 'node:test'

import { providerEnvironment, recordTests } from './drive-harness-integration.mjs'
import { HARNESS_RESULTS, streamingCheck } from './harness-integration-proof.mjs'
import { assessProof, repoRoot, verdictFor } from './proof.mjs'

function assertion(title, status = 'passed') {
  return { ancestorTitles: [], title, status, failureMessages: [] }
}

function report() {
  return {
    testResults: [
      {
        name: path.join(repoRoot, 'tests/harness-integration/src/streaming.test.ts'),
        status: 'passed',
        assertionResults: [assertion('releases output before provider completion'), assertion('withholds denied output')],
      },
      {
        name: path.join(repoRoot, 'tests/harness-integration/src/opencode-plugin.test.ts'),
        status: 'passed',
        assertionResults: [assertion('records live usage')],
      },
    ],
  }
}

function checksFor(results, live = [{}]) {
  const checks = [{ id: 'harness-suite-exit', status: 'pass' }]
  recordTests(results, {
    add(check) { checks.push(check) },
    pass(id) { checks.push({ id, status: 'pass' }) },
  }, { live })
  return checks
}

test('managed streaming must be present and all tests must pass', () => {
  const complete = report()
  assert.equal(verdictFor(checksFor(complete)), 'pass')
  for (const status of ['pending', 'skipped', 'todo', 'failed']) {
    const incomplete = report()
    incomplete.testResults[0].assertionResults[1].status = status
    const checks = checksFor(incomplete)
    assert.equal(verdictFor(checks), 'fail', status)
    assert.equal(checks.find((check) => check.id === 'managed-streaming').status, 'fail', status)
    assert.ok(checks.some((check) => check.id !== 'managed-streaming' && check.status === 'fail' && check.required !== false), status)
  }
})

test('missing, empty, duplicate and hook-failed streaming files cannot pass', () => {
  const omitted = report()
  omitted.testResults.shift()
  assert.equal(verdictFor(checksFor(omitted)), 'fail')
  const empty = report()
  empty.testResults[0].assertionResults = []
  assert.equal(verdictFor(checksFor(empty)), 'fail')
  const duplicate = report()
  duplicate.testResults.push(duplicate.testResults[0])
  assert.equal(verdictFor(checksFor(duplicate)), 'fail')
  const hookFailure = report()
  hookFailure.testResults[0].status = 'failed'
  assert.equal(verdictFor(checksFor(hookFailure)), 'fail')
  const unrelated = report()
  unrelated.testResults[0].name = path.join(repoRoot, 'tests/unrelated/streaming.test.ts')
  assert.equal(verdictFor(checksFor(unrelated)), 'fail')
})

test('streaming reporter paths may be absolute or relative to the suite', () => {
  const results = report()
  assert.equal(streamingCheck(results).status, 'pass')
  results.testResults[0].name = 'src/streaming.test.ts'
  assert.equal(streamingCheck(results).status, 'pass')
})

test('optional provider skips remain optional without bypassing plugin or guardrail failures', () => {
  const results = report()
  results.testResults.push({
    name: 'src/matrix.test.ts',
    status: 'passed',
    assertionResults: [assertion('Vertex cell', 'pending'), assertion('Bedrock cell', 'pending')],
  })
  const checks = checksFor(results)
  assert.equal(verdictFor(checks), 'pass')
  assert.equal(checks.filter((check) => check.status === 'blocked' && check.required === false).length, 2)
  assert.equal(verdictFor(checksFor(results, [])), 'fail', 'live usage is still required')
  results.testResults.push({
    name: 'src/guardrails-policy.test.ts',
    status: 'failed',
    assertionResults: [assertion('redacts prompts', 'failed')],
  })
  assert.equal(verdictFor(checksFor(results)), 'fail', 'other suite failures remain required')
})

test('evidence rejects omitted or skipped streaming even with a passing summary', async () => {
  const evidenceDir = await fs.mkdtemp(path.join(os.tmpdir(), 'oceans-harness-proof-'))
  const results = report()
  const proof = {
    schemaVersion: 1,
    featureIds: ['harness-integration'],
    method: 'driver',
    verdict: 'pass',
    checks: checksFor(results),
    artifacts: [HARNESS_RESULTS],
  }
  const writeReport = (value) => fs.writeFile(path.join(evidenceDir, HARNESS_RESULTS), JSON.stringify(value))
  try {
    await writeReport(results)
    assert.deepEqual(assessProof(proof, { evidenceDir }), [])
    for (const id of ['managed-streaming', 'plugin-live-usage', 'harness-suite-exit']) {
      const missing = { ...proof, checks: proof.checks.filter((check) => check.id !== id) }
      assert.match(assessProof(missing, { evidenceDir }).join(), new RegExp(`requires passing ${id}`))
      const optional = { ...proof, checks: proof.checks.map((check) => check.id === id ? { ...check, required: false } : check) }
      assert.match(assessProof(optional, { evidenceDir }).join(), new RegExp(`requires passing ${id}`))
    }
    assert.match(assessProof({ ...proof, method: 'manual' }, { evidenceDir }).join(), /requires its managed driver/)
    assert.match(assessProof({ ...proof, artifacts: [] }, { evidenceDir }).join(), /requires harness-integration-results/)
    results.testResults[0].assertionResults[0].status = 'pending'
    await writeReport(results)
    assert.match(assessProof(proof, { evidenceDir }).join(), /Managed streaming proof/)
    results.testResults.shift()
    await writeReport(results)
    assert.match(assessProof(proof, { evidenceDir }).join(), /Managed streaming proof/)
    await fs.writeFile(path.join(evidenceDir, HARNESS_RESULTS), '{')
    assert.match(assessProof(proof, { evidenceDir }).join(), /missing or unreadable/)
    await fs.rm(path.join(evidenceDir, HARNESS_RESULTS))
    assert.match(assessProof(proof, { evidenceDir }).join(), /missing or unreadable/)
  } finally {
    await fs.rm(evidenceDir, { recursive: true, force: true })
  }
})

test('OpenRouter-only overrides inherited provider selection without resolving Vertex secrets', async () => {
  const inherited = {
    OCEANS_VERIFY_OPENROUTER_ONLY: '1',
    OCEANS_HARNESS_VERTEX_PROJECT: 'synthetic-project',
    GOOGLE_APPLICATION_CREDENTIALS: '/synthetic/credentials.json',
    OCEANS_HARNESS_BEDROCK: '1',
    OCEANS_HARNESS_BEDROCK_REGION: 'us-east-1',
    AWS_REGION: 'us-west-2',
    OPENROUTER_API_KEY: 'synthetic-openrouter-credential',
  }
  const providers = await providerEnvironment(inherited, () => assert.fail('must not resolve Vertex credentials'))
  const childEnv = { ...inherited, ...providers.env }
  assert.equal(childEnv.OCEANS_HARNESS_VERTEX_PROJECT, '')
  assert.equal(childEnv.GOOGLE_APPLICATION_CREDENTIALS, '')
  assert.equal(childEnv.OCEANS_HARNESS_BEDROCK, '')
  assert.equal(childEnv.OCEANS_HARNESS_BEDROCK_REGION, '')
  assert.equal(childEnv.OPENROUTER_API_KEY, inherited.OPENROUTER_API_KEY)
  assert.match(providers.source, /excluded/)
  await providers.cleanup()
})

test('default provider selection retains configured Vertex and Bedrock', async () => {
  const environment = {
    OCEANS_HARNESS_VERTEX_PROJECT: 'synthetic-project',
    GOOGLE_APPLICATION_CREDENTIALS: '/synthetic/credentials.json',
    OCEANS_HARNESS_BEDROCK: '1',
  }
  for (const flag of [undefined, '0']) {
    const providers = await providerEnvironment({ ...environment, OCEANS_VERIFY_OPENROUTER_ONLY: flag }, () => assert.fail('already configured'))
    assert.deepEqual({ ...environment, ...providers.env }, environment)
    assert.equal(providers.source, 'environment')
    await providers.cleanup()
  }
})

test('default Vertex resolution writes private temporary credentials and cleans them up', async () => {
  const credentials = '{"type":"service_account","project_id":"synthetic-project"}'
  const providers = await providerEnvironment({}, (name) => ({
    OCEANS_HARNESS_VERTEX_PROJECT: 'synthetic-project',
    OCEANS_HARNESS_VERTEX_SA_JSON: credentials,
  })[name] ?? '')
  const file = providers.env.GOOGLE_APPLICATION_CREDENTIALS
  try {
    assert.equal(providers.source, 'fnox')
    assert.equal(providers.env.OCEANS_HARNESS_VERTEX_PROJECT, 'synthetic-project')
    assert.equal(await fs.readFile(file, 'utf8'), credentials)
    assert.equal((await fs.stat(file)).mode & 0o777, 0o600)
  } finally {
    await providers.cleanup()
  }
  await assert.rejects(fs.stat(file), { code: 'ENOENT' })
})

test('external gateways cannot bypass managed streaming with either provider scope', async () => {
  for (const flag of [undefined, '1']) {
    await assert.rejects(providerEnvironment({
      GATEWAY_BASE_URL: 'http://127.0.0.1:38090',
      OCEANS_VERIFY_OPENROUTER_ONLY: flag,
    }, () => assert.fail('must reject before resolving credentials')), /GATEWAY_BASE_URL to be unset/)
  }
})
