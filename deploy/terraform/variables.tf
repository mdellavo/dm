variable "domain_name" {
  description = "Where the game is played, like dm.example.com. Email is sent from this domain too."
  type        = string
}

variable "zone_name" {
  description = "The Route 53 hosted zone the domain is in, like example.com. Can be the same as domain_name."
  type        = string
}

variable "create_zone" {
  description = "Create the hosted zone. Leave false if it already exists in Route 53 (for example, because the domain was registered there)."
  type        = bool
  default     = false
}

variable "region" {
  description = "AWS region for everything, SES included."
  type        = string
  default     = "us-east-1"
}

variable "name" {
  description = "Prefix for resource names and tags."
  type        = string
  default     = "dm"
}

variable "instance_type" {
  description = "EC2 instance type: an x86_64 one, since that's what the server is built for. t3a.micro (1 GB) leaves room; t3a.nano (0.5 GB) costs half."
  type        = string
  default     = "t3a.micro"
}

variable "ubuntu_version" {
  description = "Ubuntu LTS release for the server, as in Canonical's image names."
  type        = string
  default     = "24.04"
}

variable "root_volume_gb" {
  description = "Size of the instance's disk. The database is small; most of this is the OS."
  type        = number
  default     = 10
}

variable "mail_from_name" {
  description = "The name sign-in emails come from."
  type        = string
  default     = "Dungeon Master"
}

variable "mail_from_local_part" {
  description = "The address emails come from is this, @ domain_name."
  type        = string
  default     = "noreply"
}

variable "cost_limit_usd" {
  description = "DM_COST_LIMIT_USD: every game pauses once estimated Claude spend reaches it."
  type        = number
  default     = 10
}

variable "game_cost_limit_usd" {
  description = "DM_GAME_COST_LIMIT_USD: a game pauses once its rounds have cost this much. 0 for no limit."
  type        = number
  default     = 5
}

variable "user_daily_cost_usd" {
  description = "DM_USER_DAILY_COST_USD: a player's games pause once the games they own have cost this much in a day. 0 for no limit."
  type        = number
  default     = 2
}

variable "model" {
  description = "DM_MODEL: the Claude model the DM plays with."
  type        = string
  default     = "claude-opus-5-5"
}

variable "effort" {
  description = "DM_EFFORT: how hard the DM thinks (low, medium, high, xhigh or max), or empty for the model's default. Thinking is most of a round's cost."
  type        = string
  default     = "low"

  validation {
    condition     = contains(["", "low", "medium", "high", "xhigh", "max"], var.effort)
    error_message = "effort is low, medium, high, xhigh, max, or empty for the model's default."
  }
}

variable "admins" {
  description = "Emails of the people who may open the admin panel, written to /etc/dm/admins on first boot."
  type        = list(string)
  default     = []

  validation {
    condition     = alltrue([for email in var.admins : can(regex("^[^@\\s]+@[^@\\s]+$", email))])
    error_message = "Each admin is an email address."
  }
}

variable "max_active_games" {
  description = "DM_MAX_ACTIVE_GAMES: games not yet over, server-wide."
  type        = number
  default     = 20
}

variable "acme_email" {
  description = "Email for Let's Encrypt's certificate notices. Optional."
  type        = string
  default     = ""
}

variable "vpc_id" {
  description = "The VPC to put the server in, to share one with other infrastructure. Leave unset for the account's default VPC."
  type        = string
  default     = null
}

variable "subnet_id" {
  description = "A public subnet of vpc_id (one routed to an internet gateway) for the server. Needed when vpc_id is set; with the default VPC, AWS picks one."
  type        = string
  default     = null
}

variable "manage_app_record" {
  description = "Create the A record for domain_name. Set false when another project manages it (point it at the public_ip output); the SES records stay here either way."
  type        = bool
  default     = true
}

variable "verified_recipients" {
  description = "Addresses to verify with SES, so the server can email them while the account is still in the SES sandbox (before production access). SES emails each one a link to click."
  type        = list(string)
  default     = []
}

variable "google_client_id" {
  description = "DM_GOOGLE_CLIENT_ID: the client ID of a Google OAuth client (Web application) whose authorized redirect URI is https://<domain_name>/api/auth/google/callback. Its secret goes in Parameter Store (see secrets.tf). Empty for no Google sign-in."
  type        = string
  default     = ""
}
