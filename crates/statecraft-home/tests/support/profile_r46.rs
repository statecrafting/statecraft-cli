//! Revision 46 of the two templates revision 47 changed (spec 166): the
//! registered `ci-gate.sh` and CI workflow with revision 47's changes undone
//! by exact string swaps, each checked against the SHA-256 of the template as
//! revision 46 held it, so what this returns is revision 46's body byte for
//! byte, not an approximation.

use statecraft_environment::digest::digest_bytes;

const GATE: &str = "scripts/statecraft/ci-gate.sh";
const WORKFLOW: &str = ".github/workflows/statecraft-ci.yml";

/// The templates revision 47 changed, with the digest of each one's revision
/// 46 body.
pub const CHANGED: [(&str, &str); 2] = [
    (
        GATE,
        "3b569f7730ce1b1ca293757799efe52becfb1c3541293d48615b9fea6fded85a",
    ),
    (
        WORKFLOW,
        "2b29bb43f41c600c96087bfae439b4d57167547f352931e0b3cefeacc0ca497a",
    ),
];

/// Revision 47's text and revision 46's in `path`, each found exactly once
/// when it is undone, in this order.
fn swaps(path: &str) -> Vec<(&'static str, &'static str)> {
    match path {
        GATE => vec![
            (
                r###"# hand-made commit of the same shape passes.
#
# Where the base says `review` (revision 47, spec 166), a move to complete
# needs nothing more when the AI review of this run returned no-findings, or
# in the merge queue when the review recorded for the entry's pull request
# did and its ci-gate passed; any other verdict needs the exception. A
# candidate whose head declares a policy neither `owner` nor the base's needs
# the exception whatever the base's policy.
#
"###,
                r###"# hand-made commit of the same shape passes.
#
"###,
            ),
            (
                r###"  fi
  # Revision 47 (spec 166): `review` is read too; `platform` is reserved, and
  # it and every other word are `owner`.
  case "$word" in delivery | review) echo "$word" ;; *) echo owner ;; esac
}
"###,
                r###"  fi
  if [ "$word" = delivery ]; then echo delivery; else echo owner; fi
}
"###,
            ),
            (
                r###"completion_policy=owner
head_policy=owner
policy_change=no
: > "$work/completed"
"###,
                r###"completion_policy=owner
: > "$work/completed"
"###,
            ),
            (
                r###"    done < "$work/changed-all"
    # The policy itself (revision 47, spec 166 section 3.5): a head that
    # declares a policy neither `owner` nor the base's loosens a rule, so it
    # is the owner's act whatever the base's policy; a change to `owner`
    # needs no one.
    if grep -qxF "$DECLARATION" "$work/changed-all"; then
      head_policy="$(completion_policy_at "$HEAD_SHA")"
      if [ "$head_policy" != owner ] && [ "$head_policy" != "$completion_policy" ]; then
        printf '%s (project.review.completion: %s -> %s)\n' "$DECLARATION" "$completion_policy" "$head_policy" >> "$work/completed"
        policy_change=yes
      fi
    fi
"###,
                r###"    done < "$work/changed-all"
    # The policy itself: under `owner`, the candidate that commits `delivery`
    # hands every later completion to delivery, so it is the owner's too.
    if [ "$completion_policy" = owner ] && grep -qxF "$DECLARATION" "$work/changed-all" \
      && [ "$(completion_policy_at "$HEAD_SHA")" = delivery ]; then
      printf '%s (project.review.completion: owner -> delivery)\n' "$DECLARATION" >> "$work/completed"
    fi
"###,
            ),
            (
                r###"    fi
    if [ -s "$work/completed" ] && { [ "$completion_policy" = owner ] || [ "$policy_change" = yes ]; }; then
      completion=yes
"###,
                r###"    fi
    if [ "$completion_policy" = owner ] && [ -s "$work/completed" ]; then
      completion=yes
"###,
            ),
            (
                r###"shape_why=""
if [ "$completion_policy" = delivery ] && [ "$policy_change" = no ] && [ -s "$work/completed" ]; then
  case "$EVENT_NAME" in
"###,
                r###"shape_why=""
if [ "$completion_policy" = delivery ] && [ -s "$work/completed" ]; then
  case "$EVENT_NAME" in
"###,
            ),
            (
                r###"      completion=queued ;;
  esac
fi

# Revision 47 (spec 166 section 3.2): under the completion policy `review`, a
# move to complete needs nothing more on a pull request whose ai-review job of
# this run ended success with the result no-findings. Any other verdict
# (findings, answered or not, a skipped class, no result) puts it under the
# owner's rule. In the queue it is decided below, from the review recorded for
# the entry's pull request at its head.
reviewed=""
if [ "$completion_policy" = review ] && [ "$policy_change" = no ] && [ -s "$work/completed" ]; then
  case "$EVENT_NAME" in
    pull_request)
      review_job="$(printf '%s' "$NEEDS_JSON" | jq -r '.["ai-review"].result // ""')"
      if [ "$review_job" = success ] && [ "$review_result" = no-findings ]; then
        reviewed="the AI review of this run returned no-findings"
      else
        completion=yes
        say "completion: under the completion policy review the AI review of this run did not end success with no-findings (job '${review_job:-absent}', result '${review_result:-none}'), so the owner exception decides (spec 166)"
      fi
      ;;
    merge_group)
      completion=queued-review ;;
  esac
