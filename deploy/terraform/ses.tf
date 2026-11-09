# Email from noreply@domain_name, signed with DKIM, with its own MAIL FROM
# subdomain so SPF lines up, and a DMARC policy.
#
# New SES accounts start in the sandbox: they can only send to verified addresses,
# 200 a day. Before real players can sign in, request production access in the SES
# console (Account dashboard, "Request production access").

locals {
  mail_from_address = "${var.mail_from_local_part}@${var.domain_name}"
  mail_from_domain  = "mail.${var.domain_name}"
}

resource "aws_sesv2_email_identity" "domain" {
  email_identity = var.domain_name
}

resource "aws_route53_record" "dkim" {
  count   = 3
  zone_id = local.zone_id
  name    = "${aws_sesv2_email_identity.domain.dkim_signing_attributes[0].tokens[count.index]}._domainkey.${var.domain_name}"
  type    = "CNAME"
  ttl     = 600
  records = ["${aws_sesv2_email_identity.domain.dkim_signing_attributes[0].tokens[count.index]}.dkim.amazonses.com"]
}

resource "aws_sesv2_email_identity_mail_from_attributes" "domain" {
  email_identity         = aws_sesv2_email_identity.domain.email_identity
  mail_from_domain       = local.mail_from_domain
  behavior_on_mx_failure = "USE_DEFAULT_VALUE"
}

resource "aws_route53_record" "mail_from_mx" {
  zone_id = local.zone_id
  name    = local.mail_from_domain
  type    = "MX"
  ttl     = 600
  records = ["10 feedback-smtp.${var.region}.amazonses.com"]
}

resource "aws_route53_record" "mail_from_spf" {
  zone_id = local.zone_id
  name    = local.mail_from_domain
  type    = "TXT"
  ttl     = 600
  records = ["v=spf1 include:amazonses.com ~all"]
}

resource "aws_route53_record" "dmarc" {
  zone_id = local.zone_id
  name    = "_dmarc.${var.domain_name}"
  type    = "TXT"
  ttl     = 600
  records = ["v=DMARC1; p=quarantine; adkim=r; aspf=r"]
}

# While the account is in the SES sandbox, mail only goes to verified addresses.
# Each one here gets an email from AWS with a link that verifies it. Not needed once
# production access is granted.
resource "aws_sesv2_email_identity" "recipient" {
  for_each       = toset(var.verified_recipients)
  email_identity = each.value
}
