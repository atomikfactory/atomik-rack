//! Teaching and explaining: the keywords of a question, the ranked search in both languages,
//! one section read, a device's reference text by section, and the citations of an answer.

use super::*;

fn en() -> std::sync::Arc<Manual> {
    manual_for(Lang::English)
}

fn fr() -> std::sync::Arc<Manual> {
    manual_for(Lang::French)
}

// ------------------------------------------------------------------------ keywords

#[test]
fn a_question_is_reduced_to_its_keywords() {
    assert_eq!(keywords("How do I use Help Mode?"), ["help", "mode"]);
    assert_eq!(
        keywords("what does the drum machine's swing do?"),
        ["drum", "machine", "swing"]
    );
    // A plural mark goes, a short word keeps its letters.
    assert_eq!(keywords("stems and busses"), ["stem", "busse"]);
    assert_eq!(keywords("à quoi sert le mode aide ?"), ["mode", "aide"]);
    assert_eq!(keywords("l'accord"), ["accord"]);
    // Only filler: the words as they are.
    assert_eq!(keywords("how do I"), ["how", "do", "i"]);
    // At most six.
    assert_eq!(keywords("a1 b2 c3 d4 e5 f6 g7 h8").len(), 6);
}

// ------------------------------------------------------------------------ ranking

#[test]
fn known_questions_find_their_section_first_in_english() {
    for (question, title) in [
        ("How do I use Help Mode?", "Help Mode"),
        ("what is stem separation", "Stem separation"),
        ("how does comp mode work", "Comp mode"),
        ("What are reference tracks?", "Reference tracks"),
    ] {
        let found = search(&en(), question, 5);
        assert!(!found.is_empty(), "{question}");
        assert_eq!(found[0].title, title, "{question}: {found:#?}");
    }
}

#[test]
fn known_questions_find_their_section_first_in_french() {
    for (question, title, anchor) in [
        ("à quoi sert le mode aide ?", "Le mode aide", "help-mode"),
        (
            "c'est quoi la séparation des stems",
            "Séparation des stems",
            "stem-separation",
        ),
        ("comment marche le mode comp", "Mode comp", "comp-mode"),
    ] {
        let found = search(&fr(), question, 5);
        assert!(!found.is_empty(), "{question}");
        assert_eq!(found[0].title, title, "{question}: {found:#?}");
        // The anchors of the French manual are the English ones.
        assert_eq!(found[0].anchor, anchor, "{question}");
    }
}

#[test]
fn a_sentence_whose_words_are_in_different_sections_still_finds_the_best_ones() {
    // No single section holds all four words; the ones holding some still come back.
    let found = search(&en(), "help mode vocal comp", 8);
    assert!(found.len() > 2, "{found:#?}");
    let titles: Vec<&str> = found.iter().map(|f| f.title.as_str()).collect();
    assert!(
        titles.contains(&"Vocal mode") || titles.contains(&"Comp mode"),
        "{titles:?}"
    );
}

#[test]
fn a_search_has_a_cap_and_a_question_the_manual_cannot_answer_finds_nothing() {
    assert!(search(&en(), "the", 100).len() <= MAX_FOUND);
    assert!(search(&en(), "mode", 3).len() <= 3);
    assert!(search(&en(), "zzqxjv wwkkpp", 5).is_empty());
    assert!(search(&en(), "   ", 5).is_empty());
}

#[test]
fn a_hit_carries_where_it_is_and_a_snippet() {
    let found = search(&en(), "help mode", 3);
    let top = &found[0];
    assert_eq!(top.file, "README.md");
    assert_eq!(top.anchor, "help-mode");
    assert!(!top.snippet.is_empty());
    // The keyboard reference is searched too.
    let keys = search(&en(), "keyboard shortcuts", 10);
    assert!(keys.iter().any(|f| f.file == "KEYBOARD.md"), "{keys:#?}");
}

// ------------------------------------------------------------------------ one section

