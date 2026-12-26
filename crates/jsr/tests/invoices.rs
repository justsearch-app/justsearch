//! An electronic invoice (XRechnung, UBL or CII) reads like an invoice and is found by its
//! seller, number and total; every other XML file stays as it is.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#[allow(dead_code)]
mod personal_support;
use personal_support::{Home, name};
use std::fs;

fn paths(home: &Home, ix: &str, question: &str) -> Vec<String> {
    home.ok(&["search", ix, question, "--json"])
        .lines()
        .filter_map(|l| serde_json::from_str::<serde_json::Value>(l).ok())
        .filter_map(|v| v["path"].as_str().map(str::to_owned))
        .collect()
}

#[test]
fn an_electronic_invoice_reads_like_an_invoice_and_other_xml_stays_as_it_is() {
    let home = Home::new();
    let root = home.folder("Downloads");
    let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../office/tests/data");
    // Names that say nothing: the root element and its namespace decide.
    fs::copy(
        data.join("xrechnung-ubl.xml"),
        root.join("download (3).xml"),
    )
    .unwrap();
    fs::copy(data.join("xrechnung-cii.xml"), root.join("export.xml")).unwrap();
    let plain =
        "<?xml version=\"1.0\"?>\n<Invoice><ID>77</ID><Note>ohne Namensraum</Note></Invoice>\n";
    fs::write(root.join("rechnung.xml"), plain).unwrap();
    let index = home.home().join("ix");
    let (folder, ix) = (name(&root), index.to_str().unwrap());
    home.ok(&["index", folder, ix]);

    let ubl = home.ok(&["text", ix, "download (3).xml"]);
    for line in [
        "Rechnung RE-2024-0815 · Tischlerei Holzwerk Brandt GmbH\n",
        "\nVerkäufer: Tischlerei Holzwerk Brandt GmbH\n",
        "\nKäufer: Stadt Musterhausen, Amt für Schulen\n",
        "\nFällig am: 14.02.2024\n",
        "\nZu zahlen: 1.734,43 EUR\n",
        "\n  1. Regalsystem Eiche – 2 Stück × 412,50 EUR = 825,00 EUR, USt 19 %\n",
        "\n  IBAN: DE02120300000000202051\n",
        "\n  ProfileID: urn:fdc:peppol.eu:2017:poacc:billing:01:1.0\n",
    ] {
        assert!(ubl.contains(line), "{line}:\n{ubl}");
    }
    assert!(!ubl.contains("<cbc:"), "{ubl}");
    let cii = home.ok(&["text", ix, "export.xml"]);
    for line in [
        "Rechnung 2023-11-0042 · Elektro Sommer KG\n",
        "\nRechnungsdatum: 03.11.2023\n",
        "\nZu zahlen: 986,31 EUR\n",
        "\n  2. Installation und Anmeldung beim Netzbetreiber – 1 pauschal × 350,00 EUR = 350,00 EUR, USt 19 %\n",
    ] {
        assert!(cii.contains(line), "{line}:\n{cii}");
    }
    assert!(!cii.contains("<ram:"), "{cii}");
    // Another XML file, even one with an Invoice root and an invoice's name, is read as it is.
    assert!(home.ok(&["text", ix, "rechnung.xml"]).ends_with(plain));

    for (question, file) in [
        ("rechnung holzwerk", "download (3).xml"),
        ("RE-2024-0815", "download (3).xml"),
        ("1.734,43", "download (3).xml"),
        ("rechnung elektro sommer", "export.xml"),
        ("986,31", "export.xml"),
    ] {
        assert_eq!(
            paths(&home, ix, question).first().map(String::as_str),
            Some(file),
            "{question}"
        );
    }
    let found = home.ok(&["search", ix, "wallbox", "--json"]);
    assert!(
        found.contains("\"title\":\"Rechnung 2023-11-0042 · Elektro Sommer KG\""),
        "{found}"
    );
}
