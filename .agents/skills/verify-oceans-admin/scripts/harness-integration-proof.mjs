import { readFileSync } from 'node:fs'
import path from 'node:path'
import { fileURLToPath } from 'node:url'

export const HARNESS_RESULTS = 'harness-integration-results.json'
const suiteDir = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '../../../../tests/harness-integration')
const streamingFile = path.join(suiteDir, 'src/streaming.test.ts')

export function isStreamingFile(name) {
  return typeof name === 'string' && path.resolve(suiteDir, name) === streamingFile
}

export function streamingCheck(report) {
  const files = (report.testResults ?? []).filter((file) => isStreamingFile(file.name))
  const tests = files.flatMap((file) => file.assertionResults ?? [])
  const passed = tests.filter((test) => test.status === 'passed').length
  return {
    id: 'managed-streaming',
    status: files.length === 1 && files[0].status === 'passed' && tests.length > 0 && passed === tests.length ? 'pass' : 'fail',
    observed: `${files.length} streaming files; ${passed}/${tests.length} tests passed`,
    expected: 'one src/streaming.test.ts file with every test passing; no skips',
  }
}

// Recheck the report, not just the driver's summary, when evidence is consumed.
export function assessHarnessIntegration(proof, evidenceDir) {
  const required = ['harness-suite-exit', 'plugin-live-usage', 'managed-streaming']
  const problems = required
    .filter((id) => !proof.checks?.some((check) => check.id === id && check.status === 'pass' && check.required !== false))
    .map((id) => `Harness integration requires passing ${id}`)
  if (proof.method !== 'driver') problems.push('Harness integration requires its managed driver')
  if (!evidenceDir || !proof.artifacts?.includes(HARNESS_RESULTS)) {
    return [...problems, `Harness integration requires ${HARNESS_RESULTS}`]
  }
  let report
  try {
    report = JSON.parse(readFileSync(path.join(evidenceDir, HARNESS_RESULTS), 'utf8'))
    if (!Array.isArray(report?.testResults)) throw new Error('Missing test results')
  } catch {
    return [...problems, 'Harness integration report is missing or unreadable']
  }
  if (streamingCheck(report).status !== 'pass') {
    problems.push('Managed streaming proof is missing, empty, failed, or skipped')
  }
  return problems
}