#[test]
fn a_section_is_read_by_its_anchor_with_its_heading_and_text() {
    let s = section(&en(), "help-mode").expect("the section");
    assert_eq!(s.title, "Help Mode");
    assert_eq!(s.anchor, "help-mode");
    assert!(s.text.contains("Shift+F1"), "{}", s.text);
    // It stops at the next section.
    assert!(!s.text.contains("## Manual"), "{}", s.text);
    let f = section(&fr(), "help-mode").expect("the French section");
    assert_eq!(f.title, "Le mode aide");
    assert_ne!(f.text, s.text);
}

#[test]
fn a_section_is_also_found_by_a_document_anchor_or_by_its_heading() {
    assert!(section(&en(), "README.md#help-mode").is_some());
    assert!(section(&en(), "Help Mode").is_some());
    assert!(section(&en(), "KEYBOARD.md#help-mode").is_none());
}

#[test]
fn a_section_that_does_not_exist_is_nothing() {
    assert!(section(&en(), "no-such-anchor").is_none());
    assert!(section(&en(), "").is_none());
    assert!(section(&en(), "README.md#no-such-anchor").is_none());
    assert!(!anchor_exists("no-such-anchor"));
    assert!(anchor_exists("help-mode"));
}

#[test]
fn a_long_section_is_cut_at_the_cap_and_lists_its_inner_sections() {
    // The device chapter of the manual is far longer than the cap.
    let s = section(&en(), "devices").expect("the section");
    assert!(s.cut);
    assert!(s.text.chars().count() <= SECTION_CAP, "{}", s.text.len());
    // A short one is whole.
    assert!(!section(&en(), "help-mode").unwrap().cut);
    let (text, cut) = cap("a\nb\nc", 100);
    assert_eq!((text.as_str(), cut), ("a\nb\nc", false));
    let (text, cut) = cap(&"word ".repeat(100), 50);
    assert!(cut && text.chars().count() <= 50);
}

// ------------------------------------------------------------------------ device reference

#[test]
fn a_device_has_its_part_of_the_reference_cut_in_sections() {
    let doc = device_doc("atomik.drum-machine").expect("the drum machine");
    assert!(doc.title.contains("Drum machine"));
    let names: Vec<&str> = doc.sections.iter().map(|s| s.heading.as_str()).collect();
    assert!(
        names.contains(&"Sockets") && names.contains(&"Params"),
        "{names:?}"
    );
    // It stops at the next device.
    assert!(
        !doc.sections
            .iter()
            .any(|s| s.text.contains("## Loop slicer"))
    );
    assert!(device_doc("atomik.nothing").is_none());
    assert!(device_doc("").is_none());
}

#[test]
fn the_sections_of_a_device_are_found_by_their_words() {
    let doc = device_doc("atomik.step-sequencer").unwrap();
    let found = device_sections(doc, "swing", 3);
    assert!(!found.is_empty());
    assert!(
        found
            .iter()
            .any(|s| s.text.to_lowercase().contains("swing"))
    );
    assert!(device_sections(doc, "zzqxjv", 3).is_empty());
    assert!(device_sections(doc, "swing", 1).len() <= 1);
}

#[test]
fn a_code_fence_does_not_split_a_device() {
    let text = "## Foo: `atomik.foo` (Utility)\nintro\n### A\n```\n## Not a heading\n### nor this\n```\nafter\n## Bar: `atomik.bar`\n";
    let docs = parse_devices(text);
    assert_eq!(docs.len(), 2);
    assert_eq!(docs[0].sections.len(), 1);
    assert!(docs[0].sections[0].text.contains("nor this"));
    assert!(docs[0].sections[0].text.contains("after"));
    assert_eq!(docs[1].type_id, "atomik.bar");
}

#[test]
fn every_device_of_the_reference_has_the_type_id_of_its_heading() {
    let all = devices();
    assert!(all.len() > 50, "{}", all.len());
    for d in all {
        assert!(d.type_id.starts_with("atomik."), "{}", d.title);
        assert!(d.title.contains(&d.type_id), "{}", d.title);
    }
}

#[test]
fn the_edit_distance_counts_single_character_changes() {
    assert_eq!(distance("", ""), 0);
    assert_eq!(distance("abc", "abc"), 0);
    assert_eq!(distance("transport.paly", "transport.play"), 2);
    assert_eq!(distance("kitten", "sitting"), 3);
    assert_eq!(distance("", "abc"), 3);
}

