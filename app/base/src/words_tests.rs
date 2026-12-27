//! Made-up documents of every kind, and nonsense.

use super::*;
use std::time::Instant;

/// Only numbers come out, no names and no words. It looks at the documents on this PC and changes nothing.
#[test]
#[ignore = "looks at this PC"]
fn how_well_on_this_pc() {
    let mut line = vec![std::path::PathBuf::from(std::env::var("SPEED_LOOK").unwrap_or("C:\\".into()))];
    let mut files: Vec<(std::path::PathBuf, u64)> = Vec::new();
    while let Some(folder) = line.pop() {
        for one in fs::read_dir(&folder).into_iter().flatten().flatten() {
            let Ok(kind) = one.file_type() else { continue };
            if kind.is_dir() {
                line.push(one.path());
            } else if how(&one.file_name().to_string_lossy()) == Some(How::Document) {
                files.push((one.path(), one.metadata().map_or(0, |m| m.len())));
            }
        }
    }
    let mut kinds: std::collections::BTreeMap<String, Vec<(f64, u64, Option<[usize; 4]>)>> = Default::default();
    let next = std::sync::atomic::AtomicUsize::new(0);
    let all = std::sync::Mutex::new(&mut kinds);
    std::thread::scope(|s| {
        for _ in 0..4 {
            s.spawn(|| {
                while let Some((file, size)) = files.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) {
                    let end = file.extension().unwrap().to_string_lossy().to_ascii_lowercase();
                    if *size > LARGEST_DOCUMENT {
                        continue;
                    }
                    let start = Instant::now();
                    let zip = is_zip(file) == Some(true);
                    let text = if zip { super::start(file, How::Document).map(|s| s.lines.join("\n")) } else { fs::read(file).ok().and_then(|d| document(&d, file, usize::MAX)).map(|d| d.0) };
                    let numbers = text.map(|t| [t.chars().count(), t.split_whitespace().filter(|w| (2..=14).contains(&w.chars().count())).count(), t.split_whitespace().count(), t.chars().filter(|c| c.is_control() && !matches!(c, '\n' | '\t') || matches!(c, '\u{E000}'..='\u{F8FF}' | '\u{FFFD}')).count()]);
                    all.lock().unwrap().entry(if zip { end + " (zip)" } else { end }).or_default().push((start.elapsed().as_secs_f64(), *size, numbers));
                }
            });
        }
    });
    for (end, all) in &kinds {
        let good: Vec<_> = all.iter().filter_map(|a| a.2).collect();
        let sum = |i: usize| good.iter().map(|g| g[i]).sum::<usize>();
        let slow = all.iter().max_by(|a, b| a.0.total_cmp(&b.0)).unwrap();
        println!("{end}: {} files, {} not read, {} without words, {} letters, {} of {} words of a usual length, {} odd signs, {:.2} s in all, slowest {:.2} s for {} KB", all.len(), all.len() - good.len(), good.iter().filter(|g| g[2] < 5).count(), sum(0), sum(1), sum(2), sum(3), all.iter().map(|a| a.0).sum::<f64>(), slow.0, slow.1 >> 10);
    }
}

/// For looking at documents that were made for this.
#[test]
#[ignore = "shows what is in the files of a folder"]
fn what_they_say() {
    for one in fs::read_dir(std::env::var("SPEED_LOOK").unwrap()).unwrap().flatten() {
        let start = Instant::now();
        let text = start_of(&one.path());
        println!("== {:?} {} ms\n{}", one.file_name(), start.elapsed().as_millis(), text.chars().take(900).collect::<String>());
    }
}

fn start_of(file: &Path) -> String {
    super::start(file, How::Document).map_or("NOT READ".into(), |s| s.lines.join("\n"))
}

fn read(data: &[u8], name: &str) -> Option<String> {
    document(data, Path::new(name), usize::MAX).map(|d| d.0)
}

/// Packed the simplest way, as a PDF wants it.
fn flat(data: &[u8]) -> Vec<u8> {
    let mut out = vec![0x78, 0x01];
    out.push(1);
    out.extend((data.len() as u16).to_le_bytes());
    out.extend((!(data.len() as u16)).to_le_bytes());
    out.extend(data);
    out
}

