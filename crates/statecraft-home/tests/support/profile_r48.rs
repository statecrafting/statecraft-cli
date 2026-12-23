//! Revision 48 of the templates revision 49 changed, kept whole beside this
//! file and checked against each one's SHA-256.

use statecraft_environment::digest::digest_bytes;

/// The changed templates and the digests of their revision 48 bodies.
pub const CHANGED: [(&str, &str); 6] = [
    (
        "scripts/statecraft/ai-review.sh",
        "205056574486a70c6130b93a7b950dd0ff84aaf84335575c067e7e65ff292f61",
    ),
    (
        "scripts/statecraft/ci-gate.sh",
        "abc7a221f5fea5404d66114f164e1341de2fd3a3d82bfa18e3d16739f0ab2d99",
    ),
    (
        "scripts/statecraft/gate.sh",
        "da7e5fab197f9238e28341a302e24338172274eb435ba0820a0a5c54e3f4a50b",
    ),
    (
        "scripts/statecraft/install-spec-spine.sh",
        "ff5f2a1055d1e5eefc10a2bf39a3ea6d2b87589c860f90c634b5d387cbad2f88",
    ),
    (
        ".github/workflows/statecraft-ai-review.yml",
        "fcd95ec57828f188566737aed0f8a2c95239a0629fb60e90d535aaeac1e04919",
    ),
    (
        ".github/workflows/statecraft-ci.yml",
        "90d1215fed20aa716036aaffff571a9553cf01a4598c40a83ea3561686cf3888",
    ),
];

/// Revision 48's body of `path`.
pub fn before(path: &str) -> String {
    let digest = CHANGED
        .iter()
        .find(|(changed, _)| *changed == path)
        .unwrap_or_else(|| panic!("revision 49 did not change {path}"))
        .1;
    let text = match path {
        "scripts/statecraft/ai-review.sh" => include_str!("profile-r48/ai-review.sh"),
        "scripts/statecraft/ci-gate.sh" => include_str!("profile-r48/ci-gate.sh"),
        "scripts/statecraft/gate.sh" => include_str!("profile-r48/gate.sh"),
        "scripts/statecraft/install-spec-spine.sh" => {
            include_str!("profile-r48/install-spec-spine.sh")
        }
        ".github/workflows/statecraft-ci.yml" => include_str!("profile-r48/statecraft-ci.yml"),
        ".github/workflows/statecraft-ai-review.yml" => {
            include_str!("profile-r48/statecraft-ai-review.yml")
        }
        _ => unreachable!(),
    };
    assert_eq!(digest_bytes(text.as_bytes()), digest, "{path}: revision 48");
    text.to_string()
}