"###,
                r###"      completion=queued ;;
  esac
"###,
            ),
            (
                r###"      if [ "$result" != success ]; then
        block "this candidate moves a spec to complete, or changes the completion policy, and the owner exception '${job}' was not approved for this run (it ended '${result}')"
        continue
"###,
                r###"      if [ "$result" != success ]; then
        block "this candidate moves a spec to complete, or sets the completion policy to delivery, and the owner exception '${job}' was not approved for this run (it ended '${result}')"
        continue
"###,
            ),
            (
                r###"fi
# Revision 47 (spec 166 section 3.3): a queued move under `review` needs
# nothing more only when the review recorded for the entry's pull request at
# its head returned no-findings and that run's ci-gate passed; otherwise the
# recorded owner exception decides, as under `owner`.
if [ "$completion" = queued-review ]; then
  completion=yes
  if [ "$recorded" = no ] && recorded_review; then
    recorded=yes
  fi
  if [ "$recorded" = yes ]; then
    if [ "$recorded_result" = no-findings ] && [ "$recorded_gate" = success ]; then
      completion=no
      reviewed="the review recorded for #${pr} at ${pr_head} returned no-findings and its ci-gate passed"
    else
      say "completion: under the completion policy review the review recorded for #${pr} at ${pr_head} is not no-findings with its ci-gate passed (review '${recorded_result}', ci-gate '${recorded_gate}'), so the recorded owner exception decides (spec 166)"
    fi
  fi
fi

"###,
                r###"fi

"###,
            ),
            (
                r###"# it needs the same unless it is land open's completion commit.
# Under `review` (revision 47, spec 166) it needs the same unless the review
# said no-findings.
if [ "$completion" = yes ]; then
"###,
                r###"# it needs the same unless it is land open's completion commit.
if [ "$completion" = yes ]; then
"###,
            ),
            (
                r###"if [ "$completion" = yes ]; then
  say "completion: the completion policy at the base is ${completion_policy}, and this candidate moves a spec to complete, or changes the policy:"
  say "$(cat "$work/completed")"
"###,
                r###"if [ "$completion" = yes ]; then
  say "completion: the completion policy at the base is ${completion_policy}, and this candidate moves a spec to complete, or sets the policy to delivery:"
  say "$(cat "$work/completed")"
"###,
            ),
            (
                r###"        else
          block "the queued group moves a spec to complete, or changes the completion policy, and the owner exception recorded for #${pr} was not approved (it ended '${recorded_exception}')"
        fi
"###,
                r###"        else
          block "the queued group moves a spec to complete, or sets the completion policy to delivery, and the owner exception recorded for #${pr} was not approved (it ended '${recorded_exception}')"
        fi
"###,
            ),
            (
                r###"  say "$(cat "$work/completed")"
elif [ -n "$reviewed" ]; then
  say "completion: this candidate moves a spec to complete, the completion policy at the base is review, and ${reviewed}, so the gate asks no owner exception for it (spec 166):"
  say "$(cat "$work/completed")"
elif [ -s "$work/completed" ]; then
"###,
                r###"  say "$(cat "$work/completed")"
elif [ -s "$work/completed" ]; then
"###,
            ),
            (
                r###"elif [ -s "$work/completed" ]; then
  say "completion: this candidate moves a spec to complete under the completion policy ${completion_policy}; reported on ${EVENT_NAME}, it was judged on its pull request:"
  say "$(cat "$work/completed")"
"###,
                r###"elif [ -s "$work/completed" ]; then
  say "completion: this candidate moves a spec to complete under the completion policy delivery; reported on ${EVENT_NAME}, it was judged on its pull request:"
  say "$(cat "$work/completed")"
"###,
            ),
            (
                r###"  say "$(cat "$work/completed")"
fi
# Revision 47 (spec 166 section 3.9): a candidate that sets the policy to
# `review` shows what an adopter gives up, so the owner signs with it on the
# page.
gives_up() {
  cat <<'GIVES_UP'
- **A person.** Under `owner` the owner signs every completion; under
  `review` a model reviewer's verdict admits it. An AI review that returns
  `no-findings` on a flip that is wrong (code not actually complete, a
  requirement unbuilt, a test that does not test it) lands with no human.
- **The suite.** `delivery` exempts only a completion `land open` decided
  after an acceptance in force ran the spec's whole suite (spec 085 section
  3.3), though the gate proves only the commit's shape (spec 134 section
  3.6). `review` asks for no acceptance: the reviewer reads the diff's
  hunks, not the spec's verification run.