fn stream(id: u32, about: &str, data: &[u8]) -> Vec<u8> {
    [format!("{id} 0 obj\n<<{about}/Length {}>>\nstream\r\n", data.len()).as_bytes(), data, b"\nendstream\nendobj\n"].concat()
}

/// Two pages, with letters looked up in a list, named letters, and one page drawn in another drawing.
fn a_pdf() -> Vec<u8> {
    let map = b"/CIDInit begincmap 1 begincodespacerange <0000><FFFF> endcodespacerange 2 beginbfchar <0001><0048> <0002><00650072> endbfchar 1 beginbfrange <0003><0005><006E> endbfrange 1 beginbfrange <0006><0007>[<0066006C><0079>] endbfrange endcmap";
    // H er o n / fl y, with a gap between them that is only a move.
    let one = b"q 1 0 0 1 50 700 cm BT /F1 12 Tf 1 0 0 1 0 0 Tm <0001> Tj [<0002> 20 <0004>] TJ <0003> Tj ET Q BT /F1 12 Tf 1 0 0 1 100 700 Tm <0006>Tj <0007>Tj 0 -20 Td <0001>Tj ET /X1 Do";
    let two = b"BT /F2 10 Tf 14 TL 20 500 Td (caf\\351 \\(two\\)) Tj T* (\\001\\002) Tj (w) Tj [(Wo) -400 (rd)] TJ ET BI /W 1 /H 1 ID \x01(( EI Q BT /F2 10 Tf 20 100 Td (end) Tj ET";
    let form = b"BT /F2 8 Tf 0 0 Td (inside a form) Tj ET";
    let packed = b"5 0 6 60 <</Type/Page/Parent 2 0 R/Contents 9 0 R/Resources 7 0 R>>  <</Type/Page/Parent 2 0 R/Contents[10 0 R]>>";
    [
        &b"%PDF-1.5\n1 0 obj <</Type/Catalog/Pages 2 0 R>> endobj\n2 0 obj\n<</Type/Pages/Kids[5 0 R 6 0 R]/Count 2/Resources 7 0 R>>\nendobj\n"[..],
        b"7 0 obj <</Font<</F1 3 0 R/F2 4 0 R>>/XObject<</X1 12 0 R>>>> endobj\n",
        b"3 0 obj <</Type/Font/Subtype/Type0/Encoding/Identity-H/ToUnicode 8 0 R/DescendantFonts[<</DW 500/W[1[700 900] 3 5 550]>>]>> endobj\n",
        b"4 0 obj <</Type/Font/Subtype/Type1/BaseFont/Times/Encoding<</Differences[1/fi/uni0416]/BaseEncoding/WinAnsiEncoding>>>> endobj\n",
        &stream(8, "/Filter/FlateDecode", &flat(map)),
        &stream(9, "/Filter/FlateDecode", &flat(one)),
        &stream(10, "", two),
        &stream(11, "/Type/ObjStm/N 2/First 9/Filter/FlateDecode", &flat(&packed[..])),
        &stream(12, "/Type/XObject/Subtype/Form/Matrix[1 0 0 1 50 300]", form),
        b"trailer <</Root 1 0 R>>\n%%EOF",
    ]
    .concat()
}

#[test]
fn a_pdf_says_it() {
    let text = read(&a_pdf(), "a.pdf").unwrap();
    assert_eq!(text, "Heron fly\nH\ninside a form\ncafé (two)\nfiЖwWo rd\nend\n");
    // The wrong length does not matter, and neither does rubbish around it.
    let mut broken = a_pdf();
    (0..broken.len() - 7).for_each(|i| if &broken[i..i + 7] == b"/Length" { broken[i + 2] = b'o' });
    assert!(read(&broken, "a.pdf").unwrap().contains("inside a form"));
    assert_eq!(read(b"%PDF-1.4 nothing", "a.pdf"), Some(String::new()));
    assert!(document(&a_pdf(), Path::new("a.pdf"), 5).unwrap().1);
}

#[test]
fn a_pdf_says_who_made_it() {
    use crate::pdf::{Made, made};
    let mut pdf = a_pdf();
    pdf.extend(b"\n20 0 obj <</Author(Made \\(Up\\))/Creator<FEFF0DB8D83DDE00>/Producer( )>> endobj\ntrailer <</Root 1 0 R/Info 20 0 R>>\n%%EOF");
    assert_eq!(made(&pdf), Some(Made { author: Some("Made (Up)".into()), app: Some("\u{db8}\u{1f600}".into()), maker: None }));
    assert_eq!((made(&a_pdf()), made(b"no pdf")), (Some(Made::default()), None));
}

