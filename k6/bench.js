// Cenários de carga do benchmark PHP vs Rust.
// Uso (via ./bench.sh): k6 run -e TEST=detail -e TARGET=rust -e BASE_URL=http://api-rust:8080 bench.js
import http from 'k6/http';
import { check } from 'k6';

const TEST = __ENV.TEST || 'detail';
const TARGET = __ENV.TARGET || 'unknown';
const BASE = __ENV.BASE_URL || 'http://api-rust:8080';
const DURATION = __ENV.DURATION || '60s';

const vus = (fallback) => (__ENV.VUS ? parseInt(__ENV.VUS, 10) : fallback);
const constant = (n) => ({ executor: 'constant-vus', vus: vus(n), duration: DURATION });

// Carga "fechada": N usuários fazendo requisições em loop, sem pausa.
// Mede o throughput máximo que cada runtime aguenta com os mesmos recursos.
const SCENARIOS = {
  detail: constant(50),   // 1. busca por PK -> o banco domina
  list: constant(50),     // 2. listagem paginada com join
  eloquent: constant(50), // 2b. mesma listagem via Eloquent (só PHP)
  summary: constant(16),  // 3. ~100k linhas agregadas na aplicação
  export: constant(4),    // 4. streaming de 1M de linhas em CSV
  ramp: {                 // 5. rampa de usuários simultâneos
    executor: 'ramping-vus',
    startVUs: 10,
    stages: [
      { duration: '30s', target: 50 },
      { duration: '30s', target: 150 },
      { duration: '30s', target: 300 },
      { duration: '30s', target: 500 },
      { duration: '30s', target: 500 },
    ],
  },
};

if (!SCENARIOS[TEST]) {
  throw new Error(`TEST inválido: ${TEST}. Use: ${Object.keys(SCENARIOS).join(', ')}`);
}

export const options = {
  scenarios: { [TEST]: SCENARIOS[TEST] },
  // Sem a tag "url": com ids aleatórios ela criaria milhões de séries no Prometheus.
  systemTags: ['status', 'method', 'name', 'scenario', 'expected_response', 'error_code'],
  summaryTrendStats: ['avg', 'med', 'p(95)', 'p(99)', 'max'],
  discardResponseBodies: TEST === 'export',
  noConnectionReuse: false,
};

const rand = (min, max) => Math.floor(Math.random() * (max - min + 1)) + min;
const pad = (n) => String(n).padStart(2, '0');

function monthStart(index) {
  // index 0 = 2021-01
  return `${2021 + Math.floor(index / 12)}-${pad((index % 12) + 1)}-01`;
}

const requests = {
  detail: () => http.get(`${BASE}/api/orders/${rand(1, 1000000)}`, { tags: { name: 'detail' } }),
  list: () => http.get(`${BASE}/api/orders?page=${rand(1, 200)}`, { tags: { name: 'list' } }),
  eloquent: () => http.get(`${BASE}/api/eloquent/orders?page=${rand(1, 200)}`, { tags: { name: 'eloquent' } }),
  summary: () => {
    const start = rand(0, 53); // janelas de 6 meses entre 2021-01 e 2025-12
    return http.get(`${BASE}/api/reports/summary?from=${monthStart(start)}&to=${monthStart(start + 6)}`, {
      tags: { name: 'summary' },
      timeout: '120s',
    });
  },
  export: () => http.get(`${BASE}/api/export.csv`, { tags: { name: 'export' }, timeout: '300s' }),
  ramp: () => http.get(`${BASE}/api/orders?page=${rand(1, 200)}`, { tags: { name: 'ramp' } }),
};

export default function () {
  const res = requests[TEST]();
  check(res, { 'status 200': (r) => r.status === 200 });
}

// Resumo compacto: vai pro terminal e pra results/<test>-<target>.json (usado pelo scripts/report.sh).
export function handleSummary(data) {
  const m = data.metrics;
  const d = m.http_req_duration ? m.http_req_duration.values : {};
  const result = {
    test: TEST,
    target: TARGET,
    requests: m.http_reqs ? m.http_reqs.values.count : 0,
    rps: m.http_reqs ? Number(m.http_reqs.values.rate.toFixed(1)) : 0,
    p50_ms: Number((d.med || 0).toFixed(2)),
    p95_ms: Number((d['p(95)'] || 0).toFixed(2)),
    p99_ms: Number((d['p(99)'] || 0).toFixed(2)),
    max_ms: Number((d.max || 0).toFixed(2)),
    error_rate: m.http_req_failed ? Number(m.http_req_failed.values.rate.toFixed(4)) : 0,
    finished_at: new Date().toISOString(),
  };

  const line =
    `\n  ${TARGET.padEnd(8)} ${TEST.padEnd(9)} ` +
    `${String(result.rps).padStart(9)} req/s   p50 ${result.p50_ms} ms   p95 ${result.p95_ms} ms   ` +
    `p99 ${result.p99_ms} ms   erros ${(result.error_rate * 100).toFixed(2)}%\n\n`;

  return {
    stdout: line,
    [`/results/${TEST}-${TARGET}.json`]: JSON.stringify(result, null, 2),
  };
}
