/**
 * K6 Load Test Suite for sprint9 Backend
 * 
 * Tests the system under realistic production load:
 * - Sustained 1000 req/s for 10 minutes
 * - Mixed read/write traffic patterns
 * - Validates latency SLOs (P95 < 500ms, P99 < 1s)
 * 
 * Run with: k6 run --out json=results.json tests/load/k6-load-test.js
 */

import http from 'k6/http';
import { check, sleep } from 'k6';
import { Rate, Trend, Counter } from 'k6/metrics';

// Custom metrics
const errorRate = new Rate('errors');
const poolListLatency = new Trend('pool_list_latency');
const poolDetailLatency = new Trend('pool_detail_latency');
const healthCheckLatency = new Trend('health_check_latency');
const requestCount = new Counter('request_count');

// Test configuration
export const options = {
  stages: [
    { duration: '2m', target: 100 },   // Ramp up to 100 users
    { duration: '5m', target: 500 },   // Ramp up to 500 users
    { duration: '10m', target: 1000 }, // Sustained load: 1000 users
    { duration: '3m', target: 500 },   // Ramp down
    { duration: '2m', target: 0 },     // Cooldown
  ],
  thresholds: {
    'http_req_duration': ['p(95)<500', 'p(99)<1000'], // SLO: P95 < 500ms, P99 < 1s
    'http_req_failed': ['rate<0.01'],                  // Error rate < 1%
    'errors': ['rate<0.01'],
    'pool_list_latency': ['p(95)<600'],
    'pool_detail_latency': ['p(95)<400'],
    'health_check_latency': ['p(95)<100'],
  },
};

const BASE_URL = __ENV.BASE_URL || 'http://localhost:3000';

// Test data pools
const poolIds = Array.from({ length: 100 }, (_, i) => i + 1);
const categories = ['Sports', 'Crypto', 'Politics', 'Entertainment'];

export default function () {
  const scenario = Math.random();
  
  if (scenario < 0.4) {
    // 40% - List pools (hot path)
    testListPools();
  } else if (scenario < 0.7) {
    // 30% - Get pool details
    testPoolDetails();
  } else if (scenario < 0.85) {
    // 15% - User predictions
    testUserPredictions();
  } else if (scenario < 0.95) {
    // 10% - Protocol stats
    testProtocolStats();
  } else {
    // 5% - Health check
    testHealthCheck();
  }

  sleep(Math.random() * 2); // Random think time 0-2s
}

function testListPools() {
  const category = categories[Math.floor(Math.random() * categories.length)];
  const sortBy = ['popular', 'new', 'ending_soon'][Math.floor(Math.random() * 3)];
  
  const url = `${BASE_URL}/api/v1/pools?category=${category}&sort_by=${sortBy}&limit=20`;
  const startTime = Date.now();
  const response = http.get(url);
  const duration = Date.now() - startTime;
  
  poolListLatency.add(duration);
  requestCount.add(1);
  
  const success = check(response, {
    'pools list status 200': (r) => r.status === 200,
    'pools list has data': (r) => JSON.parse(r.body).data !== undefined,
  });
  
  errorRate.add(!success);
}

function testPoolDetails() {
  const poolId = poolIds[Math.floor(Math.random() * poolIds.length)];
  
  const url = `${BASE_URL}/api/v1/pools/${poolId}`;
  const startTime = Date.now();
  const response = http.get(url);
  const duration = Date.now() - startTime;
  
  poolDetailLatency.add(duration);
  requestCount.add(1);
  
  const success = check(response, {
    'pool detail status 200 or 404': (r) => r.status === 200 || r.status === 404,
    'pool detail valid JSON': (r) => {
      try {
        JSON.parse(r.body);
        return true;
      } catch {
        return false;
      }
    },
  });
  
  errorRate.add(!success);
}

function testUserPredictions() {
  // Simulate random user addresses
  const userId = `GABC${Math.floor(Math.random() * 10000)}`;
  
  const url = `${BASE_URL}/api/v1/users/${userId}/predictions?limit=20`;
  const response = http.get(url);
  
  requestCount.add(1);
  
  const success = check(response, {
    'user predictions status ok': (r) => r.status === 200 || r.status === 404,
  });
  
  errorRate.add(!success);
}

function testProtocolStats() {
  const url = `${BASE_URL}/api/v1/stats`;
  const response = http.get(url);
  
  requestCount.add(1);
  
  const success = check(response, {
    'stats status 200': (r) => r.status === 200,
    'stats has TVL': (r) => JSON.parse(r.body).data?.total_value_locked !== undefined,
  });
  
  errorRate.add(!success);
}

function testHealthCheck() {
  const url = `${BASE_URL}/health`;
  const startTime = Date.now();
  const response = http.get(url);
  const duration = Date.now() - startTime;
  
  healthCheckLatency.add(duration);
  requestCount.add(1);
  
  const success = check(response, {
    'health status ok': (r) => r.status === 200 || r.status === 503,
    'health has status field': (r) => JSON.parse(r.body).status !== undefined,
  });
  
  errorRate.add(!success);
}

