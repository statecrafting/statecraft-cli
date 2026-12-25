//! `ratify` items (spec 129 section 3.3, as spec 192 section 3.3 and spec 197
//! section 3.2 have it): each draft of the corpus at one commit, compared with
//! the items open.
//!
//! The items are the repository's and not one checkout's. Of the ledgers of
//! one repository, that of the highest [`Corpus::turn`] holds them, and the
//! last commit published. A checkout that publishes first takes both over.

use super::{Hold, Pass, Refused};
use crate::state::{Reader, Reason};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use statecraft_hosted::items::{
    self, As, Cite, Cited, Kind, NotTaken, Op, Publish, is_commit, is_digest,
};
use std::collections::{BTreeMap, BTreeSet};

/// What the ledger holds of the corpus published.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct Corpus {
    /// The last commit whose every entry the hub answered.
    pub commit: Option<String>,
    /// Which ledger of a repository holds its items: the highest.
    pub turn: u64,
    /// The corpus is read though the head did not move: for a replay, or
    /// because a publish was cut short.
    pub owed: bool,
    /// The open items, by key, that are sent again: the answer to one was
    /// lost, or a replay owes it.
    pub unsure: BTreeSet<String>,
    /// The entries the hub refused, by publish id.
    pub refused: BTreeMap<String, Refused>,
    /// Why this checkout publishes nothing, if it does not.
    pub says: Option<Refused>,
}

impl Corpus {
    /// Whether nothing is held: no member is written then.
    pub(super) fn is_empty(&self) -> bool {
        *self == Corpus::default()
    }
}

/// A `project specs` answer.
struct Answer {
    head: String,
    /// Whether the checkout is at its default branch's head.
    at_default: bool,
    /// How the head stands to the commit given.
    stands: Option<String>,
    specs: Specs,
}

enum Specs {
    Unchanged,
    Absent,
    /// Each spec's status and digest, by its id.
    All(BTreeMap<String, (String, String)>),
}

fn read(reader: &dyn Reader, root: &str, against: Option<&str>) -> Result<Answer, Reason> {
    let mut args = vec!["project", "specs", root];
    if let Some(commit) = against {
        args.extend(["--against", commit]);
    }
    parse(&reader.report(&args)?, against).ok_or("verb-unreadable")
}

fn parse(v: &Value, against: Option<&str>) -> Option<Answer> {
    let head = v.get("head")?.as_str().filter(|h| is_commit(h))?;
    let stands = match against {
        None => None,
        Some(commit) => {
            let of = v.get("against")?;
            if of.get("commit")?.as_str()? != commit {
                return None;
            }
            let word = of.get("head")?.as_str()?;
            let known = ["same", "descendant", "ancestor", "unrelated", "unknown"];
            Some(known.contains(&word).then(|| word.to_string())?)
        }
    };
    let specs = match v.get("specs")? {
        Value::Array(list) => {
            let mut all = BTreeMap::new();
            for s in list {
                let member = |m: &str| Some(s.get(m)?.as_str()?.to_string());
                let digest = member("digest").filter(|d| is_digest(d))?;
                if all
                    .insert(member("id")?, (member("status")?, digest))
                    .is_some()
                {
                    return None;
                }
            }
            Specs::All(all)
        }
        absent => match absent.get("absent")?.as_str()? {
            "unchanged" => Specs::Unchanged,
            _ => Specs::Absent,
        },
    };
    Some(Answer {
        head: head.to_string(),
        at_default: v.get("defaultHead")?.as_str() == Some(head),
        stands,
        specs,
    })
}

fn spec(item: &Publish) -> &str {
    item.source.get("spec").map_or("", String::as_str)
}

fn open(repository: &str, id: &str, digest: &str, head: &str) -> Publish {
    let of = |k: &str, v: &str| BTreeMap::from([(k.to_string(), v.to_string())]);
    Publish {
        op: Op::Open,
        kind: Kind::Ratify,
        repository: repository.to_string(),
        spec: Some(id.to_string()),
        source: of("spec", id),
        subject: Cite {
            id: id.to_string(),
            digest: digest.to_string(),
        },
        assignee: None,
        expires: None,
        recorded_at: None,
        detail: of("commit", head),
        record: None,
        closes: None,
    }
}

