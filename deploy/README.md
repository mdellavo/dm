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
| **IAM** | An instance role that can: read releases from the bucket; read and write backups; send email from `noreply@<domain>` only; read the API key, Google client secret and push key parameters; and use SSM, for a shell and for deploys. No access keys anywhere. |
| **S3** | One private, encrypted, versioned bucket. `releases/` expires after 90 days, and old backup versions after 30. |
| **SES** | The domain as a sending identity with DKIM, a `mail.<domain>` MAIL FROM with SPF, and a DMARC record. |
| **Route 53** | The `A` record for the domain, and the email records. It can create the hosted zone or use one you have. |
| **SSM Parameter Store** | `/dm/anthropic-api-key`, `/dm/google-client-secret` and `/dm/vapid-private-key`, SecureStrings you fill in yourself, so secrets never pass through Terraform. |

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

   **Alongside other infrastructure:** the server goes in the account's default VPC
   unless `vpc_id` and `subnet_id` name another VPC and one of its public subnets.
   The zone can be one another Terraform project manages: this one only looks it up
   and adds records for `domain_name` and the names under it. Use a subdomain, like
   `dm.example.com`, so nothing it adds clashes with the zone's own records, such as
   an existing TXT record at the zone's apex. If the other project should own the
   domain's `A` record, set `manage_app_record = false` and point its record at the
   `public_ip` output. If this project already made the record, first run
   `terraform state rm aws_route53_record.app`, or the next `apply` deletes it.

2. **Add the Claude API key.** It goes straight into Parameter Store, never into
   Terraform:
   ```sh
   aws ssm put-parameter --overwrite --type SecureString \
     --name "$(terraform output -raw api_key_parameter)" --value 'sk-ant-...'
   ```

