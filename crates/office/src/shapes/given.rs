//! Table styles PowerPoint knows without the file saying them, by the numbers it gives them.
use super::tree::Node;
use crate::Limits;

const MEDIUM_2: [&str; 7] = [
    "073A0DAA-6AF3-43AB-8588-CEC1D06C72B9",
    "5C22544A-7EE6-4342-B048-85BDC9FD1C3A",
    "21E4AEA4-8DFA-4A89-87EB-49C32662AFE0",
    "F5AB1C69-6EDB-4FF4-983F-18BD219EF322",
    "00A15C55-8517-42AA-B614-E9B94910E393",
    "7DF18680-E054-41AD-8BC1-D1AEF772440D",
    "93296810-A885-4BE3-A3E7-6D5BEEA58F35",
];
const MEDIUM_3: [&str; 7] = [
    "8EC20E35-A176-4012-BC5E-935CFFF8708E",
    "6E25E649-3F16-4E02-A733-19D2CDBF48F0",
    "85BE263C-DBD7-4A20-BB59-AAB30ACAA65A",
    "EB344D84-9AFB-497E-A393-DC336BA19D2E",
    "EB9631B5-78F2-41C9-869B-9F39066F8104",
    "74C1A8A3-306A-4EB7-A6B1-4F7E0EB9C5D6",
    "2A488322-F2BA-4B5B-9748-0D474271808F",
];
const LIGHT_3: [&str; 7] = [
    "616DA210-FB5B-4158-B5E0-FEB733F419BA",
    "BC89EF96-8CEA-46FF-86C4-4CE0E7609802",
    "5DA37D80-6434-44D0-A028-1B22A696006F",
    "8799B23B-EC83-4686-B30A-512413B5E67A",
    "ED083AE6-46FA-4A59-8FB0-9F97EB10719F",
    "BDBED569-4797-4DF1-A0F4-6AAB3CD982D8",
    "E8B1032C-EA38-4F05-BA0D-38AFFFC7BED3",
];
const GRID: &str = "5940675A-B579-460E-94D1-54222C63F5DA";

fn fill(color: &str, tint: u32) -> String {
    let tint = if tint > 0 {
        format!("<tint val=\"{tint}000\"/>")
    } else {
        String::new()
    };
    format!("<fill><solidFill><schemeClr val=\"{color}\">{tint}</schemeClr></solidFill></fill>")
}
fn borders(all: &[(&str, u32, &str)]) -> String {
    let one = |(side, width, color): &(&str, u32, &str)| {
        format!(
            "<{side}><ln w=\"{width}\"><solidFill><schemeClr val=\"{color}\"/></solidFill></ln></{side}>"
        )
    };
    let all: String = all.iter().map(one).collect();
    format!("<tcBdr>{all}</tcBdr>")
}
fn part(name: &str, bold: bool, ink: &str, borders: &str, fill: &str) -> String {
    let bold = if bold { " b=\"on\"" } else { "" };
    let ink = if ink.is_empty() {
        String::new()
    } else {
        format!("<tcTxStyle{bold}><fontRef idx=\"minor\"/><schemeClr val=\"{ink}\"/></tcTxStyle>")
    };
    format!("<{name}>{ink}<tcStyle>{borders}{fill}</tcStyle></{name}>")
}

pub(super) fn style(id: &str) -> Option<Node> {
    let id = id.trim_matches(['{', '}']).to_ascii_uppercase();
    let find = |all: &[&str]| all.iter().position(|v| *v == id);
    let own = |n: usize| {
        if n == 0 {
            "dk1".to_owned()
        } else {
            format!("accent{n}")
        }
    };
    let sides = ["left", "right", "top", "bottom", "insideH", "insideV"];
    let around = |width, color| borders(&sides.map(|s| (s, width, color)));
    let parts = if let Some(n) = find(&MEDIUM_2) {
        let own = &own(n);
        let strong = |name, edge: &str| part(name, true, "lt1", edge, &fill(own, 0));
        [
            part(
                "wholeTbl",
                false,
                "dk1",
                &around(12_700, "lt1"),
                &fill(own, 20),
            ),
            part("band1H", false, "", "", &fill(own, 40)),
            part("band1V", false, "", "", &fill(own, 40)),
            strong("lastCol", ""),
            strong("firstCol", ""),
            strong("lastRow", &borders(&[("top", 38_100, "lt1")])),
            strong("firstRow", &borders(&[("bottom", 38_100, "lt1")])),
        ]
        .concat()
    } else if let Some(n) = find(&MEDIUM_3) {
        let own = &own(n);
        let edges = [("top", 25_400, "dk1"), ("bottom", 25_400, "dk1")];
        [
            part("wholeTbl", false, "dk1", &borders(&edges), &fill("lt1", 0)),
            part("band1H", false, "", "", &fill("dk1", 20)),
            part("band1V", false, "", "", &fill("dk1", 20)),
            part("lastCol", true, "lt1", "", &fill(own, 0)),
            part("firstCol", true, "lt1", "", &fill(own, 0)),
            part(
                "lastRow",
                true,
                "dk1",
                &borders(&[("top", 50_800, "dk1")]),
                &fill("lt1", 0),
            ),
            part(
                "firstRow",
                true,
                "lt1",
                &borders(&[("bottom", 25_400, "dk1")]),
                &fill(own, 0),
            ),
        ]
        .concat()
    } else if let Some(n) = find(&LIGHT_3) {
        let own = &own(n);
        let band = format!(
            "<fill><solidFill><schemeClr val=\"{own}\"><alpha val=\"20000\"/></schemeClr></solidFill></fill>"
        );
        [
            part("wholeTbl", false, "tx1", &around(12_700, own), ""),
            part("band1H", false, "", "", &band),
            part("band1V", false, "", "", &band),
            part("lastCol", true, "tx1", "", ""),
            part("firstCol", true, "tx1", "", ""),
            part(
                "lastRow",
                true,
                "tx1",
                &borders(&[("top", 50_800, own)]),
                "",
            ),
            part(
                "firstRow",
                true,
                own,
                &borders(&[("bottom", 25_400, own)]),
                "",
            ),
        ]
        .concat()
    } else if id == GRID {
        part("wholeTbl", false, "tx1", &around(12_700, "tx1"), "")
    } else {
        return None;
    };
    Node::read(&format!("<tblStyle>{parts}</tblStyle>"), &Limits::default()).ok()
}
