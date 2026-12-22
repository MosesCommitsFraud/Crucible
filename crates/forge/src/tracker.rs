//! Services in which teams keep their issues apart from their code. A project of Crucible has those of one team or
//! project there.

use crucible_proto::{Failure, Issue, IssueAct, IssueDetail, IssuePlace, IssueQuery, IssueSource, Service};

use crate::{Jira, Linear, keys};

pub enum Tracker {
    Linear(Linear),
    Jira(Jira),
}

/// Passes a call on to the service in question.
macro_rules! pass {
    ($self:ident.$($call:tt)+) => {
        match $self {
            Self::Linear(it) => it.$($call)+.await,
            Self::Jira(it) => it.$($call)+.await,
        }
    };
}

impl Tracker {
    /// `None` for a service that keeps no issues.
    pub fn of(source: &IssueSource) -> Option<Self> {
        match source.service {
            Service::Linear => Some(Self::Linear(Linear::new(&source.place, &source.account))),
            Service::Jira => Some(Self::Jira(Jira::new(&source.place, &source.account))),
            Service::Bitbucket | Service::Github => None,
        }
    }

    /// Those that fit, and whether there are more than `most`.
    pub async fn issues(&self, query: &IssueQuery, most: usize) -> Result<(Vec<Issue>, bool), Failure> {
        pass!(self.issues(query, most))
    }

    pub async fn issue(&self, number: u64) -> Result<IssueDetail, Failure> {
        pass!(self.issue(number))
    }

    /// Makes one, and says its number.
    pub async fn create_issue(&self, title: &str, body: &str) -> Result<u64, Failure> {
        pass!(self.create_issue(title, body))
    }

    pub async fn change_issue(&self, number: u64, what: &IssueAct) -> Result<(), Failure> {
        pass!(self.change_issue(number, what))
    }
}

/// The teams and projects the user's tokens reach. A service that does not answer only counts if none does.
pub async fn places() -> Result<Vec<IssuePlace>, Failure> {
    let (mut places, mut failed) = (Vec::new(), None);
    let of = |service| keys::ids(service).into_iter().map(move |it| (service, it));
    for (service, account) in of(Service::Linear).chain(of(Service::Jira)) {
        let found = match service {
            Service::Linear => Linear::new("", &account).places().await,
            _ => Jira::new("", &account).places().await,
        };
        match found {
            Ok(found) => places.extend(found.into_iter().map(|(place, name)| {
                let source = IssueSource { service, account: account.clone(), place };
                IssuePlace { source, name }
            })),
            Err(failure) => failed = failed.or(Some(failure)),
        }
    }
    match failed {
        Some(failure) if places.is_empty() => Err(failure),
        _ => Ok(places),
    }
}

/// The number of an issue of this team or project, if that is what is looked for: `ENG-12`, `#12` or `12`.
pub fn number(search: &str, place: &str) -> Option<u64> {
    let of_place = || {
        let (name, number) = search.split_once('-')?;
        name.eq_ignore_ascii_case(place).then_some(number)
    };
    let number = of_place().or_else(|| search.strip_prefix('#')).unwrap_or(search);
    number.bytes().all(|it| it.is_ascii_digit()).then(|| number.parse().ok())?.filter(|it| *it > 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_number_is_known_however_it_is_written() {
        for search in ["ENG-12", "eng-12", "#12", "12"] {
            assert_eq!(number(search, "ENG"), Some(12), "{search}");
        }
        for search in ["OPS-12", "12b", "", "#", "ENG-", "0", "a crash", "+12"] {
            assert_eq!(number(search, "ENG"), None, "{search}");
        }
    }
}
