# Service Level Objectives (SLOs)

## Overview
This document defines the Service Level Objectives for the sprint9 backend API. These SLOs represent our commitment to service quality and guide operational decisions.

## SLO Hierarchy

```
SLI (Indicator) → SLO (Objective) → SLA (Agreement)
     ↓                  ↓                  ↓
   Measure          Internal goal      Customer promise
```

---

## Availability SLO

### Objective
**99.9% availability over 30-day rolling window**

### Error Budget
- **Monthly:** 43.2 minutes of downtime
- **Weekly:** 10.1 minutes of downtime
- **Daily:** 1.4 minutes of downtime

### Measurement (SLI)
```promql
# Availability = successful requests / total requests
slo:availability:ratio = 1 - (
  sum(rate(app_http_requests_total{status=~"5.."}[30d]))
  /
  sum(rate(app_http_requests_total[30d]))
)
```

### Exclusions
The following are **not** counted against availability SLO:
- Planned maintenance windows (announced 72h in advance)
- Client errors (4xx status codes except 429)
- DDoS attacks (traffic exceeding 10x normal baseline)
- Upstream blockchain network outages (if < 2 hours)

### Violation Response
If availability drops below 99.9%:
1. **Freeze non-critical deployments** until recovery
2. Root cause analysis within 24 hours
3. Post-mortem published within 72 hours
4. Remediation plan created within 1 week

---

## Latency SLO

### Objective
**P95 latency < 500ms for all API endpoints**  
**P99 latency < 1000ms for all API endpoints**

### Measurement (SLI)
```promql
# P95 latency across all endpoints
slo:latency_p95:milliseconds = histogram_quantile(0.95,
  sum(rate(app_http_request_duration_seconds_bucket[5m])) by (le)
) * 1000

# P99 latency across all endpoints
slo:latency_p99:milliseconds = histogram_quantile(0.99,
  sum(rate(app_http_request_duration_seconds_bucket[5m])) by (le)
) * 1000
```

### Per-Endpoint Targets

