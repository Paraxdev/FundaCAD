//! People read American English here. The names of select cases and arguments are not read by them, so only
//! the text of a line counts. A new British word seen in a review is added here.

use super::format::{parse, Node};

const STEMS: &str = "centred centring colour grey centre metre favourite behaviour neighbour honour organis recognis \
    customis optimis normalis minimis maximis initialis synchronis visualis summaris stabilis quantis rasteris serialis \
    utilis prioritis analyse analysing labelled labelling cancelled cancelling travelled travelling modelled modelling \
    licence catalogue dialogue mould fibre aluminium chequered sulphur lustre levelled signalled defence artefact \
    apologis plough tyre judgement manoeuvr vapour flavour labour armour rigour whilst learnt draught sceptic practise \
    ageing favour maths focussed jewellery acknowledgement notaris storey";
const WITH_IZE: &str = "real special general final categor local penal standard author memor symbol vector parameter \
    discret equal random linear character item harmon crystall emphas polar digit token modern personal capital central \
    neutral material";
const ISE: [&str; 7] = ["ise", "ised", "ises", "iser", "isers", "ising", "isation"];

fn british(text: &str) -> Vec<String> {
    let ise = |w: &str| {
        ISE.iter().filter_map(|e| w.strip_suffix(e)).any(|stem| {
            let bare = ["re", "un", "de"].iter().filter_map(|p| stem.strip_prefix(p)).chain([stem]);
            WITH_IZE.split_whitespace().any(|w| bare.clone().any(|b| b == w))
        })
    };
    text.split(|c: char| !c.is_alphabetic())
        .map(str::to_lowercase)
        .filter(|w| w == "fulfil" || STEMS.split_whitespace().any(|s| w.contains(s)) || ise(w))
        .collect()
}

fn read(nodes: &[Node], out: &mut String) {
    for n in nodes {
        match n {
            Node::Text(t) => out.push_str(t),
            Node::Arg { .. } | Node::Pound => out.push('9'),
            Node::Plural { options, .. } | Node::Select { options, .. } => {
                for (_, o) in options {
                    out.push(' ');
                    read(o, out);
                }
            }
        }
    }
}

fn found(file: &str, json: &str) -> Vec<String> {
    let lines: serde_json::Map<String, serde_json::Value> = serde_json::from_str(json).unwrap();
    let mut bad = vec![];
    for (key, line) in lines.iter().filter_map(|(k, v)| Some((k, v.as_str()?))) {
        let mut text = String::new();
        match parse(line) {
            Ok(nodes) => read(&nodes, &mut text),
            Err(_) => text.push_str(line),
        }
        bad.extend(british(&text).into_iter().map(|w| format!("{file} {key}: {w}")));
    }
    bad
}

#[test]
fn the_english_text_is_american() {
    let mut bad = found("app", include_str!("locales/en.json"));
    let plugins = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugins");
    let mut read = 0;
    for dir in std::fs::read_dir(plugins).unwrap().flatten() {
        if let Ok(json) = std::fs::read_to_string(dir.path().join("locales/en.json")) {
            bad.extend(found(&dir.file_name().to_string_lossy(), &json));
            read += 1;
        }
    }
    assert!(read > 0, "no plugin has English text");
    assert!(bad.is_empty(), "write American English: {bad:#?}");
}

#[test]
fn british_words_are_found_and_american_ones_pass() {
    assert_eq!(british("Two Colours, unrealised in grey"), ["colours", "unrealised", "grey"]);
    assert!(british("Colors realized in gray, raise the parameter, a precise promise otherwise").is_empty());
    let line = r#"{"a.centre": "{kind, select, centre {Center} other {{colour}}}"}"#;
    assert!(found("", line).is_empty(), "keys, case names and arguments are not read by people");
}
