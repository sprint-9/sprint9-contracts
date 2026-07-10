# Disaster Recovery Plan

## Overview
This document outlines the disaster recovery (DR) procedures for the sprint9 backend system, including RTO/RPO targets, backup procedures, and restoration steps.

## Recovery Objectives

| Component | RTO (Recovery Time) | RPO (Data Loss) | Priority |
|-----------|-------------------|-----------------|----------|
| API Service | 15 minutes | 0 seconds | P0 |
| Database | 1 hour | 5 minutes | P0 |
| Redis Cache | 5 minutes | N/A (ephemeral) | P1 |
| Stellar Indexer | 2 hours | 1 hour | P1 |

**SLA:** 99.9% uptime = 43 minutes downtime/month maximum

---

## Backup Strategy

### Database Backups

#### Automated Backups
```bash
# Daily full backups (3 AM UTC)
# Configured via CronJob in k8s/cronjobs/backup.yaml

apiVersion: batch/v1
kind: CronJob
metadata:
  name: postgres-backup
  namespace: sprint9
spec:
  schedule: "0 3 * * *"  # Daily at 3 AM UTC
  jobTemplate:
    spec:
      template:
        spec:
          containers:
          - name: backup
            image: postgres:15
            env:
            - name: PGHOST
              value: "postgres-primary.sprint9.svc.cluster.local"
            - name: PGDATABASE
              value: "sprint9"
            - name: PGUSER
              valueFrom:
                secretKeyRef:
                  name: postgres-credentials
                  key: username
            - name: PGPASSWORD
              valueFrom:
                secretKeyRef:
                  name: postgres-credentials
                  key: password
            command:
            - /bin/bash
            - -c
            - |
              set -e
              BACKUP_FILE="sprint9-db-$(date +%Y%m%d-%H%M%S).sql.gz"
              
              # Create backup
              pg_dump -Fc --no-owner --no-acl \
                | gzip > /tmp/$BACKUP_FILE
              
              # Upload to S3
              aws s3 cp /tmp/$BACKUP_FILE \
                s3://sprint9-backups/database/daily/$BACKUP_FILE
              
              # Keep last 30 days
              aws s3 ls s3://sprint9-backups/database/daily/ \
                | awk '{print $4}' \
                | head -n -30 \
                | xargs -I {} aws s3 rm s3://sprint9-backups/database/daily/{}
              
              echo "Backup completed: $BACKUP_FILE"
            volumeMounts:
            - name: backup-tmp
              mountPath: /tmp
          volumes:
          - name: backup-tmp
            emptyDir: {}
          restartPolicy: OnFailure
```

#### Point-in-Time Recovery (PITR)
- **WAL Archiving:** Enabled with 5-minute shipping interval
- **Retention:** 7 days of WAL archives
- **Location:** `s3://sprint9-backups/database/wal/`

#### Backup Verification
```bash
# Weekly backup restoration test (Sundays 2 AM UTC)
# Restores to isolated test environment and validates data integrity

kubectl create job --from=cronjob/backup-verification \
  verify-backup-$(date +%Y%m%d) -n sprint9
```

### Application State Backups

#### Configuration Backups
```bash
# Backup all ConfigMaps and Secrets (daily)
kubectl get configmaps,secrets -n sprint9 -o yaml \
  | gzip > config-backup-$(date +%Y%m%d).yaml.gz

aws s3 cp config-backup-$(date +%Y%m%d).yaml.gz \
  s3://sprint9-backups/config/
```

#### Smart Contract State
- **Blockchain Data:** Immutable on Stellar network (no backup needed)
- **Indexer State:** Stored in `pools` and `predictions` tables
- **Recovery:** Re-sync from blockchain (2-4 hours)

---

## Disaster Scenarios & Recovery Procedures

### Scenario 1: Database Corruption / Data Loss

**Detection:**
- Integrity check failures
- Query errors
- Application crashes

**Recovery Steps:**

1. **Assess Damage**
```bash
# Check database status
kubectl exec -n sprint9 postgres-primary-0 -- \
  psql -U sprint9 -c "SELECT pg_database_size('sprint9');"

# Check for corruption
kubectl exec -n sprint9 postgres-primary-0 -- \
  psql -U sprint9 -c "REINDEX DATABASE sprint9;"
```

2. **Determine Recovery Point**
```bash
# List available backups
aws s3 ls s3://sprint9-backups/database/daily/ --recursive

# Choose most recent valid backup
BACKUP_FILE="sprint9-db-20260710-030000.sql.gz"
```