/// A drive in a file, with these files in it.
fn drive(files: &[(&str, Vec<u8>)]) -> Vec<u8> {
    const END: u32 = 0xFFFF_FFFE;
    let (mut blocks, mut next): (Vec<u8>, Vec<u32>) = (Vec::new(), Vec::new());
    let mut put = |bytes: &[u8]| {
        let first = next.len() as u32;
        let count = bytes.len().div_ceil(512).max(1);
        blocks.extend(bytes);
        blocks.resize((first as usize + count) * 512, 0);
        (0..count).for_each(|i| next.push(if i + 1 == count { END } else { first + i as u32 + 1 }));
        first
    };
    let line = |name: &str, kind: u8, right: u32, child: u32, first: u32, size: usize| {
        let mut one = vec![0u8; 128];
        let name: Vec<u8> = name.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect();
        one[..name.len()].copy_from_slice(&name);
        one[64..66].copy_from_slice(&(name.len() as u16).to_le_bytes());
        one[66] = kind;
        for (at, n) in [(68, u32::MAX), (72, right), (76, child), (116, first), (120, size as u32)] {
            one[at..at + 4].copy_from_slice(&n.to_le_bytes());
        }
        one
    };
    // The first one is small, so it goes into the small blocks.
    let small = files[0].1.clone();
    assert!(small.len() < 4096);
    let holds = put(&small);
    let small_blocks = small.len().div_ceil(64);
    let small_next = put(&(0..small_blocks as u32).flat_map(|i| if i as usize + 1 == small_blocks { END } else { i + 1 }.to_le_bytes()).collect::<Vec<u8>>());
    let mut list = line("Root Entry", 5, u32::MAX, 1, holds, small.len().next_multiple_of(64));
    for (n, (name, bytes)) in files.iter().enumerate() {
        let mut bytes = bytes.clone();
        if n > 0 {
            bytes.resize(bytes.len().max(4096), 0);
        }
        let first = if n == 0 { 0 } else { put(&bytes) };
        list.extend(line(name, 2, if n + 1 < files.len() { n as u32 + 2 } else { u32::MAX }, u32::MAX, first, bytes.len()));
    }
    let list = put(&list);
    let map = next.len() as u32;
    next.push(0xFFFF_FFFD);
    assert!(next.len() <= 128);
    next.resize(128, u32::MAX);
    blocks.extend(next.iter().flat_map(|n| n.to_le_bytes()));
    let mut head = vec![0u8; 512];
    head[..8].copy_from_slice(&office::START);
    (head[30], head[32]) = (9, 6);
    for (at, n) in [(44, 1), (48, list), (56, 4096), (60, small_next), (64, 1), (68, END), (76, map)] {
        head[at..at + 4].copy_from_slice(&n.to_le_bytes());
    }
    head[80..].fill(0xFF);
    [head, blocks].concat()
}

fn two(text: &str) -> Vec<u8> {
    text.encode_utf16().flat_map(u16::to_le_bytes).collect()
}

fn a_doc() -> Vec<u8> {
    let (first, second) = (b"The heron\x07waits \x13 PAGE \x143\x15 caf\xE9\r".to_vec(), two("Привет 日本\r"));
    let mut main = vec![0u8; 0x400];
    main[..4].copy_from_slice(&[0xEC, 0xA5, 0xC1, 0]);
    main.extend(&first);
    main.resize(0x600, 0);
    main.extend(&second);
    let ends = [0, first.len() as u32, (first.len() + second.len() / 2) as u32];
    let pieces: Vec<u8> = ends.iter().flat_map(|n| n.to_le_bytes()).chain([0, 0]).chain((0x4000_0000u32 | 0x400 * 2).to_le_bytes()).chain([0; 4]).chain(0x600u32.to_le_bytes()).chain([0; 2]).collect();
    let list = [&[1u8, 2, 0, 9, 9, 2][..], &(pieces.len() as u32).to_le_bytes(), &pieces].concat();
    main[0x1A2..0x1A6].copy_from_slice(&7u32.to_le_bytes());
    main[0x1A6..0x1AA].copy_from_slice(&(list.len() as u32).to_le_bytes());
    drive(&[("0Table", [vec![0; 7], list].concat()), ("WordDocument", main)])
}

