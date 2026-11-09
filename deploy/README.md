# Deploying to AWS

The game runs on one small EC2 instance. It has to be a single process, because its
database is a SQLite file and its round scheduler, presence and event broadcast live
in memory.

```
                    ┌─────────────── EC2 (Ubuntu 24.04, t3a.micro) ──────────────┐
players ── HTTPS ──▶│ Caddy :443 ──▶ dm-server 127.0.0.1:8080 ──▶ /var/lib/dm/dm.db │
                    │  (Let's Encrypt)      │    │                   │              │
                    └───────────────────────┼────┼───────────────────┼──────────────┘
                                            │    │              Litestream
                                Claude API ◀┘    └▶ SES (email)      │
                                                                     ▼
                         S3 bucket: releases/ (from deploy.sh), backups/ (the database)
```

What Terraform (`deploy/terraform`) makes:

| | |
| --- | --- |
| **EC2** | One instance with an Elastic IP, encrypted gp3 disk, IMDSv2 only, and standard CPU credits, so a busy spell slows it down rather than billing extra. Only ports 80 and 443 are open. |
| **IAM** | An instance role that can: read releases from the bucket; read and write backups; send email from `noreply@<domain>` only; read the API key parameter; and use SSM, for a shell and for deploys. No access keys anywhere. |
| **S3** | One private, encrypted, versioned bucket. `releases/` expires after 90 days, and old backup versions after 30. |
| **SES** | The domain as a sending identity with DKIM, a `mail.<domain>` MAIL FROM with SPF, and a DMARC record. |
| **Route 53** | The `A` record for the domain, and the email records. It can create the hosted zone or use one you have. |
| **SSM Parameter Store** | `/dm/anthropic-api-key`, a SecureString you fill in yourself, so the key never passes through Terraform. |

On first boot, the instance:
- installs Caddy and Litestream (pinned versions, checked against their published
  checksums)
- creates a `dm` user and the systemd services
- restores the database from S3 if there's a backup
- puts the latest release live if one has been uploaded

## Cost

These are approximate us-east-1 on-demand prices; check current pricing.

| | Per month |
| --- | --- |
| t3a.micro (AMD, 2 vCPU, 1 GB). A t3a.nano (0.5 GB) is about $3.45. | ~$6.85 |
| Public IPv4 (the Elastic IP) | ~$3.65 |
| 10 GB gp3 disk | ~$0.80 |
| Route 53 hosted zone, if you create one | $0.50 |
| S3, SES, SSM | a few cents |
| **Hosting total** | **~$11.30–11.80, or ~$7.90–8.40 with t3a.nano** |
| Claude | 5–8¢ a round. `cost_limit_usd` (default $10) caps it. |

## First deploy

You need Terraform 1.5 or later, the AWS CLI signed in to your account, Docker
running, Node, and a domain.

1. **Configure.**
   ```sh
   cd deploy/terraform
   cp terraform.tfvars.example terraform.tfvars   # set domain_name and zone_name
   terraform init
   terraform plan
   terraform apply
   ```
   If the domain's DNS isn't in Route 53 yet, set `create_zone = true`. Then point
   the registrar's name servers at the `name_servers` output, and run `apply` again
   once DNS has moved (the SES and DNS records wait on it).

2. **Add the Claude API key.** It goes straight into Parameter Store, never into
   Terraform:
   ```sh
   aws ssm put-parameter --overwrite --type SecureString \
     --name "$(terraform output -raw api_key_parameter)" --value 'sk-ant-...'
   ```

3. **Get out of the SES sandbox.** New accounts can only send to verified addresses.
   - In the SES console, open "Account dashboard", then "Request production
     access", and describe it as transactional sign-in email.
   - Until it's approved, verify your own address under "Verified identities" to
     test with.
   - The domain verifies itself through the DKIM records, usually within an hour.

