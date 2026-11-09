#!/usr/bin/env bash
# Builds a release and puts it live on the server Terraform made:
#
#   1. builds the frontend (web/dist)
#   2. builds dm-server as a static x86_64 Linux binary in Docker, with the frontend
#      and the prompt library built into it
#   3. packs it into releases/<version>.tar.gz in S3
#   4. has the server install it through SSM Run Command, which restarts the game
#      and rolls back if it doesn't come up healthy
#
# Needs Docker running, Node, the AWS CLI signed in to the account, and
# `terraform apply` already done in deploy/terraform.
#
#   deploy/deploy.sh            build and deploy
#   deploy/deploy.sh --build    build and pack only, into deploy/out/
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
TF="$ROOT/deploy/terraform"
OUT="$ROOT/deploy/out"
cd "$ROOT"

for tool in docker npm git; do
  command -v "$tool" >/dev/null || { echo "deploy.sh needs $tool." >&2; exit 1; }
done
docker info >/dev/null 2>&1 || { echo "Docker isn't running. Start Docker Desktop and try again." >&2; exit 1; }

version="$(date -u +%Y%m%d-%H%M%S)-$(git rev-parse --short HEAD)"
if [[ -n "$(git status --porcelain)" ]]; then
  version="$version-dirty"
  echo "Note: deploying uncommitted changes as $version."
fi

echo "Building the frontend…"
(cd web && npm ci --no-fund --no-audit && npm run build)

echo "Building dm-server for x86_64 Linux…"
docker build --quiet --platform linux/amd64 -t dm-build -f deploy/build.Dockerfile deploy >/dev/null
docker run --rm --platform linux/amd64 \
  -v "$ROOT":/src -w /src \
  -v dm-cargo-registry:/usr/local/cargo/registry \
  -v dm-cargo-target:/target -e CARGO_TARGET_DIR=/target \
  dm-build sh -c 'cargo build --release --locked -p dm-server --features embed && cp /target/release/dm-server /src/deploy/dm-server.linux'

# The frontend and the prompts are inside the binary (the embed feature), so the
# release is that one file.
echo "Packing ${version}…"
stage="$OUT/$version"
mkdir -p "$stage"
mv deploy/dm-server.linux "$stage/dm-server"
tar -czf "$OUT/$version.tar.gz" -C "$stage" .
echo "Packed $OUT/$version.tar.gz"

if [[ "${1:-}" == "--build" ]]; then
  exit 0
fi

command -v aws >/dev/null || { echo "deploy.sh needs the AWS CLI." >&2; exit 1; }
output() { terraform -chdir="$TF" output -raw "$1"; }
bucket="$(output bucket)"
instance="$(output instance_id)"
region="$(output region)"

echo "Uploading to s3://$bucket/releases/…"
aws s3 cp --region "$region" --only-show-errors "$OUT/$version.tar.gz" "s3://$bucket/releases/$version.tar.gz"
aws s3 cp --region "$region" --only-show-errors "$OUT/$version.tar.gz" "s3://$bucket/releases/current.tar.gz"

echo "Installing on ${instance}…"
command_id="$(aws ssm send-command --region "$region" \
  --instance-ids "$instance" \
  --document-name AWS-RunShellScript \
  --comment "deploy $version" \
  --parameters "commands=[\"/usr/local/bin/dm-deploy releases/$version.tar.gz\"]" \
  --query Command.CommandId --output text)"

aws ssm wait command-executed --region "$region" --command-id "$command_id" --instance-id "$instance" || true
result() {
  aws ssm get-command-invocation --region "$region" --command-id "$command_id" --instance-id "$instance" --query "$1" --output text
}
status="$(result Status)"
result StandardOutputContent
if [[ "$status" != "Success" ]]; then
  result StandardErrorContent >&2
  echo "The deploy failed ($status)." >&2
  exit 1
fi
echo "Live at $(output url)"
