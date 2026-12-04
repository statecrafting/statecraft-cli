//! Spec 085 section 3.2: the `completion` member of the project block's
//! `review`, read from the committed declaration alone.

use serde_json::json;
use statecraft_environment::completion::{Completion, MEMBER};

#[test]
fn an_absent_member_is_owner_and_each_word_reads_as_itself() {
    assert_eq!(Completion::from_review(None), Ok(Completion::Owner));
    assert_eq!(
        Completion::from_review(Some(&json!({"decision": {"mode": "operator"}}))),
        Ok(Completion::Owner)
    );
    for word in ["owner", "delivery"] {
        let read = Completion::from_review(Some(&json!({ "completion": word }))).unwrap();
        assert_eq!(read.word(), word);
    }
}

#[test]
fn any_other_value_refuses_naming_the_member() {
    for value in [json!("always"), json!("Delivery"), json!(true), json!(null)] {
        let refused = Completion::from_review(Some(&json!({ "completion": value }))).unwrap_err();
        assert!(refused.contains(MEMBER), "{refused}");
    }
}

#[test]
fn the_declaration_is_the_only_layer_read() {
    // No declaration at the revision: owner.
    assert_eq!(Completion::from_declaration(None), Ok(Completion::Owner));
    let declared = |project: serde_json::Value| {
        json!({"version": 2, "pins": {}, "project": project}).to_string()
    };
    assert_eq!(
        Completion::from_declaration(Some(
            declared(json!({"review": {"completion": "delivery"}})).as_bytes()
        )),
        Ok(Completion::Delivery)
    );
    // The member is read under `project.review` and nowhere else.
    assert_eq!(
        Completion::from_declaration(Some(declared(json!({"completion": "delivery"})).as_bytes())),
        Ok(Completion::Owner)
    );
    assert!(Completion::from_declaration(Some(b"{")).is_err());
}