3. **Restore from Backup**
```bash
# Stop application pods
kubectl scale deployment/sprint9-backend -n sprint9 --replicas=0

# Download backup
aws s3 cp s3://sprint9-backups/database/daily/$BACKUP_FILE /tmp/

# Drop and recreate database
kubectl exec -n sprint9 postgres-primary-0 -- \
  psql -U postgres -c "DROP DATABASE sprint9;"

kubectl exec -n sprint9 postgres-primary-0 -- \
  psql -U postgres -c "CREATE DATABASE sprint9;"

# Restore backup
gunzip < /tmp/$BACKUP_FILE | \
  kubectl exec -i -n sprint9 postgres-primary-0 -- \
  pg_restore -U sprint9 -d sprint9 --no-owner --no-acl

# Apply WAL archives for PITR (if needed)
# See: docs/operations/pitr-recovery.md
```

4. **Verify Restoration**
```bash
# Check row counts
kubectl exec -n sprint9 postgres-primary-0 -- \
  psql -U sprint9 -d sprint9 -c "
    SELECT 'pools' as table, COUNT(*) FROM pools
    UNION ALL
    SELECT 'predictions', COUNT(*) FROM predictions
    UNION ALL
    SELECT 'referrals', COUNT(*) FROM referrals;
  "

# Run data integrity tests
kubectl exec -n sprint9 postgres-primary-0 -- \
  psql -U sprint9 -d sprint9 -f /app/tests/data-integrity-check.sql
```

5. **Resume Service**
```bash
# Scale up application
kubectl scale deployment/sprint9-backend -n sprint9 --replicas=3

# Monitor health
kubectl logs -n sprint9 -l app=sprint9-backend -f | grep -i error
```

**Estimated Recovery Time:** 45-60 minutes  
**Data Loss:** Up to 5 minutes (last backup to incident)

---

### Scenario 2: Complete Kubernetes Cluster Failure

**Detection:**
- All pods unreachable
- Control plane down
- kubectl timeouts

**Recovery Steps:**

1. **Activate DR Cluster**
```bash
# Switch to DR cluster context
kubectl config use-context sprint9-dr-us-west-2

# Verify DR cluster health
kubectl get nodes
kubectl get pods -n sprint9
```

2. **Restore Latest Database Backup to DR**
```bash
# DR cluster already has read-replica running
# Promote read replica to primary
kubectl exec -n sprint9 postgres-replica-0 -- \
  pg_ctl promote -D /var/lib/postgresql/data

# Update connection strings
kubectl set env deployment/sprint9-backend -n sprint9 \
  sprint9_DATABASE_URL="postgresql://sprint9:xxx@postgres-replica-0:5432/sprint9"
```

3. **Update DNS / Traffic Routing**
```bash
# Update Route53 to point to DR cluster
aws route53 change-resource-record-sets \
  --hosted-zone-id Z1234567890ABC \
  --change-batch file://dns-failover.json

# dns-failover.json:
{
  "Changes": [{
    "Action": "UPSERT",
    "ResourceRecordSet": {
      "Name": "api.sprint9.app",
      "Type": "A",
      "AliasTarget": {
        "HostedZoneId": "Z0987654321XYZ",
        "DNSName": "sprint9-dr-lb.us-west-2.elb.amazonaws.com",
        "EvaluateTargetHealth": true
      }
    }
  }]
}
```

4. **Verify Traffic Routing**
```bash
# Check DNS propagation
dig api.sprint9.app

# Test API endpoint
curl https://api.sprint9.app/health

# Monitor traffic shift
watch -n 5 'kubectl top pods -n sprint9'
```

**Estimated Recovery Time:** 15-30 minutes  
**Data Loss:** Up to 5 minutes (replication lag)

---

### Scenario 3: Stellar RPC Extended Outage

**Detection:**
- Health checks show `"rpc": "unreachable"`
- Indexer worker logs RPC timeouts

**Recovery Steps:**

1. **Switch to Backup RPC**
```bash
# Update to secondary RPC endpoint
kubectl set env deployment/sprint9-backend -n sprint9 \
  sprint9_STELLAR_RPC_URL=https://horizon-backup.stellar.org

# Restart pods to pick up new config
kubectl rollout restart deployment/sprint9-backend -n sprint9
```

2. **If All Public RPCs Down: Deploy Self-Hosted Horizon**
```bash
# Deploy captive core Horizon instance
kubectl apply -f k8s/horizon-instance.yaml

# Update backend to use internal Horizon
kubectl set env deployment/sprint9-backend -n sprint9 \
  sprint9_STELLAR_RPC_URL=http://horizon-internal.sprint9.svc:8000
```

3. **Resume Event Indexing**
```bash
# Check indexer caught up
kubectl logs -n sprint9 -l app=sprint9-backend | grep "stellar_listener"

# Verify latest indexed ledger matches network
curl http://horizon-internal:8000/ledgers?order=desc&limit=1
```

**Estimated Recovery Time:** 30 minutes (backup RPC) or 2-4 hours (self-hosted)  
**Data Loss:** Events during outage (will be re-synced)

