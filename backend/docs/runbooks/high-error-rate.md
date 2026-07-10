# Runbook: High 5xx Error Rate

## Alert Description
**Severity:** Critical  
**SLO Impact:** Yes - affects 99.9% availability SLO  
**Trigger:** 5xx error rate > 1% sustained for 2 minutes

## Symptoms
- Users experiencing "Internal Server Error" responses
- Elevated 5xx metrics in Prometheus/Grafana
- PagerDuty alert triggered
- Sentry error spike

## Impact Assessment
**User Impact:** High - Users cannot complete transactions  
**Business Impact:** Revenue loss, reputation damage  
**Expected Duration:** 15-45 minutes (based on historical incidents)

---

## Immediate Actions (First 5 Minutes)

### 1. **Acknowledge the Alert**
```bash
# Acknowledge in PagerDuty
pagerduty incident acknowledge <INCIDENT_ID>
```

### 2. **Check Current Error Rate**
```bash
# Query Prometheus
curl -s 'http://prometheus:9090/api/v1/query?query=rate(app_http_requests_total{status=~"5.."}[5m])/rate(app_http_requests_total[5m])' | jq .

# Or use Grafana dashboard
open https://grafana.sprint9.app/d/backend-overview
```

### 3. **Identify Error Pattern**
Check which endpoints are failing:
```bash
kubectl logs -n sprint9 -l app=sprint9-backend --tail=100 | grep -i error

# Check Sentry for error grouping
open https://sentry.io/organizations/sprint9/issues/
```

### 4. **Quick Health Check**
```bash
# Check all dependencies
kubectl exec -n sprint9 deploy/sprint9-backend -- curl -s localhost:3000/health | jq .

# Expected output should show:
# - db: "ok"
# - rpc: "ok"  
# - redis: "ok"
# - price_cache: "ok"
```

---

## Root Cause Analysis

### Scenario A: Database Connection Exhaustion
**Indicators:**
- Error logs contain "connection pool timeout"
- `app_memory_used_bytes / app_memory_total_bytes > 0.90`

**Resolution:**
```bash
# Check current pool usage
kubectl exec -n sprint9 deploy/sprint9-backend -- \
  curl -s localhost:3000/metrics | grep db_connections

# Immediate fix: Scale up replicas to distribute load
kubectl scale deployment/sprint9-backend -n sprint9 --replicas=5

# Long-term fix: Increase pool size
kubectl set env deployment/sprint9-backend -n sprint9 \
  sprint9_DB_MAX_CONNECTIONS=30
```

### Scenario B: Stellar RPC Down
**Indicators:**
- Health check shows `"rpc": "unreachable"`
- Logs show timeout errors to Stellar RPC

**Resolution:**
```bash
# Switch to backup RPC endpoint
kubectl set env deployment/sprint9-backend -n sprint9 \
  sprint9_STELLAR_RPC_URL=https://horizon-testnet.stellar.org

# Monitor recovery
kubectl rollout status deployment/sprint9-backend -n sprint9
```

### Scenario C: Redis Cache Failure
**Indicators:**
- Health check shows `"redis": "unreachable"`
- System still partially functional (cache is fail-open)

**Resolution:**
```bash
# Restart Redis if unhealthy
kubectl rollout restart statefulset/redis -n sprint9

# Backend will continue operating (degraded performance)
# Monitor latency increase:
curl 'http://prometheus:9090/api/v1/query?query=histogram_quantile(0.95,rate(app_http_request_duration_seconds_bucket[5m]))'
```

### Scenario D: Recent Deployment Regression
**Indicators:**
- Error rate spiked immediately after deployment
- Sentry errors show new code paths

**Resolution:**
```bash
# Immediate rollback to previous version
kubectl rollout undo deployment/sprint9-backend -n sprint9

# Verify rollback success
kubectl rollout status deployment/sprint9-backend -n sprint9

# Check error rate dropped
watch -n 5 'curl -s http://prometheus:9090/api/v1/query?query=rate(app_http_requests_total{status=~"5.."}[2m]) | jq .'
```

### Scenario E: Memory Leak / OOM Kills
**Indicators:**
- Pods restarting frequently
- `kubectl get events` shows OOMKilled

**Resolution:**
```bash
# Check pod restarts
kubectl get pods -n sprint9 -l app=sprint9-backend

# Increase memory limits temporarily
kubectl set resources deployment/sprint9-backend -n sprint9 \
  --limits=memory=4Gi

# Restart pods to apply
kubectl rollout restart deployment/sprint9-backend -n sprint9

# Investigate memory leak in next sprint
```

---

## Verification Steps

### 1. Confirm Error Rate Dropped
```bash
# Check 5-minute error rate
curl -s 'http://prometheus:9090/api/v1/query?query=rate(app_http_requests_total{status=~"5.."}[5m])/rate(app_http_requests_total[5m])' | jq .

# Should be < 0.001 (0.1%)
```

### 2. Validate All Dependencies Healthy
```bash
kubectl exec -n sprint9 deploy/sprint9-backend -- \
  curl -s localhost:3000/health | jq '.dependencies'

# All should show "ok"
```

### 3. Check User-Facing Metrics
```bash
# P95 latency should be < 500ms
curl 'http://prometheus:9090/api/v1/query?query=histogram_quantile(0.95,rate(app_http_request_duration_seconds_bucket[5m]))'

# Success rate should be > 99%
```

---

## Communication Templates

### Slack Update (Incident Channel)
```
🚨 HIGH ERROR RATE INCIDENT - INVESTIGATING

Status: Investigating / Identified / Monitoring / Resolved
Impact: [X]% of API requests failing
Root Cause: [Database / RPC / Deployment / TBD]
ETA: [15 minutes / Under investigation]
Action: [Scaled up pods / Rolled back / Switched RPC]

Next update in 10 minutes.
```

### Status Page Update
```
[INVESTIGATING] API Intermittent Errors
We are currently investigating elevated error rates on the sprint9 API.
Users may experience failed transactions. We are actively working on resolution.

Updated: [Timestamp]
```

---

## Post-Incident Actions

### 1. Create Post-Mortem
```bash
# Use template
cp docs/templates/postmortem.md docs/postmortems/$(date +%Y-%m-%d)-high-error-rate.md
```

### 2. Update Metrics
- Record incident duration
- Calculate SLO error budget consumption
- Document mean time to recovery (MTTR)

### 3. Follow-up Tasks
- [ ] Review and tune alerting thresholds
- [ ] Add additional monitoring for identified gap
- [ ] Schedule capacity planning review
- [ ] Update runbook with new learnings

---

## Prevention Strategies

### Short-term (This Sprint)
1. Add circuit breakers for Stellar RPC calls
2. Implement connection pool monitoring alerts
3. Add canary deployments for 10% traffic

### Long-term (Next Quarter)
1. Implement multi-region failover
2. Add chaos engineering tests (kill pods during load test)
3. Build predictive alerting with ML anomaly detection

---

## Related Links
- [Grafana Dashboard](https://grafana.sprint9.app/d/backend-overview)
- [Sentry Errors](https://sentry.io/organizations/sprint9/issues/)
- [Prometheus Alerts](http://prometheus:9090/alerts)
- [Deployment History](https://argocd.sprint9.app/applications/backend)

## Escalation
- Primary On-Call: Check PagerDuty schedule
- Backend Lead: @backend-lead on Slack
- CTO: @cto (for P0 incidents > 1 hour)

