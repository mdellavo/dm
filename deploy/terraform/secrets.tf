# The Claude API key lives in SSM Parameter Store, encrypted. Terraform only makes
# the parameter, with a placeholder; set the real key yourself, so it never passes
# through Terraform or its state:
#
#   aws ssm put-parameter --overwrite --type SecureString \
#     --name /dm/anthropic-api-key --value 'sk-ant-...'
#
# The server reads it each time dm-server starts.

resource "aws_ssm_parameter" "anthropic_api_key" {
  name        = "/${var.name}/anthropic-api-key"
  description = "The Claude API key dm-server plays rounds with"
  type        = "SecureString"
  value       = "unset"

  lifecycle {
    ignore_changes = [value]
  }
}