// ------------------------------------------------------------------------ citations

#[test]
fn citations_are_split_out_of_the_words() {
    let p = split_citations("See [Manual: Help Mode] and [Manuel : Le mode aide].");
    assert_eq!(
        p,
        [
            Piece::Text("See ".into()),
            Piece::Cite("Help Mode".into()),
            Piece::Text(" and ".into()),
            Piece::Cite("Le mode aide".into()),
            Piece::Text(".".into()),
        ]
    );
    // A bracket that is not a citation stays in the words.
    for words in [
        "a [b] c",
        "no mark",
        "an [open one",
        "[Manual:]",
        "[Manuals: x]",
        "[Manual Help Mode]",
        "[Manual: a\nb]",
    ] {
        assert_eq!(
            split_citations(words),
            [Piece::Text(words.into())],
            "{words}"
        );
    }
    // The label is not case sensitive; an open bracket before a citation does not hide it.
    assert_eq!(
        split_citations("[[Manual: x] [manual: y]"),
        [
            Piece::Text("[".into()),
            Piece::Cite("x".into()),
            Piece::Text(" ".into()),
            Piece::Cite("y".into()),
        ]
    );
    // A heading that is absurdly long is not a heading.
    let long = format!("[Manual: {}]", "x".repeat(200));
    assert_eq!(split_citations(&long), [Piece::Text(long.clone())]);
}

#[test]
fn a_cited_section_becomes_a_link_and_one_that_does_not_exist_stays_plain_text() {
    atomik_ui::i18n::with_language(Lang::English, || {
        let c = resolve_citations(
            "Turn it on with Shift+F1 (see [Manual: Help Mode]).\n[Manual: No Such Section]",
        );
        assert_eq!(
            c.links,
            [CiteLink {
                label: "Manual: Help Mode".into(),
                section: "help-mode".into()
            }]
        );
        // The existing one stays in the sentence; the missing one is words, not a link.
        assert!(c.body.contains("(see Manual: Help Mode)"), "{}", c.body);
        assert!(c.body.contains("Manual: No Such Section"), "{}", c.body);
        assert!(!c.body.contains('['), "{}", c.body);
    });
}

#[test]
fn a_citation_alone_on_its_line_is_carried_by_its_link_and_each_section_links_once() {
    atomik_ui::i18n::with_language(Lang::English, || {
        let c = resolve_citations(
            "Shift+F1 turns it on.\n\n[Manual: Help Mode]\n\nAgain: [Manual: Help Mode] and [Manual: help-mode].",
        );
        assert_eq!(c.links.len(), 1, "{:?}", c.links);
        assert_eq!(
            c.body,
            "Shift+F1 turns it on.\n\nAgain: Manual: Help Mode and Manual: Help Mode."
        );
    });
}

#[test]
fn a_citation_resolves_in_either_language_and_the_label_follows_the_interface() {
    // An English heading, French interface: the link says what the French manual calls it.
    atomik_ui::i18n::with_language(Lang::French, || {
        let c = resolve_citations("Voir [Manual: Help Mode].");
        assert_eq!(
            c.links,
            [CiteLink {
                label: "Manuel : Le mode aide".into(),
                section: "help-mode".into()
            }]
        );
        assert_eq!(c.body, "Voir Manuel : Le mode aide.");
        // A French heading, found the same way.
        let c = resolve_citations("Voir [Manuel : Le mode aide].");
        assert_eq!(c.links.len(), 1);
    });
    atomik_ui::i18n::with_language(Lang::English, || {
        let c = resolve_citations("See [Manuel : Le mode aide].");
        assert_eq!(c.links[0].label, "Manual: Help Mode");
        assert_eq!(c.links[0].section, "help-mode");
    });
}

#[test]
fn an_answer_without_citations_is_unchanged() {
    let c = resolve_citations("Just words.\nTwo lines.");
    assert_eq!(c.body, "Just words.\nTwo lines.");
    assert!(c.links.is_empty());
    assert_eq!(resolve_citations("").body, "");
}