fn close(item: &Publish, gone: bool, head: &str) -> Publish {
    Publish {
        op: if gone { Op::Withdraw } else { Op::Resolve },
        closes: (!gone).then_some(As::ResolvedElsewhere),
        record: Some(Cited::Commit {
            commit: head.to_string(),
        }),
        detail: BTreeMap::new(),
        ..item.clone()
    }
}

impl Pass<'_> {
    /// Publish the drafts of this checkout's head. A read that is skipped or
    /// fails closes nothing.
    pub(super) fn corpus(&mut self, repository: &str, root: &str) -> Result<(), Hold> {
        self.may_send()?;
        let says = self.publish_corpus(repository, root)?;
        if self.ledger.corpus.says != says {
            self.ledger.corpus.says = says;
            self.save()?;
        }
        Ok(())
    }

    fn publish_corpus(&mut self, repository: &str, root: &str) -> Result<Option<Refused>, Hold> {
        let last = self.last_published(repository)?;
        let word = |w: &str| Ok(Some(Refused::of(w, None)));
        let answer = read(self.cx.reader, root, last.as_deref());
        self.asked()?;
        let mut answer = match answer {
            Ok(answer) => answer,
            Err(reason) => return word(reason),
        };
        if matches!(answer.specs, Specs::Unchanged) && answer.at_default {
            if !self.ledger.corpus.owed {
                return Ok(None);
            }
            let again = read(self.cx.reader, root, None);
            self.asked()?;
            answer = match again {
                Ok(again) if again.head == answer.head => again,
                // It moved meanwhile: the next cycle places it.
                Ok(_) => return Ok(None),
                Err(reason) => return word(reason),
            };
        }
        let Specs::All(specs) = answer.specs else {
            return word("checkout-not-at-head");
        };
        if !answer.at_default {
            return word("checkout-not-at-head");
        }
        match answer.stands.as_deref() {
            Some("ancestor") => return Ok(Some(self.behind("commit-regressed"))),
            Some("unknown") => return Ok(Some(self.behind("commit-unknown"))),
            _ => {}
        }
        self.take_over(repository, last)?;
        self.send_corpus(repository, &answer.head, &specs)
    }

    /// A refusal a person may end by deleting the ledger, which it names.
    fn behind(&self, word: &str) -> Refused {
        Refused {
            ledger: Some(self.path.display().to_string()),
            ..Refused::of(word, None)
        }
    }

    /// The commit last published for the repository, from whichever ledger
    /// holds it. Where another one does, this one's items are let go.
    fn last_published(&mut self, repository: &str) -> Result<Option<String>, Hold> {
        let newest = self.siblings.iter().max_by_key(|s| s.corpus.turn);
        let Some(newest) = newest.filter(|s| s.corpus.turn > self.ledger.corpus.turn) else {
            return Ok(self.ledger.corpus.commit.clone());
        };
        let commit = newest.corpus.commit.clone();
        let l = &mut self.ledger;
        let before = l.open.len();
        l.open
            .retain(|_, i| i.kind != Kind::Ratify || i.repository != repository);
        l.corpus.unsure.retain(|key| l.open.contains_key(key));
        if l.open.len() != before {
            self.save()?;
        }
        Ok(commit)
    }

    /// Make this ledger the one that holds the repository's items, before the
    /// first entry is sent: one that ends midway leaves what it sent here.
    fn take_over(&mut self, repository: &str, last: Option<String>) -> Result<(), Hold> {
        let l = &mut self.ledger;
        let top = self.siblings.iter().map(|s| s.corpus.turn).max();
        let top = top.unwrap_or_default();
        if l.corpus.turn <= top {
            for s in &self.siblings {
                let of = |i: &Publish| i.kind == Kind::Ratify && i.repository == repository;
                for (key, item) in s.open.iter().filter(|(_, i)| of(i)) {
                    let held = l.open.entry(key.clone()).or_insert_with(|| item.clone());
                    // A replay sends again what it takes over, as what it held.
                    if l.corpus.owed
                        || s.corpus.unsure.contains(key)
                        || held.subject.digest != item.subject.digest
                    {
                        l.corpus.unsure.insert(key.clone());
                    }
                }
            }
            l.corpus.turn = top + 1;
        }
        l.corpus.commit = last;
        l.corpus.owed = true;
        self.save()
    }

    fn send_corpus(
        &mut self,
        repository: &str,
        head: &str,
        specs: &BTreeMap<String, (String, String)>,
    ) -> Result<Option<Refused>, Hold> {
        let draft = |id: &str| specs.get(id).is_some_and(|(status, _)| status == "draft");
        let l = &self.ledger;
        // An item of a repository this checkout named before is not its to close.
        let ours = |i: &&Publish| i.kind == Kind::Ratify && i.repository == repository;
        let items = l.open.values().filter(ours);
        let closes = items
            .filter(|i| !draft(spec(i)))
            .map(|i| close(i, !specs.contains_key(spec(i)), head));
        let opens = specs
            .iter()
            .filter(|(id, _)| draft(id))
            .map(|(id, (_, digest))| open(repository, id, digest, head));
        let wanted: Vec<Publish> = closes.chain(opens).collect();
        let ids: BTreeSet<String> = wanted.iter().map(Publish::id).collect();
        self.ledger.corpus.refused.retain(|id, _| ids.contains(id));
        let held = |l: &super::Ledger, p: &Publish| {
            p.op == Op::Open
                && !l.corpus.unsure.contains(&p.key())
                && l.open
                    .get(&p.key())
                    .is_some_and(|h| h.subject.digest == p.subject.digest)
        };
        let owed: Vec<Publish> = wanted
            .into_iter()
            .filter(|p| !held(&self.ledger, p) && !self.ledger.corpus.refused.contains_key(&p.id()))
            .collect();
        self.step.unacknowledged += owed.len();
        let mut waiting = 0;
        for entry in owed {
            if entry.check().is_err() {
                let refused = Refused::of("unpublishable-field", Some(&entry.subject.id));
                self.ledger.corpus.refused.insert(entry.id(), refused);
                self.step.unacknowledged -= 1;
                continue;
            }
            let new = entry.op == Op::Open && !self.ledger.open.contains_key(&entry.key());
            if new && self.elsewhere + self.ledger.open.len() >= super::MAX_OPEN {
                waiting += 1;
                continue;
            }
            self.send_ratify(entry)?;
            self.step.unacknowledged -= 1;
        }
        let corpus = &mut self.ledger.corpus;
        if waiting == 0 {
            corpus.commit = Some(head.to_string());
            corpus.owed = false;
        }
        self.save()?;
        Ok((waiting > 0).then(|| Refused {
            waiting: Some(waiting),
            ..Refused::of("bound-reached", None)
        }))
    }

    /// Send one entry. Its item is held as one that may be open before it is
    /// sent, so that a lost answer leaves it to be closed or sent again. It is
    /// never `pending`: sent again as it was, it could follow a newer commit.
    fn send_ratify(&mut self, entry: Publish) -> Result<(), Hold> {
        self.may_send()?;
        let key = entry.key();
        let before = self.ledger.open.get(&key).cloned();
        let sure = self.ledger.corpus.unsure.insert(key.clone());
        if entry.op == Op::Open {
            self.ledger.open.insert(key.clone(), entry.clone());
        }
        self.save()?;
        let cx = self.cx;
        let answer = items::publish(cx.http, cx.origin, cx.credential, cx.host_id, &entry);
        self.asked()?;
        let l = &mut self.ledger;
        match answer {
            Ok(_) => {
                l.corpus.unsure.remove(&key);
                if entry.op != Op::Open {
                    l.open.remove(&key);
                }
                l.failures = 0;
                l.retry_at = 0;
                l.repository_not_held = false;
                self.step.acknowledged += 1;
                Ok(())
            }
            Err(NotTaken::Entry { status, member }) => {
                // It took nothing: what was open before still is.
                match before {
                    Some(before) => l.open.insert(key.clone(), before),
                    None => l.open.remove(&key),
                };
                if sure {
                    l.corpus.unsure.remove(&key);
                }
                let refused = Refused {
                    publish_id: Some(entry.id()),
                    member,
                    ..Refused::of(&format!("refused-{status}"), Some(&entry.subject.id))
                };
                l.corpus.refused.insert(entry.id(), refused);
                Ok(())
            }
            Err(why) => Err(self.unanswered(&why)?),
        }
    }
}
