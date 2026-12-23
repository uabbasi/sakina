//! Sakina's local privacy policy and CaMeL direct-reader authorization.
//!
//! The host supplies a privacy floor from the sources read in this turn and
//! any prior turns it includes. Text inspection can only raise that floor.
//! A trusted user instruction can still be private. External content has no
//! authority to select a policy, grant consent or name a destination.
#![forbid(unsafe_code)]

pub mod agent;
mod classify;
pub use classify::classify;

/// Join independently derived labels with `max`. Never reset the label when
/// replacing an input with a summary, translation or other derived output.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Privacy {
    Public,
    Personal,
    Sensitive,
    Restricted,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Policy {
    Device,
    Review,
    Smart,
    Paused,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Decision {
    Local,
    Cloud,
    Review,
    Search,
    Blocked,
}

/// A selected passage always comes from a personal source. A message-only
/// request uses an empty excerpt. Include all inherited labels in provenance.
pub fn classify_request(question: &str, excerpt: &str, provenance: Privacy) -> Privacy {
    let label = provenance.max(classify(question));
    if excerpt.is_empty() {
        label
    } else {
        label.max(Privacy::Personal).max(classify(excerpt))
    }
}

/// Suggest an action before any provider is contacted. The absence of a local
/// engine cannot grant permission to share a protected input.
pub fn decide(policy: Policy, privacy: Privacy, local_ready: bool, cloud_ready: bool) -> Decision {
    if privacy == Privacy::Restricted {
        Decision::Blocked
    } else if policy == Policy::Paused {
        Decision::Search
    } else if cloud_ready && permits_cloud(policy, privacy, false) {
        Decision::Cloud
    } else if local_ready {
        Decision::Local
    } else if cloud_ready && policy == Policy::Review && permits_cloud(policy, privacy, true) {
        Decision::Review
    } else {
        Decision::Search
    }
}

/// Reviewed means the owner approved this exact disclosure. Enabling a
/// provider, signing in or choosing Smart does not count as that approval.
pub fn permits_cloud(policy: Policy, privacy: Privacy, reviewed: bool) -> bool {
    match policy {
        Policy::Device | Policy::Paused => false,
        Policy::Review => reviewed && privacy <= Privacy::Personal,
        Policy::Smart => privacy == Privacy::Public || reviewed && privacy == Privacy::Personal,
    }
}

/// A short-lived grant for one recipient to read exactly two role-specific
/// resources. Keep it in the sending operation, consume that operation once,
/// and check the live policy and destination before each external effect.
/// Never serialize the grant or expose its contents in debug output.
pub struct Permit {
    policy: Policy,
    revision: u64,
    recipient: String,
    question: String,
    excerpt: String,
}

impl Permit {
    /// The recipient identifies both provider and account. The host must
    /// change the revision on policy, source access or destination changes.
    pub fn issue(
        policy: Policy,
        privacy: Privacy,
        reviewed: bool,
        revision: u64,
        recipient: &str,
        question: &str,
        excerpt: &str,
    ) -> Option<Self> {
        if recipient.is_empty()
            || recipient.trim() != recipient
            || recipient.chars().any(char::is_control)
            || question.trim().is_empty()
            || !permits_cloud(
                policy,
                classify_request(question, excerpt, privacy),
                reviewed,
            )
        {
            return None;
        }
        Some(Self {
            policy,
            revision,
            recipient: recipient.into(),
            question: question.into(),
            excerpt: excerpt.into(),
        })
    }

    /// Equality on the original UTF-8 bytes preserves punctuation, embedded
    /// NULs and distinct Unicode spellings, including across token refreshes.
    pub fn allows(
        &self,
        policy: Policy,
        revision: u64,
        recipient: &str,
        question: &str,
        excerpt: &str,
    ) -> bool {
        self.policy == policy
            && self.revision == revision
            && self.recipient == recipient
            && self.question == question
            && self.excerpt == excerpt
    }
}