| Endpoint | P50 | P95 | P99 |
|----------|-----|-----|-----|
| GET /health | <50ms | <100ms | <200ms |
| GET /api/v1/pools | <100ms | <300ms | <600ms |
| GET /api/v1/pools/:id | <80ms | <250ms | <500ms |
| GET /api/v1/stats | <150ms | <400ms | <800ms |
| GET /api/v1/users/:id/predictions | <200ms | <500ms | <1000ms |
| POST /api/v1/indexer/* | <300ms | <800ms | <1500ms |

### Violation Response
If P95 latency exceeds 500ms for > 10 minutes:
1. Check database query performance
2. Verify Redis cache hit rates
3. Review recent deployments
4. Consider horizontal scaling

---

## Error Rate SLO

### Objective
**< 1% error rate (5xx responses) over 5-minute window**

### Measurement (SLI)
```promql
# Error rate percentage
slo:error_rate:percentage = (
  sum(rate(app_http_requests_total{status=~"5.."}[5m]))
  /
  sum(rate(app_http_requests_total[5m]))
) * 100
```

### Violation Response
If error rate exceeds 1%:
1. Immediate page to on-call engineer
2. Check health of all dependencies (DB, Redis, RPC)
3. Review error logs in Sentry
4. Consider rollback if recent deployment

---

## Throughput SLO

### Objective
**Support 1000 requests/second sustained load**  
**Support 2000 requests/second burst for 5 minutes**

### Measurement (SLI)
```promql
# Current request rate
slo:throughput:requests_per_second = sum(rate(app_http_requests_total[1m]))
```

### Capacity Planning
- **Green:** < 700 req/s (30% headroom)
- **Yellow:** 700-900 req/s (planning needed)
- **Red:** > 900 req/s (scale immediately)

### Scaling Triggers
- CPU utilization > 70% for 5 minutes → scale up
- Request rate > 800 req/s → add 2 pods
- Queue depth > 100 → add 3 pods

---

## Data Durability SLO

### Objective
**99.999% data durability (RPO < 5 minutes)**

### Backup Strategy
- Daily full backups (retained 30 days)
- WAL archiving every 5 minutes
- Cross-region replication (async, < 10s lag)

### Measurement
```promql
# Backup staleness (seconds since last successful backup)
backup_staleness_seconds = time() - backup_last_success_timestamp
```

### Violation Response
If backup fails:
1. Alert within 15 minutes
2. Retry backup immediately
3. Escalate if 3 consecutive failures
4. Never deploy if backups failing

---

## Dependency Health SLO

### PostgreSQL
- **Availability:** 99.95%
- **Connection pool utilization:** < 80%
- **Query latency P95:** < 50ms

### Redis Cache
- **Availability:** 99.9% (fail-open, non-critical)
- **Hit rate:** > 70%
- **Latency P95:** < 10ms

### Stellar RPC
- **Availability:** 99.5% (external dependency)
- **Fallback to backup RPC:** < 30 seconds
- **Sync lag:** < 2 ledgers (~10 seconds)

---

## SLO Reporting

### Daily Dashboard
https://grafana.sprint9.app/d/slo-daily

**Metrics shown:**
- Current availability (30-day)
- Error budget remaining
- P95/P99 latency trends
- Error rate by endpoint

### Weekly Review
Every Monday 10 AM:
- Review previous week's SLO compliance
- Identify near-misses (>90% error budget consumed)
- Plan improvements for low-scoring areas

### Monthly Report
First Friday of month:
- Full SLO compliance report
- Error budget analysis
- Capacity forecast for next quarter
- Customer impact summary

---

## Error Budget Policy

### Budget Calculation
```
Error Budget = (1 - SLO) × Total Time

For 99.9% SLO over 30 days:
Error Budget = 0.001 × 30 days = 43.2 minutes
```

### Budget Consumption Alerts

| Budget Remaining | Action |
|------------------|--------|
| 75-100% | Normal operations, all changes allowed |
| 50-75% | Review risky changes, increase monitoring |
| 25-50% | Freeze non-critical features, focus on reliability |
| 0-25% | All hands on deck, rollback recent changes |
| < 0% | **SLO breach** - post-mortem required |

### Budget Reset
- Error budgets reset on 1st of each month
- Historical trend tracked for capacity planning
- Negative budget carried forward for 1 month only

---

## SLO vs SLA

### Our SLO (Internal): 99.9%
- What we aim for internally
- Guides operational decisions
- More strict than customer promise

### Customer SLA (External): 99.5%
- What we promise customers
- Includes service credits if breached
- Provides buffer for maintenance

**Buffer:** 0.4% (5.76 hours/month) for:
- Planned maintenance
- Minor incidents
- Upstream issues

---

## Improving SLOs

### When to Tighten SLOs
- Consistently meeting SLO with > 50% error budget remaining
- Customer expectations have increased
- Competitors offering better SLAs
- System maturity has improved significantly

### When to Relax SLOs
- Consistently burning > 90% of error budget
- Unrealistic given architecture constraints
- Blocking necessary innovation
- Not aligned with customer needs

### Process
1. Propose SLO change in engineering review
2. Model impact on operations (costs, time)
3. Get stakeholder sign-off (eng + product + customer success)
4. Update documentation and alerting
5. Announce change 30 days in advance

---

## SLO Tooling

### Monitoring
- **Grafana:** Real-time SLO dashboards
- **Prometheus:** SLI data collection and alerting
- **Sentry:** Error tracking and grouping

### Alerting
```yaml
# Example: SLO burn rate alert
- alert: HighBurnRate
  expr: |
    (
      (1 - slo:availability:ratio) / 0.001
    ) > 10
  for: 5m
  labels:
    severity: critical
  annotations:
    summary: "Burning error budget at 10x normal rate"
    description: "At this rate, monthly budget will be exhausted in {{ $value | humanizeDuration }}"
```

### On-Call Runbooks
- [High Error Rate](./runbooks/high-error-rate.md)
- [High Latency](./runbooks/high-latency.md)
- [Database Issues](./runbooks/database-issues.md)
- [Dependency Failures](./runbooks/dependency-failures.md)

---

## Questions & Contact

**SLO Owner:** Backend Engineering Lead (@backend-lead)  
**On-Call Rotation:** PagerDuty schedule  
**Slack Channel:** #backend-slo

**Related Documents:**
- [Disaster Recovery Plan](./operations/disaster-recovery.md)
- [Monitoring Guide](./operations/monitoring.md)
- [Incident Response](./runbooks/incident-response.md)