fn a_ppt() -> Vec<u8> {
    let one = |kind: u16, about: u16, inside: &[u8]| [&about.to_le_bytes()[..], &kind.to_le_bytes(), &(inside.len() as u32).to_le_bytes(), inside].concat();
    let show = one(1000, 15, &[one(1016, 15, &one(4008, 0, b"Click to add title")), one(1006, 15, &[one(4000, 0, &two("Grüße\rzwei")), one(4008, 0, b"plain")].concat())].concat());
    drive(&[("Current User", vec![1; 20]), ("PowerPoint Document", show)])
}

fn an_xls() -> Vec<u8> {
    let one = |kind: u16, inside: &[u8]| [&kind.to_le_bytes()[..], &(inside.len() as u16).to_le_bytes(), inside].concat();
    let cell = |row: u16, more: &[u8]| [&row.to_le_bytes()[..], &[0, 0, 0, 0], more].concat();
    let words = [&[2u8, 0, 0, 0, 3, 0, 0, 0][..], &[5, 0, 0], b"heron", &[4, 0, 8, 1, 0], b"runs", &[1; 4], &[6, 0, 0], b"bro"].concat();
    let book = [
        one(0x809, &[0, 6, 5, 0]),
        one(0x85, &[&[0u8; 6][..], &[5, 0], b"Birds"].concat()),
        one(0xFC, &words),
        one(0x3C, &[&[1u8][..], &two("кен")].concat()), // the word goes on here, in other letters
        one(0xFD, &cell(0, &0u32.to_le_bytes())),
        one(0xFD, &cell(0, &2u32.to_le_bytes())),
        one(0x203, &cell(1, &2.5f64.to_le_bytes())),
        one(0x27E, &cell(1, &((1234u32 << 2) | 3).to_le_bytes())),
        one(0xFD, &cell(2, &1u32.to_le_bytes())),
    ];
    drive(&[("x", vec![1]), ("Workbook", book.concat())])
}

const MAIL: &[u8] = b"From: =?utf-8?B?SsO8cmdlbg==?= <j@example.com>\r\nSubject: =?iso-8859-1?Q?Caf=E9_?=\r\n =?utf-8?Q?=C3=BC?=\r\nContent-Type: multipart/mixed;\r\n boundary=\"xx\"\r\n\r\nnot shown\r\n--xx\r\nContent-Type: text/plain; charset=windows-1251\r\nContent-Transfer-Encoding: quoted-printable\r\n\r\n=CF=F0=E8=E2=E5=F2 long=\r\n line\r\n--xx\r\nContent-Type: text/html\r\nContent-Transfer-Encoding: base64\r\n\r\nPHA+aGVyb248L3A+\r\n--xx\r\nContent-Type: image/png\r\n\r\nPNGPNG\r\n--xx--\r\n";

#[test]
fn older_documents_say_it() {
    assert_eq!(read(&a_doc(), "a.doc").unwrap(), "The heron\twaits 3 café\nПривет 日本\n");
    assert_eq!(read(&a_ppt(), "a.ppt").unwrap(), "Grüße\nzwei\nplain\n");
    assert_eq!(read(&an_xls(), "a.xls").unwrap(), "\nBirds\nheron\tbroкен\n2.5\t12.34\nruns");
    let msg = drive(&[("__substg1.0_0037001F", two("About birds")), ("__substg1.0_1000001E", b"the heron waits".to_vec())]);
    assert!(read(&msg, "a.msg").unwrap().starts_with("About birds\nthe heron waits"));
    assert_eq!(read(&drive(&[("something", vec![1])]), "a.doc"), None);
    // Many a "doc" is something else.
    assert_eq!(read(br"{\rtf1\ansi{\fonttbl{\f0 Arial;}{\f1\fcharset204 A;}}{\*\x no}one\par t\'e9 \f1\'cf\f0  \u8364?{\field{\*\fldinst HYPERLINK}{\fldrslt link}}}", "a.doc").unwrap(), "one\nté П €link");
    assert_eq!(read(b"<html><style>p {}</style><p>one</p><script>x < 3</script><td>two</td></html>", "a.xls").unwrap().split_whitespace().collect::<Vec<_>>(), ["one", "two"]);
    assert_eq!(read(&[1, 0, 2, 0, 5], "a.doc"), None);
    assert_eq!(read(MAIL, "a.eml").unwrap(), "Jürgen <j@example.com>\nCafé ü\nПривет long line\r\n\n heron \n");
}

