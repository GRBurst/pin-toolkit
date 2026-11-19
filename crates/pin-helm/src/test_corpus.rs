//! Test data shared by the unit tests of this crate: the §G.5 map corpus.

/// 64 times `c`.
pub(crate) fn hex(c: char) -> String {
    std::iter::repeat_n(c, 64).collect()
}

/// `repository: nginx` with the tag lines `tag_lines` below `image:`.
pub(crate) fn nginx(tag_lines: &str) -> String {
    format!("image:\n  repository: nginx\n{tag_lines}")
}

/// `repository: nginx`, `tag: "1.25"` and `lines` below `image:`.
pub(crate) fn with_tag(lines: &str) -> String {
    nginx(&format!("  tag: \"1.25\"\n{lines}"))
}

/// §G.5 rows with whether the tag digest option (D142) changes the result
/// (D142: only a map without a digest key and without a tag digest).
pub(crate) fn map_corpus() -> Vec<(String, bool)> {
    let d = format!("sha256:{}", hex('a'));
    let flow = |f: &str| format!("image: {{repository: nginx, {f}}}\n");
    let mut rows: Vec<(String, bool)> = vec![
        (nginx("  tag: \"1.25\"\n"), true),
        (nginx("  tag: 1.20\n"), true),
        (nginx("  tag: '1.25'\n"), true),
        (nginx("  version: 1.2.3\n"), true),
        (nginx("  version: \"2\"\n  tag: \"1\"\n"), true),
        (flow("tag: \"1.25\""), true),
        (
            "image:\n  registry: ghcr.io\n  repository: org/app\n  tag: v1\n".into(),
            true,
        ),
        (nginx(""), false),
        (nginx("  tag: \"\"\n"), false),
        (nginx("  tag: \"{{ .Chart.AppVersion }}\"\n"), false),
        (nginx("  tag: |\n    1.25\n"), false),
        (nginx("  tag: !custom 1\n"), false),
        // without a digest key the option is checked before the reference parses
        ("image:\n  repository: Nginx\n  tag: \"1\"\n".into(), true),
        (with_tag("  imageDigest: x\n"), false),
        (with_tag("  digest: \"\"\n"), false),
        (with_tag("  digest:\n"), false),
        (with_tag("  sha: \"\"\n"), false),
        (with_tag(&format!("  digest: {d}\n")), false),
        (with_tag(&format!("  sha: {}\n", hex('a'))), false),
        (with_tag("  sha: abc\n"), false),
        (with_tag(&format!("  digest: {d}\n  sha: \"\"\n")), false),
        (nginx(&format!("  tag: \"1.25@{d}\"\n")), false),
        (
            nginx(&format!("  tag: \"1.25@{d}\"\n  digest: \"\"\n")),
            false,
        ),
        (flow("tag: \"1.25\", digest: "), false),
        (flow("tag: \"1.25\", digest: \"\""), false),
    ];
    // other spellings of an empty digest slot, a plain tag in the digest-key form
    for slot in [
        "  digest: ~\n",
        "  digest: ''\n",
        "  sha:\n",
        "  sha: ~\n",
        "  sha: ''\n",
    ] {
        rows.push((with_tag(slot), false));
    }
    rows.push((nginx("  tag: 1.20\n  digest:\n"), false));
    rows.push((nginx("  tag: 1.20\n  sha: \"\"\n"), false));
    rows.push((nginx("  tag: 'v1'\n  digest: \"\"\n"), false));
    // anchors (T11): written around without an alias, skipped with one, `<<`
    rows.push((nginx("  tag: &v \"1.25\"\n"), true));
    rows.push((nginx("  tag: &v \"1.25\"\nk: *v\n"), false));
    rows.push((
        "b: &b {registry: r}\nimage: {<<: *b, repository: x, tag: \"1\"}\n".into(),
        false,
    ));
    rows.push((
        "image: a:1\nl:\n  - image:\n      repository: b\n      tag: \"2\"\n".into(),
        true,
    ));
    rows
}