4. **Deploy.**
   ```sh
   deploy/deploy.sh
   ```
   It builds the frontend, then a static Linux binary with the frontend and prompts
   built in (in Docker), so the release is one file. It uploads that to S3 and has the
   server install it. A restart waits for any round being played to finish, up to two
   minutes, so no one's actions are lost. If the new version doesn't come up healthy
   within 30 seconds, the server rolls back to the previous one.

   The first build compiles every dependency and takes 10–20 minutes. Later ones reuse
   Docker's cache.

5. **Play.** Open the `url` output. Caddy gets the HTTPS certificate on the first
   request, which takes a few seconds.

## Day to day

| | |
| --- | --- |
| Deploy a new version | `deploy/deploy.sh` |
| Build without deploying | `deploy/deploy.sh --build` (output in `deploy/out/`) |
| A shell on the server | `aws ssm start-session --target $(terraform -chdir=deploy/terraform output -raw instance_id)` (needs the Session Manager plugin) |
| Logs | `journalctl -u dm -f`, `journalctl -u caddy`, `journalctl -u litestream`, and `/var/log/dm-setup.log` for first boot |
| Change a setting | Edit `/etc/dm/dm.env` on the server, then `systemctl restart dm` |
| Rotate the API key | `put-parameter` again, then `systemctl restart dm` |
| Update the OS | Security updates install themselves (Ubuntu's unattended upgrades). For the rest: `sudo apt update && sudo apt upgrade` |
| Read the game logs | `GET /api/games/{slug}/log` as the game's owner |

## Backups and recovery

Litestream streams every change to the database to `s3://<bucket>/backups/` within
seconds.

- **Restoring a new instance:** `dm-restore.service` restores the database
  automatically if `/var/lib/dm/dm.db` is missing. Replacing the instance with
  `terraform apply -replace=aws_instance.server` therefore brings the game back as it
  was: the next boot restores the database and installs `releases/current.tar.gz`.
- **Restoring to a point in time,** on the server:
  ```sh
  sudo systemctl stop dm litestream
  sudo mv /var/lib/dm/dm.db /var/lib/dm/dm.db.bad
  sudo litestream restore -config /etc/litestream.yml -timestamp 2026-11-09T12:00:00Z /var/lib/dm/dm.db
  sudo chown dm:dm /var/lib/dm/dm.db* && sudo systemctl start litestream dm
  ```

## Things to know

- **The startup script runs once.** Terraform ignores later changes to it and to the
  AMI, so the server and its disk aren't rebuilt by accident. To apply a changed
  script, either edit the files on the server or replace the instance (which is safe,
  given the backups).
- **Terraform state is local** (`deploy/terraform/terraform.tfstate`, git-ignored). It
  holds no secrets, but keep it safe, or move it to an S3 backend (see
  `versions.tf`).
- **Email in development** is still written to the log. The server only uses SES when
  `DM_MAIL=ses`, which the deployed `/etc/dm/dm.env` sets.
- **How the app's files are served:** there's no S3 website, CDN or nginx. Caddy
  passes every request to dm-server, which serves the frontend from inside its binary.
  Every file has an `ETag`, so a browser that already has it gets a `304` with no body.
  Vite's hashed bundles (`/assets/*`) are cached for a year, tilesets for a day, and
  the page itself is rechecked on every load, so a deploy shows up straight away.
  Caddy compresses responses (zstd or gzip), except event streams.
- **Per-IP rate limits** use the client's address as Caddy passes it on.
  `DM_TRUST_PROXY=true` (set in `/etc/dm/dm.env`) tells the server to trust the last
  `X-Forwarded-For` entry, and only when the connection comes from localhost.
- **Budgets:** `game_cost_limit_usd` ($5) and `user_daily_cost_usd` ($2) in
  `terraform.tfvars` cap what one game, and the games one person owns, can spend on
  Claude. `cost_limit_usd` ($10) caps the whole server. Once the server exists, change
  them in `/etc/dm/dm.env` and restart.