---

### Scenario 4: Secrets Compromise

**Detection:**
- Unauthorized API access
- Suspicious database connections
- Security alert from secrets manager

**Immediate Actions:**

1. **Rotate All Secrets**
```bash
# Rotate database password
kubectl exec -n sprint9 postgres-primary-0 -- \
  psql -U postgres -c "ALTER USER sprint9 PASSWORD 'NEW_SECURE_PASSWORD';"

# Update secret
kubectl create secret generic sprint9-secrets \
  --from-literal=database-url="postgresql://sprint9:NEW_SECURE_PASSWORD@..." \
  --dry-run=client -o yaml | kubectl apply -f -

# Rotate JWT signing key
NEW_JWT_SECRET=$(openssl rand -base64 32)
kubectl patch secret sprint9-secrets -n sprint9 \
  -p="{\"data\":{\"jwt-secret\":\"$(echo -n $NEW_JWT_SECRET | base64)\"}}"

# Force restart all pods to pick up new secrets
kubectl rollout restart deployment/sprint9-backend -n sprint9
```

2. **Revoke Compromised Tokens**
```bash
# If JWT IDs tracked in database
kubectl exec -n sprint9 postgres-primary-0 -- \
  psql -U sprint9 -d sprint9 -c "
    INSERT INTO revoked_tokens (jti, revoked_at)
    SELECT jti, NOW() FROM active_sessions
    WHERE created_at < NOW() - INTERVAL '1 hour';
  "
```

3. **Audit Access Logs**
```bash
# Export logs for forensics
kubectl logs -n sprint9 -l app=sprint9-backend \
  --since=24h > incident-logs-$(date +%Y%m%d).log

# Search for suspicious activity
grep -E "401|403|Invalid token" incident-logs-*.log
```

**Estimated Recovery Time:** 1-2 hours  
**Data Loss:** None (secrets rotation doesn't affect data)

---

## Testing & Drills

### Monthly DR Drill Schedule

| Week | Scenario | Participants | Duration |
|------|----------|-------------|----------|
| 1st | Database restore test | Backend team | 1 hour |
| 2nd | Cluster failover drill | DevOps + Backend | 2 hours |
| 3rd | Secrets rotation | Security + Backend | 1 hour |
| 4th | Full disaster scenario | All hands | 3 hours |

### DR Drill Checklist
```markdown
- [ ] Schedule drill with team (minimum 3 days notice)
- [ ] Prepare test environment (isolated from production)
- [ ] Document start time and initial state
- [ ] Execute recovery procedures step-by-step
- [ ] Record actual vs. expected RTO/RPO
- [ ] Identify gaps or improvements
- [ ] Update runbooks with learnings
- [ ] Schedule follow-up if issues found
```

---

## Monitoring & Alerting

### Backup Health Monitoring
```yaml
# Alert if backup fails
- alert: BackupJobFailed
  expr: |
    kube_job_status_failed{job_name=~"postgres-backup-.*"} > 0
  for: 5m
  labels:
    severity: critical
  annotations:
    summary: "Database backup job failed"
    action: "Check backup logs and re-run manually"

# Alert if backup is stale
- alert: BackupStale
  expr: |
    (time() - max(backup_last_success_timestamp)) > 86400
  labels:
    severity: warning
  annotations:
    summary: "No successful backup in 24 hours"
```

### Data Replication Lag
```yaml
- alert: DatabaseReplicationLag
  expr: |
    pg_replication_lag_seconds > 300
  for: 5m
  labels:
    severity: warning
  annotations:
    summary: "Database replication lag is {{ $value }}s (> 5 min)"
```

---

## Contact Information

### Escalation Chain
1. **On-Call Engineer:** PagerDuty rotation
2. **Backend Lead:** @backend-lead (Slack)
3. **Infrastructure Lead:** @infra-lead (Slack)
4. **CTO:** @cto (for P0 incidents > 1 hour)

### External Contacts
- **AWS Support:** 1-800-XXX-XXXX (Premium Support)
- **Stellar Network:** #validators on Stellar Dev Discord
- **Database Vendor:** PostgreSQL commercial support contract

---

## Compliance & Audit Trail

### Backup Logs
- All backup operations logged to `s3://sprint9-audit/backup-logs/`
- Retention: 7 years (regulatory requirement)

### Change Log
- All DR procedure executions tracked in Jira
- Post-mortems published to `docs/postmortems/`

### Annual DR Audit
- Scheduled for Q4 each year
- Third-party audit of DR capabilities
- Compliance certification for SOC 2 Type II

---

## Related Documentation
- [Runbook: High Error Rate](./runbooks/high-error-rate.md)
- [Database Administration Guide](./database-admin.md)
- [Security Incident Response](./security-incident-response.md)
- [Kubernetes Operations Manual](./k8s-operations.md)

