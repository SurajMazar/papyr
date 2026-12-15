// Portions ported from PDF.js (https://github.com/mozilla/pdf.js),
// Copyright Mozilla Foundation, licensed under the Apache License 2.0. This
// file is distributed under the Apache License 2.0 only; see NOTICE.

//! PDF.js's text normalisation and bidi reordering, applied to each text
//! item when it is finished (its `runBidiTransform`).
//!
//! PDF content streams draw right-to-left text in visual order. PDF.js runs a
//! simplified Unicode bidi algorithm over each item to put it back in logical
//! order, and reports the item as `rtl` when most of it is right-to-left. This
//! is a line-for-line port, quirks included, so papyr's items match: the
//! character classes come from PDF.js's own tables (see scripts/gen_bidi.mjs),
//! and `<` and `>` are dropped from any item that contains right-to-left text.

#[rustfmt::skip]
#[path = "normalize_table.rs"]
mod normalize_table;
#[rustfmt::skip]
#[path = "bidi_table.rs"]
mod table;

use table::{ARABIC_TYPES, BASE_TYPES};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BidiType {
    L,
    R,
    Al,
    En,
    Es,
    Et,
    An,
    Cs,
    Nsm,
    Bn,
    B,
    S,
    Ws,
    On,
    /// An unassigned slot in PDF.js's Arabic table.
    Invalid,
}

use BidiType::*;

/// Rewrites the characters PDF.js's `normalizeUnicode` rewrites (ligatures,
/// presentation forms, odd spaces) to their NFKC forms.
pub(crate) fn normalize(s: &str) -> String {
    let table = normalize_table::NORMALIZE;
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match table.binary_search_by_key(&c, |&(k, _)| k) {
            Ok(i) => out.push_str(table[i].1),
            Err(_) => out.push(c),
        }
    }
    out
}

fn class(c: char) -> BidiType {
    let u = c as u32;
    match u {
        0..=0xff => BASE_TYPES[u as usize],
        0x0590..=0x05f4 => R,
        0x0600..=0x06ff => ARABIC_TYPES[(u & 0xff) as usize],
        0x0700..=0x08ac | 0xfb50..=0xfdff | 0xfe70..=0xfeff => Al,
        _ => L,
    }
}