3. **Get out of the SES sandbox.** New accounts can only send to verified addresses.
   - In the SES console, open "Account dashboard", then "Request production
     access", and describe it as transactional sign-in email.
   - Until it's approved, SES sends only to verified addresses. Otherwise the
     server logs `MessageRejected: Email address is not verified` and the sign-in
     email never arrives. To test, add your address to `verified_recipients` in
     `terraform.tfvars`, run `terraform apply`, and click the link in the email
     from AWS.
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
| Stop a deploy | Ctrl-C. It stops the build container too. Only one deploy runs at a time: a second one refuses to start while the first is running, and a lock left by a deploy that was killed is cleared automatically. |
| A shell on the server | `aws ssm start-session --target $(terraform -chdir=deploy/terraform output -raw instance_id)` (needs the Session Manager plugin) |
| Logs | See [Logs](#logs) |
| Change a setting | Edit `/etc/dm/dm.env` on the server, then `systemctl restart dm` |
| Rotate the API key or Google's client secret | `put-parameter` again, then `systemctl restart dm` |
| Update the OS | Security updates install themselves (Ubuntu's unattended upgrades). For the rest: `sudo apt update && sudo apt upgrade` |
| Read the game logs | `GET /api/games/{slug}/log` as the game's owner |

## Logs

The server has no SSH. Logs are reached through SSM Session Manager, which needs the
AWS CLI signed in and the
[Session Manager plugin](https://docs.aws.amazon.com/systems-manager/latest/userguide/session-manager-working-with-install-plugin.html)
(`brew install --cask session-manager-plugin` on a Mac).

Open a shell on the server:

```sh
aws ssm start-session --target "$(terraform -chdir=deploy/terraform output -raw instance_id)"
```

Then, on the server:

| | |
| --- | --- |
| The game server, live | `sudo journalctl -u dm -f` |
| The game server, recently | `sudo journalctl -u dm --since "1 hour ago"` |
| HTTPS and the certificate | `sudo journalctl -u caddy -f` |
| Database backups to S3 | `sudo journalctl -u litestream` |
| Fetching the API key at startup | `sudo journalctl -u dm-secrets` |
| First-boot setup (check this first on a new instance) | `sudo cat /var/log/dm-setup.log` |

To run one command and print its output without opening a shell:

```sh
instance=$(terraform -chdir=deploy/terraform output -raw instance_id)
id=$(aws ssm send-command --instance-ids "$instance" \
  --document-name AWS-RunShellScript \
  --parameters 'commands=["journalctl -u dm -n 100 --no-pager"]' \
  --query Command.CommandId --output text)
sleep 3
aws ssm get-command-invocation --command-id "$id" --instance-id "$instance" \
  --query StandardOutputContent --output text
```

**Game logs** are a different thing: they record how Claude played each round (the
prompt, every tool call and the cost). A game's owner can read them in the browser at
`https://<domain>/api/games/<slug>/log`.

## Notifications

Players can turn on a notification for when a round is played (Web Push). It needs a
key for the server, which you make once and keep: browsers subscribe to it, so a new
key means everyone turning notifications on again.

1. **Make the key,** from the repository:
   ```sh
   cargo run -p dm-server -- vapid-key
   ```
   It prints the private key, to keep secret, and the public key browsers get.
2. **Put the private key in Parameter Store**, after `terraform apply`:
   ```sh
   aws ssm put-parameter --overwrite --type SecureString \
     --name "$(terraform output -raw vapid_key_parameter)" --value '<the DM_VAPID_PRIVATE_KEY value>'
   ```
3. **Deploy** a release that has notifications (`deploy/deploy.sh`), and restart.

A server made before notifications existed doesn't fetch the key yet, because the
first-boot script only runs once. Either replace it (`terraform apply
-replace=aws_instance.server`), or run this in a shell on it, after step 2:

```sh
sudo tee -a /usr/local/bin/dm-secrets >/dev/null <<'SCRIPT'
vapid=$(/snap/bin/aws ssm get-parameter --region us-east-1 --name /dm/vapid-private-key --with-decryption --query Parameter.Value --output text 2>/dev/null || true)
if [ -n "$vapid" ] && [ "$vapid" != unset ]; then printf 'DM_VAPID_PRIVATE_KEY=%s\n' "$vapid" >> /run/dm/secrets.env; fi
SCRIPT
sudo systemctl restart dm
sudo journalctl -u dm -n 20 | grep -i notifications   # should say "notifications are on"
```

Notifications go out from the server to the push services (Google, Mozilla, Apple,
Microsoft) over HTTPS. The security group already allows all outbound traffic, so
nothing else needs opening.

## Signing in with Google

This is optional: email sign-in works without it.

1. **Make an OAuth client** in Google Cloud Console, as in the main README's
   [Signing in with Google](../README.md#signing-in-with-google), with
   `https://<domain_name>/api/auth/google/callback` as its redirect URI.
2. **Give Terraform the client ID** in `terraform.tfvars`, then apply:
   ```sh
   google_client_id = "1234-abc.apps.googleusercontent.com"
   ```
3. **Put the client secret in Parameter Store**, like the API key:
   ```sh
   aws ssm put-parameter --overwrite --type SecureString \
     --name "$(terraform output -raw google_secret_parameter)" --value 'GOCSPX-...'
   ```
4. **Deploy** a release that has Google sign-in (`deploy/deploy.sh`).

A server made after step 2 is already set up. A server made before it isn't, because
the first-boot script only runs once. Either replace it (`terraform apply
-replace=aws_instance.server`, which restores the database from its backup), or run
this in a shell on it:

```sh
echo 'DM_GOOGLE_CLIENT_ID=1234-abc.apps.googleusercontent.com' | sudo tee -a /etc/dm/dm.env
sudo tee -a /usr/local/bin/dm-secrets >/dev/null <<'SCRIPT'
google=$(/snap/bin/aws ssm get-parameter --region us-east-1 --name /dm/google-client-secret --with-decryption --query Parameter.Value --output text 2>/dev/null || true)
if [ -n "$google" ] && [ "$google" != unset ]; then printf 'DM_GOOGLE_CLIENT_SECRET=%s\n' "$google" >> /run/dm/secrets.env; fi
SCRIPT
sudo systemctl restart dm
sudo journalctl -u dm -n 20 | grep -i google   # should say "signing in with Google is on"
```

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
