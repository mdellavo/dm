//! Sending email: sign-in links and invites. In development mail is written to the
//! log; deployed, it goes out through Amazon SES.

use std::sync::Mutex;

use anyhow::Result;
use aws_sdk_sesv2::types::{Body, Content, Destination, EmailContent, Message};
use tracing::{info, warn};

pub struct Email {
    pub to: String,
    pub subject: String,
    pub body: String,
}

/// Sends email without making the caller wait: a failure is logged, and the person
/// can always ask again.
pub trait Mailer: Send + Sync {
    fn send(&self, email: Email);
}

/// Logs each email instead of sending it.
pub struct LogMailer;

impl Mailer for LogMailer {
    fn send(&self, email: Email) {
        info!(to = %email.to, subject = %email.subject, "email (not sent):\n{}", email.body);
    }
}

/// Keeps what would be sent, for tests to read.
#[derive(Default)]
pub struct Outbox {
    pub sent: Mutex<Vec<Email>>,
}

impl Mailer for Outbox {
    fn send(&self, email: Email) {
        self.sent.lock().expect("outbox mutex poisoned").push(email);
    }
}

/// Sends through Amazon SES's API, with whatever AWS credentials the environment
/// provides: on EC2, the instance's role. The sending domain must be verified in
/// SES, and until the account leaves the SES sandbox, so must every recipient.
pub struct SesMailer {
    client: aws_sdk_sesv2::Client,
    /// Like `Dungeon Master <noreply@example.com>`.
    from: String,
}

impl SesMailer {
    pub async fn new(from: String) -> Self {
        let config = aws_config::load_from_env().await;
        Self { client: aws_sdk_sesv2::Client::new(&config), from }
    }
}

impl Mailer for SesMailer {
    fn send(&self, email: Email) {
        let (client, from) = (self.client.clone(), self.from.clone());
        tokio::spawn(async move {
            let to = email.to.clone();
            match send_ses(&client, &from, email).await {
                Ok(()) => info!(%to, "sent email"),
                Err(err) => warn!(%to, err = format!("{err:#}"), "couldn't send email"),
            }
        });
    }
}

async fn send_ses(client: &aws_sdk_sesv2::Client, from: &str, email: Email) -> Result<()> {
    let text = |data: String| Content::builder().data(data).charset("UTF-8").build();
    let message = Message::builder().subject(text(email.subject)?).body(Body::builder().text(text(email.body)?).build()).build();
    client
        .send_email()
        .from_email_address(from)
        .destination(Destination::builder().to_addresses(email.to).build())
        .content(EmailContent::builder().simple(message).build())
        .send()
        .await?;
    Ok(())
}