/// Reorders `s` into logical order. Returns the text and whether the item
/// reads right to left.
pub(crate) fn bidi(s: &str) -> (String, bool) {
    let mut chars: Vec<char> = s.chars().collect();
    let n = chars.len();
    if n == 0 {
        return (String::new(), false);
    }
    let mut types: Vec<BidiType> = chars.iter().map(|&c| class(c)).collect();
    let num_bidi = types.iter().filter(|t| matches!(t, R | Al | An)).count();
    if num_bidi == 0 {
        return (s.to_string(), false);
    }
    let (ltr, start_level) = if (num_bidi as f64) / (n as f64) < 0.3 && n > 4 {
        (true, 0u8)
    } else {
        (false, 1u8)
    };
    let mut levels = vec![start_level; n];
    let e = if start_level & 1 == 1 { R } else { L };
    let (sor, eor) = (e, e);

    // W1: a non-spacing mark takes the type of the character before it.
    let mut last = sor;
    for t in types.iter_mut() {
        if *t == Nsm {
            *t = last;
        } else {
            last = *t;
        }
    }
    // W2: European numbers after Arabic letters are Arabic numbers.
    last = sor;
    for t in types.iter_mut() {
        match *t {
            En => *t = if last == Al { An } else { En },
            R | L | Al => last = *t,
            _ => {}
        }
    }
    // W3
    for t in types.iter_mut() {
        if *t == Al {
            *t = R;
        }
    }
    // W4: one separator between two numbers of the same kind joins them.
    for i in 1..n.saturating_sub(1) {
        if types[i] == Es && types[i - 1] == En && types[i + 1] == En {
            types[i] = En;
        }
        if types[i] == Cs
            && (types[i - 1] == En || types[i - 1] == An)
            && types[i + 1] == types[i - 1]
        {
            types[i] = types[i - 1];
        }
    }
    // W5: terminators next to European numbers are European numbers.
    for i in 0..n {
        if types[i] == En {
            for j in (0..i).rev() {
                if types[j] != Et {
                    break;
                }
                types[j] = En;
            }
            for t in types.iter_mut().skip(i + 1) {
                if *t != Et {
                    break;
                }
                *t = En;
            }
        }
    }
    // W6
    for t in types.iter_mut() {
        if matches!(t, Ws | Es | Et | Cs) {
            *t = On;
        }
    }
    // W7
    last = sor;
    for t in types.iter_mut() {
        match *t {
            En => *t = if last == L { L } else { En },
            R | L => last = *t,
            _ => {}
        }
    }
    // N1: neutrals between two strong types of the same direction take it.
    let strong = |t: BidiType| match t {
        L => Some(L),
        R | En | An => Some(R),
        _ => None,
    };
    let mut i = 0;
    while i < n {
        if types[i] == On {
            let end = (i + 1..n).find(|&j| types[j] != On).unwrap_or(n);
            let before = (0..i).rev().find_map(|j| strong(types[j])).unwrap_or(sor);
            let after = (end..n).find_map(|j| strong(types[j])).unwrap_or(eor);
            if before == after {
                types[i..end].fill(before);
            }
            i = end;
        } else {
            i += 1;
        }
    }
    // N2
    for t in types.iter_mut() {
        if *t == On {
            *t = e;
        }
    }
    // I1, I2
    for (t, level) in types.iter().zip(levels.iter_mut()) {
        if *level & 1 == 0 {
            match t {
                R => *level += 1,
                An | En => *level += 2,
                _ => {}
            }
        } else if matches!(t, L | An | En) {
            *level += 1;
        }
    }
    // L2: reverse each run at or above each level, highest first.
    let highest = *levels.iter().max().unwrap();
    let lowest_odd = levels
        .iter()
        .copied()
        .filter(|l| l & 1 == 1)
        .min()
        .unwrap_or(99);
    let mut level = highest;
    while level >= lowest_odd {
        let mut start: Option<usize> = None;
        for i in 0..n {
            if levels[i] < level {
                if let Some(s) = start.take() {
                    chars[s..i].reverse();
                }
            } else if start.is_none() {
                start = Some(i);
            }
        }
        if let Some(s) = start {
            chars[s..n].reverse();
        }
        if level == 0 {
            break;
        }
        level -= 1;
    }
    let text = chars
        .into_iter()
        .filter(|&c| c != '<' && c != '>')
        .collect();
    (text, !ltr)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ligatures_expand() {
        assert_eq!(
            normalize("\u{fb01}nd \u{fb02}y\u{fb05}"),
            "find fly\u{17f}t"
        );
    }

    #[test]
    fn latin_text_is_untouched() {
        assert_eq!(bidi("Hello <b>"), ("Hello <b>".to_string(), false));
    }

    #[test]
    fn hebrew_is_reversed_and_marked_rtl() {
        // Visual order "םולש" reads as "שלום".
        assert_eq!(bidi("םולש"), ("שלום".to_string(), true));
    }

    /// Every case from scripts/gen_bidi_cases.mjs, which records what
    /// PDF.js's own bidi() returns.
    #[test]
    fn matches_pdfjs_on_generated_cases() {
        let cases = include_str!("../tests/fixtures/bidi-cases.tsv");
        let mut failures = Vec::new();
        for line in cases.lines() {
            let mut f = line.split('\t');
            let (input, want, dir) = (f.next().unwrap(), f.next().unwrap(), f.next().unwrap());
            let (got, rtl) = bidi(input);
            if got != want || rtl != (dir == "rtl") {
                failures.push(format!(
                    "{input:?}: want {want:?} {dir}, got {got:?} rtl={rtl}"
                ));
            }
        }
        assert!(
            failures.is_empty(),
            "{} of {} differ:\n{}",
            failures.len(),
            cases.lines().count(),
            failures[..failures.len().min(10)].join("\n")
        );
    }

    #[test]
    fn numbers_inside_rtl_keep_their_order() {
        // Visual "123 םולש": the word is reversed, the number is not.
        let (text, rtl) = bidi("123 םולש");
        assert!(rtl);
        assert_eq!(text, "שלום 123");
    }
}