- **A deterministic answer.** One head can draw `findings`, then
  `no-findings` on a re-run; the gate counts no earlier verdict, so
  re-running the review until it passes admits the move.
- **A signed record.** The owner's signature records who completed the
  spec; under `review` the record is the review's evidence artifact, kept
  for the run's retention period.
- **What it keeps.** A review with findings, a skipped review and every
  other reserved act still need the owner. Compared with `delivery`,
  `review` admits a hand-made flip anywhere in a pull request and needs no
  run of the product; `delivery` admits only the completion commit and does
  not depend on the reviewer's verdict for the flip.
GIVES_UP
}
if [ "$policy_change" = yes ] && [ "$head_policy" = review ]; then
  say "completion: this candidate sets the completion policy to review; what an adopter gives up (spec 166 section 3.9):"
  say "$(gives_up)"
fi
"###,
                r###"  say "$(cat "$work/completed")"
fi
"###,
            ),
        ],
        WORKFLOW => vec![
            (
                r###"            fi
            case "$word" in delivery | review) echo "$word" ;; *) echo owner ;; esac
          }
"###,
                r###"            fi
            if [ "$word" = delivery ]; then echo delivery; else echo owner; fi
          }
"###,
            ),
            (
                r###"          completion=false
          base_policy="$(completion_policy_at "$BASE_SHA")"
          if [ "$base_policy" = owner ]; then
            while IFS= read -r path; do
"###,
                r###"          completion=false
          if [ "$(completion_policy_at "$BASE_SHA")" = owner ]; then
            while IFS= read -r path; do
"###,
            ),
            (
                r###"            done < "${work}/changed-all"
          elif [ "$base_policy" = review ]; then
            # Revision 47 (spec 166): under `review` a move to complete needs
            # the owner exception unless the AI review of this run returns
            # no-findings; the review-exception job reads that result itself.
            while IFS= read -r path; do
              case "$path" in spec.md | */spec.md) ;; *) continue ;; esac
              if [ "$(implementation_at "$HEAD_SHA" "$path")" = complete ] && [ "$(implementation_at "$BASE_SHA" "$path")" != complete ]; then
                completion=review
                echo "completion: ${path} becomes complete under the policy review; the owner exception is required unless the AI review returns no-findings"
              fi
            done < "${work}/changed-all"
          else
