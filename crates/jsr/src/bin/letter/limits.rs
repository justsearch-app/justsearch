//! What of a file is not in its saved text, or not certain any more. Nothing is said of a
//! file that was read in full.
use jsr_api::Reading;
use serde_json::{Map, Value, json};

pub fn limits(reading: &Reading, row: &Value) -> Option<Value> {
    let mut said = Map::new();
    if row["seen"] == false || row["folder_seen"] == false {
        said.insert("unseen".into(), json!(true));
    }
    if let Some(m) = &reading.mails_from {
        said.insert("mails".into(), json!({"count":m.count,"since":m.since}));
    } else if reading.outcome.starts_with("cut ") && !jsr_engine::plant("desktop-cut-unsaid") {
        said.insert("cut".into(), json!(true));
    }
    // A photo without words is nothing missing; its row says when it still waits.
    if row["kind"] != "picture" {
        for name in ["waiting", "failed"] {
            if let Some(n) = row["recognition"][name].as_u64().filter(|n| *n > 0) {
                said.insert(name.into(), json!(n));
            }
        }
    }
    (!said.is_empty()).then(|| said.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reading(outcome: &str, mails: Option<jsr_engine::MailsFrom>) -> Reading {
        Reading {
            commit: 1,
            folder: Vec::new(),
            path: Vec::new(),
            fingerprint: None,
            version: None,
            outcome: outcome.into(),
            row: String::new(),
            text: None,
            hidden: Vec::new(),
            sheet: None,
            read_as_mailbox: false,
            picture_pages: None,
            saved_creator: None,
            saved_mail_from: None,
            saved_mail_subject: None,
            saved_mail_scans: None,
            mails_from: mails,
            event_location: None,
            headings: Vec::new(),
            piece: None,
            changed_since: None,
        }
    }

    #[test]
    fn a_file_says_what_of_it_is_missing_and_nothing_when_all_was_read() {
        let row = |kind, waiting, seen| json!({"kind":kind,"seen":seen,"folder_seen":true,"recognition":{"waiting":waiting,"failed":0}});
        assert_eq!(limits(&reading("full", None), &row("pdf", 0, true)), None);
        assert_eq!(
            limits(&reading("cut chars", None), &row("pdf", 3, false)),
            Some(json!({"unseen":true,"cut":true,"waiting":3}))
        );
        assert_eq!(
            limits(&reading("no-text", None), &row("picture", 1, true)),
            None
        );
        let mails = jsr_engine::MailsFrom {
            count: 40,
            first: 9,
            last: 48,
            since: None,
        };
        assert_eq!(
            limits(&reading("cut chars", Some(mails)), &row("mbox", 0, true)),
            Some(json!({"mails":{"count":40,"since":null}}))
        );
    }
}
