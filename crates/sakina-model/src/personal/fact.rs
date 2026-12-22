use super::*;
use std::fmt::Display;

macro_rules! vocabulary {
    ($name:ident { $($variant:ident),+ $(,)? }) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
        #[serde(rename_all = "snake_case")]
        pub enum $name { $($variant),+ }
        impl $name {
            pub const ALL:&[Self]=&[$(Self::$variant),+];
        }
        impl Display for $name {
            fn fmt(&self,f:&mut std::fmt::Formatter<'_>)->std::fmt::Result {
                let value=serde_json::to_value(self).map_err(|_|std::fmt::Error)?;
                f.write_str(value.as_str().ok_or(std::fmt::Error)?)
            }
        }
    };
}

// The first seven are the Weeklies entity classes. Roles belong on edges.
vocabulary!(EntityKind {
    Person,
    Place,
    Organization,
    Thing,
    Activity,
    Concept,
    Project,
    Account,
    JournalEntry,
    Device
});
vocabulary!(Domain {
    Identity,
    Family,
    Social,
    Work,
    Education,
    Location,
    Health,
    MentalHealth,
    Journal,
    Fitness,
    Calendar,
    Communication,
    Finance,
    Planning
});
vocabulary!(Relationship {
    ParentOf,
    GuardianOf,
    SiblingOf,
    PartnerOf,
    FriendOf,
    ColleagueOf,
    ReportsTo,
    WorksAt,
    StudiesAt,
    LivesAt,
    MemberOf,
    PatientOf,
    TherapyWith,
    UsesDevice,
    OwnsAccount,
    WorksOn,
    InterestedIn
});
vocabulary!(Metric {
    Weight,
    HeartRate,
    RestingHeartRate,
    Steps,
    SleepDuration
});
vocabulary!(Contact {
    Name,
    Alias,
    Email,
    Phone,
    Birthday,
    Pronouns,
    Language
});
vocabulary!(Channel {
    Email,
    Message,
    Call
});

impl Relationship {
    pub fn target_kind(self) -> EntityKind {
        use Relationship::*;
        match self {
            WorksAt | StudiesAt | MemberOf => EntityKind::Organization,
            LivesAt => EntityKind::Place,
            UsesDevice => EntityKind::Device,
            OwnsAccount => EntityKind::Account,
            WorksOn => EntityKind::Project,
            InterestedIn => EntityKind::Concept,
            ParentOf | GuardianOf | SiblingOf | PartnerOf | FriendOf | ColleagueOf | ReportsTo
            | PatientOf | TherapyWith => EntityKind::Person,
        }
    }
    pub fn domain(self) -> Domain {
        use Relationship::*;
        match self {
            ParentOf | GuardianOf | SiblingOf | PartnerOf => Domain::Family,
            FriendOf | MemberOf | InterestedIn => Domain::Social,
            WorksAt | ReportsTo | WorksOn | ColleagueOf => Domain::Work,
            StudiesAt => Domain::Education,
            LivesAt => Domain::Location,
            TherapyWith => Domain::MentalHealth,
            PatientOf | UsesDevice => Domain::Health,
            OwnsAccount => Domain::Finance,
        }
    }
    pub fn symmetric(self) -> bool {
        matches!(
            self,
            Self::SiblingOf | Self::PartnerOf | Self::FriendOf | Self::ColleagueOf
        )
    }
}
impl Metric {
    pub fn unit(self) -> &'static str {
        match self {
            Self::Weight => "kg",
            Self::HeartRate | Self::RestingHeartRate => "beats/min",
            Self::Steps => "steps",
            Self::SleepDuration => "min",
        }
    }
}

/// Each variant has a person as subject. Further participants are explicit.
/// Provider IDs point back to records. Message bodies and clinical notes stay at source.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Fact {
    Contact {
        field: Contact,
        value: String,
    },
    Relationship {
        relation: Relationship,
        target: String,
    },
    Preference {
        text: String,
    },
    Goal {
        text: String,
    },
    Task {
        title: String,
        done: bool,
    },
    CalendarEvent {
        title: String,
    },
    Appointment {
        practitioner: String,
    },
    Encounter {
        practitioner: String,
    },
    Communication {
        channel: Channel,
        with: String,
    },
    Measurement {
        metric: Metric,
        quantity: Quantity,
    },
    Symptom {
        text: String,
    },
    Workout {
        activity: String,
    },
    Fast,
    Mood {
        mood: String,
        entry: String,
    },
    LoggedActivity {
        activity: String,
        entry: String,
    },
    Balance {
        account: String,
        quantity: Quantity,
    },
    Transaction {
        account: String,
        quantity: Quantity,
    },
}