#[test]
fn books_and_the_rest_say_it() {
    let text = b"<p>heron \x80\x00 waits</p>"; // the odd pair points nowhere, so it is left out
    let mut book = vec![0u8; 78];
    book[60..68].copy_from_slice(b"BOOKMOBI");
    book[77] = 2;
    let from = 78 + 16;
    for at in [from as u32, from as u32 + 32] {
        book.extend(at.to_be_bytes());
        book.extend([0; 4]);
    }
    let mut first = [0u8; 32];
    (first[1], first[9], first[30], first[31]) = (2, 1, 0xFD, 0xE9);
    book.extend(first);
    book.extend(text);
    book.extend([0xC0 | b'x' & 0x7F, 0x80, 3 << 3]);
    assert!(read(&book, "a.mobi").unwrap().contains("heron  waits"));
    let mut out = String::new();
    // Six letters as they are, and six more that repeat them.
    office::apple(&[0, 9, 0, 0, 12, 5 << 2, b'h', b'e', b'r', b'o', b'n', b' ', (6 - 1) << 2 | 2, 6], &mut out);
    assert!(!out.contains("heron heron"));
    out.clear();
    office::apple(&[0, 11, 0, 0, 12, 5 << 2, b'h', b'e', b'r', b'o', b'n', b' ', (6 - 1) << 2 | 2, 6, 0], &mut out);
    assert!(out.contains("heron heron"));
    out.clear();
    office::loose(&[&[1, 2, 3][..], &two("Привет"), &[0, 0, 9], b"plain words", &[0]].concat(), &mut out);
    assert!(out.contains("Привет") && out.contains("plain words"));
}

/// Whatever comes in, an answer comes out, and soon.
#[test]
fn nonsense_does_no_harm() {
    let rtf = br"{\rtf1\ansi{\fonttbl{\f1\fcharset204 A;}}\f1\'cf\u8364?\bin3 abc\par{\*\x no}one}".to_vec();
    let mut all = vec![a_pdf(), a_doc(), a_ppt(), an_xls(), MAIL.to_vec(), rtf];
    if let Ok(more) = std::env::var("SPEED_LOOK") {
        all.extend(fs::read_dir(more).unwrap().flatten().map(|f| fs::read(f.path()).unwrap()));
    }
    let start = Instant::now();
    let mut n = 7u64;
    let mut next = |most: usize| {
        n = n.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (n >> 33) as usize % most.max(1)
    };
    let mut slowest = (0.0, 0);
    for round in 0..if all.len() > 6 { 40_000 } else { 6000 } {
        let which = round % all.len();
        let mut data = all[which].clone();
        for _ in 0..1 + next(12) {
            if data.is_empty() {
                break;
            }
            let at = next(data.len());
            match next(5) {
                0 => data[at] = next(256) as u8,
                1 => data[at] ^= 1 << next(8),
                2 => data[at] = [0, 0xFF, 0x7F, 0x80, b'9', b'(', b'<', b'\\'][next(8)],
                3 => drop(data.drain(at..(at + next(40)).min(data.len()))),
                _ => {
                    let piece = data[at..(at + next(60)).min(data.len())].to_vec();
                    let to = next(data.len());
                    data.splice(to..to, piece);
                }
            }
        }
        let one = Instant::now();
        let _ = read(&data, ["a.pdf", "a.doc", "a.eml", "a.one", "a.mobi"][next(5)]);
        slowest = if one.elapsed().as_secs_f64() > slowest.0 { (one.elapsed().as_secs_f64(), which) } else { slowest };
        if start.elapsed().as_secs() > 50 {
            break;
        }
    }
    println!("slowest: {slowest:?}, all {:?}", start.elapsed());
    assert!(slowest.0 < 5.0, "{slowest:?}");
}
