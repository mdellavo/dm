# One server needs little network: the default VPC will do, or an existing VPC and
# public subnet (vpc_id and subnet_id), to sit alongside other infrastructure. The
# only ways in are HTTP (redirected to HTTPS) and HTTPS; administration goes through
# SSM Session Manager, so there's no SSH port to open or keys to manage.

data "aws_vpc" "this" {
  id      = var.vpc_id
  default = var.vpc_id == null ? true : null
}

data "aws_subnet" "server" {
  count = var.subnet_id == null ? 0 : 1
  id    = var.subnet_id
}
resource "aws_security_group" "web" {
  name        = "${var.name}-web"
  description = "HTTP and HTTPS to the game server"
  vpc_id      = data.aws_vpc.this.id
}

resource "aws_vpc_security_group_ingress_rule" "http" {
  security_group_id = aws_security_group.web.id
  cidr_ipv4         = "0.0.0.0/0"
  from_port         = 80
  to_port           = 80
  ip_protocol       = "tcp"
  description       = "HTTP, for certificates and redirects"
}

resource "aws_vpc_security_group_ingress_rule" "https" {
  security_group_id = aws_security_group.web.id
  cidr_ipv4         = "0.0.0.0/0"
  from_port         = 443
  to_port           = 443
  ip_protocol       = "tcp"
  description       = "HTTPS"
}

resource "aws_vpc_security_group_egress_rule" "all" {
  security_group_id = aws_security_group.web.id
  cidr_ipv4         = "0.0.0.0/0"
  ip_protocol       = "-1"
  description       = "Claude, SES, S3, SSM, packages"
}