impl Fact {
    pub fn domains(&self) -> Vec<Domain> {
        use Domain::*;
        match self {
            Self::Contact { .. } | Self::Preference { .. } => vec![Identity],
            Self::Relationship { relation, .. } => vec![relation.domain()],
            Self::Goal { .. } | Self::Task { .. } => vec![Planning],
            Self::CalendarEvent { .. } => vec![Calendar],
            Self::Appointment { .. } => vec![Calendar, Health],
            Self::Encounter { .. } | Self::Symptom { .. } | Self::Measurement { .. } => {
                vec![Health]
            }
            Self::Communication { .. } => vec![Communication],
            Self::Workout { .. } => vec![Fitness],
            Self::Fast => vec![Journal, Health],
            Self::Mood { .. } => vec![Journal, MentalHealth],
            Self::LoggedActivity { .. } => vec![Journal],
            Self::Balance { .. } | Self::Transaction { .. } => vec![Finance],
        }
    }
    pub fn target(&self) -> Option<&str> {
        match self {
            Self::Relationship { target, .. } => Some(target),
            Self::Appointment { practitioner } | Self::Encounter { practitioner } => {
                Some(practitioner)
            }
            Self::Communication { with, .. } => Some(with),
            Self::Workout { activity } | Self::LoggedActivity { activity, .. } => Some(activity),
            Self::Mood { mood, .. } => Some(mood),
            Self::Balance { account, .. } | Self::Transaction { account, .. } => Some(account),
            _ => None,
        }
    }
    pub fn description(&self) -> String {
        let amount = |q: &Quantity| format!("{} {}", q.decimal, q.unit);
        match self {
            Self::Contact { field, value } => format!("{field} · {value}"),
            Self::Preference { text } => format!("Preference · {text}"),
            Self::Goal { text } => format!("Goal · {text}"),
            Self::Symptom { text } => format!("Reported symptom · {text}"),
            Self::Relationship { relation, .. } => relation.to_string().replace('_', " "),
            Self::CalendarEvent { title } => format!("Scheduled · {title}"),
            Self::Task { title, done } => {
                format!("{} · {title}", if *done { "Completed" } else { "Task" })
            }
            Self::Appointment { .. } => "Appointment with".into(),
            Self::Encounter { .. } => "Encounter with".into(),
            Self::Communication { channel, .. } => format!("{channel} with"),
            Self::Measurement { metric, quantity } => format!(
                "{} · {}",
                metric.to_string().replace('_', " "),
                amount(quantity)
            ),
            Self::Fast => "Fast".into(),
            Self::Workout { .. } => "Workout".into(),
            Self::Mood { .. } => "Mood".into(),
            Self::LoggedActivity { .. } => "Logged activity".into(),
            Self::Balance { quantity, .. } => format!("Balance · {}", amount(quantity)),
            Self::Transaction { quantity, .. } => format!("Transaction · {}", amount(quantity)),
        }
    }
    pub(super) fn validate(&self, graph: &Knowledge, c: &Claim) -> Check {
        use Fact::*;
        let target = |id: &str, kind: EntityKind| {
            if graph.entity(id).map(|e| e.kind) != Some(kind) || id == c.subject {
                Err("Wrong or missing relationship endpoint")
            } else {
                Ok(())
            }
        };
        let time = c.effective.as_ref();
        if time.is_some_and(|t| !t.valid()) {
            return Err("Invalid effective time");
        }
        if time.is_none()
            && !matches!(
                self,
                Contact { .. }
                    | Preference { .. }
                    | Goal { .. }
                    | Task { .. }
                    | Relationship { .. }
            )
        {
            return Err("Effective time required");
        }
        match self {
            Contact { field, value } => {
                check_text(value, 1024)?;
                if *field == self::Contact::Birthday && value.parse::<chrono::NaiveDate>().is_err()
                {
                    return Err("Invalid birth date");
                }
            }
            Task { title: text, .. }
            | CalendarEvent { title: text }
            | Preference { text }
            | Goal { text }
            | Symptom { text } => check_text(text, 4096)?,
            Relationship {
                relation,
                target: id,
            } => {
                target(id, relation.target_kind())?;
                if time.is_some()
                    && !matches!(time, Some(Time::Interval { .. } | Time::Days { .. }))
                {
                    return Err("A relationship takes an interval or no known bounds");
                }
            }
            Appointment { practitioner } | Encounter { practitioner } => {
                target(practitioner, EntityKind::Person)?
            }
            Communication { with, .. } => target(with, EntityKind::Person)?,
            Measurement {
                metric,
                quantity: q,
            } => {
                if !q.valid()
                    || q.unit != metric.unit()
                    || q.decimal.starts_with('-')
                    || (*metric == Metric::Steps && q.decimal.contains('.'))
                    || (matches!(
                        metric,
                        Metric::Weight | Metric::HeartRate | Metric::RestingHeartRate
                    ) && !q.decimal.bytes().any(|b| matches!(b, b'1'..=b'9')))
                {
                    return Err("Invalid metric quantity or unit");
                }
            }
            Fast | Workout { .. } => {
                if !matches!(time, Some(Time::Interval { .. })) {
                    return Err("Interval required");
                }
                if let Workout { activity } = self {
                    target(activity, EntityKind::Activity)?
                }
            }
            Mood { mood, entry } => {
                target(mood, EntityKind::Concept)?;
                target(entry, EntityKind::JournalEntry)?;
            }
            LoggedActivity { activity, entry } => {
                target(activity, EntityKind::Activity)?;
                target(entry, EntityKind::JournalEntry)?;
            }
            Balance {
                account,
                quantity: q,
            }
            | Transaction {
                account,
                quantity: q,
            } => {
                target(account, EntityKind::Account)?;
                if !q.valid()
                    || q.unit.len() != 3
                    || !q.unit.bytes().all(|b| b.is_ascii_uppercase())
                {
                    return Err("Expected currency amount");
                }
            }
        }
        Ok(())
    }
}