export function handleSummary(data) {
  return {
    'stdout': textSummary(data, { indent: ' ', enableColors: true }),
    'load-test-results.json': JSON.stringify(data),
    'load-test-summary.html': htmlReport(data),
  };
}

// Helper to generate HTML report
function htmlReport(data) {
  const metrics = data.metrics;
  return `
<!DOCTYPE html>
<html>
<head>
  <title>sprint9 Load Test Report</title>
  <style>
    body { font-family: Arial, sans-serif; margin: 40px; background: #f5f5f5; }
    .container { max-width: 1200px; margin: 0 auto; background: white; padding: 30px; border-radius: 8px; }
    h1 { color: #333; border-bottom: 3px solid #007bff; padding-bottom: 10px; }
    .metric { display: flex; justify-content: space-between; padding: 12px; border-bottom: 1px solid #eee; }
    .metric:hover { background: #f8f9fa; }
    .metric-name { font-weight: 600; color: #555; }
    .metric-value { color: #007bff; font-weight: bold; }
    .pass { color: #28a745; }
    .fail { color: #dc3545; }
    .section { margin-top: 30px; }
    .summary { background: #e7f3ff; padding: 20px; border-radius: 8px; margin-bottom: 30px; }
  </style>
</head>
<body>
  <div class="container">
    <h1>🚀 sprint9 Backend Load Test Report</h1>
    
    <div class="summary">
      <h2>Test Summary</h2>
      <div class="metric">
        <span class="metric-name">Total Requests:</span>
        <span class="metric-value">${metrics.http_reqs.values.count}</span>
      </div>
      <div class="metric">
        <span class="metric-name">Success Rate:</span>
        <span class="metric-value ${(1 - metrics.http_req_failed.values.rate) >= 0.99 ? 'pass' : 'fail'}">
          ${((1 - metrics.http_req_failed.values.rate) * 100).toFixed(2)}%
        </span>
      </div>
      <div class="metric">
        <span class="metric-name">Test Duration:</span>
        <span class="metric-value">${(data.state.testRunDurationMs / 60000).toFixed(1)} minutes</span>
      </div>
    </div>
    
    <div class="section">
      <h2>📊 Response Time SLOs</h2>
      <div class="metric">
        <span class="metric-name">P50 Latency:</span>
        <span class="metric-value">${metrics.http_req_duration.values['p(50)'].toFixed(2)}ms</span>
      </div>
      <div class="metric">
        <span class="metric-name">P95 Latency (SLO: < 500ms):</span>
        <span class="metric-value ${metrics.http_req_duration.values['p(95)'] < 500 ? 'pass' : 'fail'}">
          ${metrics.http_req_duration.values['p(95)'].toFixed(2)}ms
        </span>
      </div>
      <div class="metric">
        <span class="metric-name">P99 Latency (SLO: < 1000ms):</span>
        <span class="metric-value ${metrics.http_req_duration.values['p(99)'] < 1000 ? 'pass' : 'fail'}">
          ${metrics.http_req_duration.values['p(99)'].toFixed(2)}ms
        </span>
      </div>
    </div>
    
    <div class="section">
      <h2>🎯 Endpoint Performance</h2>
      <div class="metric">
        <span class="metric-name">Pool List P95:</span>
        <span class="metric-value">${metrics.pool_list_latency.values['p(95)'].toFixed(2)}ms</span>
      </div>
      <div class="metric">
        <span class="metric-name">Pool Detail P95:</span>
        <span class="metric-value">${metrics.pool_detail_latency.values['p(95)'].toFixed(2)}ms</span>
      </div>
      <div class="metric">
        <span class="metric-name">Health Check P95:</span>
        <span class="metric-value">${metrics.health_check_latency.values['p(95)'].toFixed(2)}ms</span>
      </div>
    </div>
    
    <div class="section">
      <h2>⚠️ Error Analysis</h2>
      <div class="metric">
        <span class="metric-name">Total Errors:</span>
        <span class="metric-value ${metrics.errors.values.rate < 0.01 ? 'pass' : 'fail'}">
          ${(metrics.errors.values.rate * 100).toFixed(3)}%
        </span>
      </div>
    </div>
  </div>
</body>
</html>
  `;
}

function textSummary(data, options) {
  // Simplified text summary for console
  return `
📊 Load Test Summary
═══════════════════════════════════════════
Requests: ${data.metrics.http_reqs.values.count}
Success Rate: ${((1 - data.metrics.http_req_failed.values.rate) * 100).toFixed(2)}%
P95 Latency: ${data.metrics.http_req_duration.values['p(95)'].toFixed(2)}ms
P99 Latency: ${data.metrics.http_req_duration.values['p(99)'].toFixed(2)}ms
Error Rate: ${(data.metrics.errors.values.rate * 100).toFixed(3)}%
═══════════════════════════════════════════
  `;
}

