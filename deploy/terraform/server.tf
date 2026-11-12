# One small x86_64 EC2 instance runs everything: Caddy for HTTPS, dm-server, and
# Litestream copying the database to S3. user_data.sh.tftpl sets it up on first
# boot; deploy.sh ships releases to it.

locals {
  caddy_version      = "2.11.7"
  caddy_sha512       = "a7a433a1b133efc3c8d10eb0b99d52a24b5ef5c322dc77f5282182b1c0402139ab83f3a99f0c52409df77d20123fb0b523edad8a66d8f5e49136197bf61ef0e7"
  litestream_version = "0.5.17"
  litestream_sha256  = "a191a0928884d1820fab1f866ede1d0d5811c323d0587bf863a43481a82a7668"
}

# The latest Ubuntu LTS image for amd64 from Canonical at the time the instance is
# made. Later images don't replace it; Ubuntu's unattended upgrades keep it patched.
data "aws_ssm_parameter" "ubuntu" {
  name = "/aws/service/canonical/ubuntu/server/${var.ubuntu_version}/stable/current/amd64/hvm/ebs-gp3/ami-id"
}

resource "aws_instance" "server" {
  ami                    = data.aws_ssm_parameter.ubuntu.value
  instance_type          = var.instance_type
  iam_instance_profile   = aws_iam_instance_profile.server.name
  vpc_security_group_ids = [aws_security_group.web.id]
  subnet_id              = var.subnet_id

  # First boot downloads packages and the release before the Elastic IP is attached,
  # and not every subnet hands out public addresses itself. The Elastic IP replaces
  # this one once it's attached.
  associate_public_ip_address = true

  # Standard credits: a busy spell slows the server down instead of billing extra.
  credit_specification {
    cpu_credits = "standard"
  }

  metadata_options {
    http_endpoint = "enabled"
    http_tokens   = "required"
  }

  root_block_device {
    volume_size = var.root_volume_gb
    volume_type = "gp3"
    encrypted   = true
  }

  user_data = templatefile("${path.module}/user_data.sh.tftpl", {
    domain              = var.domain_name
    region              = var.region
    bucket              = aws_s3_bucket.data.bucket
    api_key_parameter   = aws_ssm_parameter.anthropic_api_key.name
    google_client_id    = var.google_client_id
    google_secret_param = aws_ssm_parameter.google_client_secret.name
    vapid_key_param     = aws_ssm_parameter.vapid_private_key.name
    mail_from           = "${var.mail_from_name} <${local.mail_from_address}>"
    model               = var.model
    effort              = var.effort
    admins              = join("\n", var.admins)
    cost_limit_usd      = var.cost_limit_usd
    game_cost_limit_usd = var.game_cost_limit_usd
    user_daily_cost_usd = var.user_daily_cost_usd
    max_active_games    = var.max_active_games
    acme_email          = var.acme_email
    caddy_version       = local.caddy_version
    caddy_sha512        = local.caddy_sha512
    litestream_version  = local.litestream_version
    litestream_sha256   = local.litestream_sha256
  })

  # Setup runs once, on first boot. Changing it later shouldn't rebuild the server
  # (and lose its disk); change files on the server instead, or replace it on purpose.
  lifecycle {
    ignore_changes = [ami, user_data]

    precondition {
      condition     = !can(regex("^[a-z]+[0-9]+g[a-z]*\\.", var.instance_type))
      error_message = "The server is built for x86_64, so instance_type can't be a Graviton (arm64) type like t4g.micro."
    }

    precondition {
      condition     = var.vpc_id == null || var.subnet_id != null
      error_message = "With vpc_id set, set subnet_id too: a public subnet of that VPC."
    }

    precondition {
      condition     = var.subnet_id == null || try(data.aws_subnet.server[0].vpc_id == data.aws_vpc.this.id, false)
      error_message = "subnet_id isn't in the VPC (vpc_id, or the default VPC if that's unset)."
    }
  }

  tags = {
    Name = "${var.name}-server"
  }
}

resource "aws_eip" "server" {
  domain   = "vpc"
  instance = aws_instance.server.id

  tags = {
    Name = "${var.name}-server"
  }
}