"###,
                r###"            done < "${work}/changed-all"
            if grep -qxF "$declaration" "${work}/changed-all" && [ "$(completion_policy_at "$HEAD_SHA")" = delivery ]; then
              completion=true
              echo "completion: ${declaration} sets the completion policy to delivery; the owner exception is required for this run"
            fi
          else
"###,
            ),
            (
                r###"              echo "completion: the policy at the base is delivery and the candidate is not land open's completion commit (${shape_why}); the owner exception is required for this run"
            fi
          fi
          # Revision 47 (spec 166 section 3.5): a head that declares a policy
          # neither `owner` nor the base's needs the owner exception whatever
          # the review says.
          if grep -qxF "$declaration" "${work}/changed-all"; then
            head_policy="$(completion_policy_at "$HEAD_SHA")"
            if [ "$head_policy" != owner ] && [ "$head_policy" != "$base_policy" ]; then
              completion=true
              echo "completion: ${declaration} changes the completion policy from ${base_policy} to ${head_policy}; the owner exception is required for this run"
            fi
"###,
                r###"              echo "completion: the policy at the base is delivery and the candidate is not land open's completion commit (${shape_why}); the owner exception is required for this run"
            fi
"###,
            ),
            (
                r###"    # completion policy `owner`. Revision 39 (spec 134): and under `delivery`,
    # unless it has the shape of land open's completion commit. Revision 47
    # (spec 166): and under `review`, unless the review returned no-findings.
    if: always() && github.event_name == 'pull_request' && (needs.governance.outputs.authority_change == 'true' || needs.governance.outputs.ratification == 'true' || needs.governance.outputs.completion == 'true' || (needs.governance.outputs.completion == 'review' && needs.ai-review.outputs.result != 'no-findings') || (needs.ai-review.outputs.release_candidate == 'true' && startsWith(needs.ai-review.outputs.result, 'skipped:')) || (needs.ai-review.outputs.result == 'findings' && needs.ai-review.outputs.answered != 'true'))
    runs-on: {{sc:ci.runner}}
"###,
                r###"    # completion policy `owner`. Revision 39 (spec 134): and under `delivery`,
    # unless it has the shape of land open's completion commit.
    if: always() && github.event_name == 'pull_request' && (needs.governance.outputs.authority_change == 'true' || needs.governance.outputs.ratification == 'true' || needs.governance.outputs.completion == 'true' || (needs.ai-review.outputs.release_candidate == 'true' && startsWith(needs.ai-review.outputs.result, 'skipped:')) || (needs.ai-review.outputs.result == 'findings' && needs.ai-review.outputs.answered != 'true'))
    runs-on: {{sc:ci.runner}}
"###,
            ),
        ],
        _ => panic!("revision 47 did not change {path}"),
    }
}

/// Revision 46's body of `path`, from revision 47's `body`.
pub fn before(path: &str, body: &str) -> String {
    let digest = CHANGED
        .iter()
        .find(|(changed, _)| *changed == path)
        .unwrap_or_else(|| panic!("revision 47 did not change {path}"))
        .1;
    let mut text = body.to_string();
    for (new, old) in swaps(path) {
        assert_eq!(text.matches(new).count(), 1, "{path}: {new}");
        text = text.replacen(new, old, 1);
    }
    assert!(!text.contains("spec 166"), "{path}");
    assert_eq!(digest_bytes(text.as_bytes()), digest, "{path}: revision 46");
    text
}
