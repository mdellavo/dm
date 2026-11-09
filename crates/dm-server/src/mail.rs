//! Sending email. Until SMTP is set up, mail is written to the log, which is what
//! development wants anyway.

use std::sync::Mutex;

use tracing::info;

pub struct Email {
    pub to: String,
    pub subject: String,
    pub body: String,
}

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
