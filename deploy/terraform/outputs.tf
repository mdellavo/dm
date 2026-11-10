output "url" {
  description = "Where the game is played."
  value       = "https://${var.domain_name}"
}

output "public_ip" {
  value = aws_eip.server.public_ip
}

output "instance_id" {
  description = "For deploy.sh, and for a shell: aws ssm start-session --target <id>"
  value       = aws_instance.server.id
}

output "bucket" {
  description = "Releases and database backups."
  value       = aws_s3_bucket.data.bucket
}

output "region" {
  value = var.region
}

output "api_key_parameter" {
  description = "Put the Claude API key here (see secrets.tf)."
  value       = aws_ssm_parameter.anthropic_api_key.name
}

output "mail_from" {
  value = "${var.mail_from_name} <${local.mail_from_address}>"
}

output "name_servers" {
  description = "If create_zone is true: point the domain's registrar at these."
  value       = var.create_zone ? aws_route53_zone.this[0].name_servers : []
}

output "google_secret_parameter" {
  description = "For signing in with Google: put the OAuth client's secret here (see secrets.tf)."
  value       = aws_ssm_parameter.google_client_secret.name
}

output "vapid_key_parameter" {
  description = "For notifications: put the server's push key here (see secrets.tf)."
  value       = aws_ssm_parameter.vapid_private_key.name
}
