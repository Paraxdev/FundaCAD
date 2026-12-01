use super::*;

const D: &str = "e60c4803eaf2ac8be492c18e";
const W: &str = "d2558da712764516cc9fec62";
const E: &str = "6bed6b43463f6a46a37b4a22";

fn link(wvm: Option<(Wvm, &str)>, eid: Option<&str>) -> Link {
    Link {
        base: "https://cad.onshape.com".into(),
        did: D.into(),
        wvm: wvm.map(|(k, id)| (k, id.to_string())),
        eid: eid.map(str::to_string),
    }
}

#[test]
fn reads_a_workspace_version_and_microversion_part_studio() {
    for (s, k) in [("w", Wvm::W), ("v", Wvm::V), ("m", Wvm::M)] {
        let got = parse(&format!("https://cad.onshape.com/documents/{D}/{s}/{W}/e/{E}"));
        assert_eq!(got, Ok(link(Some((k, W)), Some(E))));
    }
}

#[test]
fn reads_a_link_with_no_element_as_the_whole_document() {
    assert_eq!(parse(&format!("https://cad.onshape.com/documents/{D}/w/{W}")), Ok(link(Some((Wvm::W, W)), None)));
    assert_eq!(parse(&format!("https://cad.onshape.com/documents/{D}/")), Ok(link(None, None)));
}

#[test]
fn accepts_a_company_host_spaces_around_a_query_and_a_fragment() {
    let got = parse(&format!("  https://acme.onshape.com/documents/{D}/w/{W}/e/{E}?renderMode=0&uiState=x#hash \n"));
    let mut want = link(Some((Wvm::W, W)), Some(E));
    want.base = "https://acme.onshape.com".into();
    assert_eq!(got, Ok(want));
}

#[test]
fn refuses_anything_that_is_not_an_onshape_document_link() {
    let short = &D[1..];
    for bad in [
        format!("http://cad.onshape.com/documents/{D}/w/{W}/e/{E}"),
        format!("https://evil.com/documents/{D}/w/{W}/e/{E}"),
        format!("https://evilonshape.com/documents/{D}/w/{W}/e/{E}"),
        format!("https://onshape.com/documents/{D}/w/{W}/e/{E}"),
        format!("https://a.b.onshape.com/documents/{D}/w/{W}/e/{E}"),
        format!("https://cad.onshape.com.evil.net/documents/{D}/w/{W}/e/{E}"),
        format!("https://onshape.com@evil.com/documents/{D}"),
        format!("https://user@cad.onshape.com/documents/{D}"),
        format!("https://cad.onshape.com:8443/documents/{D}"),
        format!("https://cad.onshape.com/documents/{short}/w/{W}/e/{E}"),
        format!("https://cad.onshape.com/documents/{D}/x/{W}/e/{E}"),
        format!("https://cad.onshape.com/documents/{D}/w/{W}/e/{E}/extra"),
        format!("https://cad.onshape.com/documents/{D}/w/{W}/x/{E}"),
        format!("https://cad.onshape.com/documents/{D}/w"),
        "not a link".into(),
        String::new(),
    ] {
        assert!(parse(&bad).is_err(), "{bad}");
    }
    assert_eq!(parse("not a link"), Err(BadLink::NotALink));
    assert_eq!(parse("https://evil.com/documents/x"), Err(BadLink::NotOnshape));
    assert_eq!(parse("https://cad.onshape.com/x"), Err(BadLink::NotADocument));
}

#[test]
fn records_the_link_without_its_query_or_fragment() {
    let l = parse(&format!("https://cad.onshape.com/documents/{D}/w/{W}/e/{E}?key=secret#x")).unwrap();
    assert_eq!(source_of(&l), format!("https://cad.onshape.com/documents/{D}/w/{W}/e/{E}"));
}

#[test]
fn an_onshape_host_is_one_label_under_onshape_com() {
    assert!(is_onshape_host("cad.onshape.com"));
    assert!(is_onshape_host("ACME.onshape.com"));
    for bad in ["onshape.com", ".onshape.com", "a.b.onshape.com", "evilonshape.com", "cad.onshape.com.evil.net"] {
        assert!(!is_onshape_host(bad), "{bad}");
    }
}
