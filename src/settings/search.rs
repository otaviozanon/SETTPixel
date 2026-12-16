//! Filtering Settings rows by the search field, matching English and
//! Portuguese labels, descriptions, page titles and section headings.

use super::model::{Control, Page, Row};
use crate::i18n::{self, Lang};

/// Lowercase without accents, so "configuracao" finds "Configuração".
fn fold(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        let c = c.to_lowercase().next().unwrap_or(c);
        out.push(match c {
            'á' | 'à' | 'â' | 'ã' | 'ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            c => c,
        });
    }
    out
}

fn push_text(hay: &mut String, key: &str) {
    for lang in Lang::ALL {
        hay.push_str(&fold(i18n::tr_lang(lang, key)));
        hay.push(' ');
    }
}

/// The rows matching `query`, grouped under a heading naming their page.
/// Empty when the query is blank; headings in `pages` are not results.
pub fn results(pages: &[Page], query: &str) -> Vec<Row> {
    let terms: Vec<String> = fold(query.trim()).split_whitespace().map(str::to_string).collect();
    if terms.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::new();
    for page in pages {
        let mut heading = "";
        let mut matched_page = false;
        for row in &page.rows {
            if matches!(row.control, Control::Heading) {
                heading = row.label;
                continue;
            }
            let mut hay = String::new();
            push_text(&mut hay, page.title);
            if !heading.is_empty() {
                push_text(&mut hay, heading);
            }
            push_text(&mut hay, row.label);
            if !row.desc.is_empty() {
                push_text(&mut hay, row.desc);
            }
            if !terms.iter().all(|t| hay.contains(t.as_str())) {
                continue;
            }
            if !matched_page {
                matched_page = true;
                out.push(Row { label: page.title, desc: "", control: Control::Heading, apart: true });
            }
            out.push(row.clone());
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::model::pages;

    fn labels(words: &str) -> Vec<&'static str> {
        results(&pages(), words).into_iter().filter(|r| !matches!(r.control, Control::Heading)).map(|r| r.label).collect()
    }

    #[test]
    fn english_and_portuguese_queries_find_the_same_rows() {
        for query in ["volume", "Volume"] {
            let got = labels(query);
            assert!(got.contains(&"Timer volume"), "{query}: {got:?}");
            assert!(got.contains(&"Volume"), "{query}: {got:?}");
        }
        // Portuguese "tema" finds Theme even when the UI is English, and vice versa.
        assert!(labels("tema").contains(&"Theme"), "{:?}", labels("tema"));
        assert!(labels("tema").contains(&"Theme"), "{:?}", labels("theme"));
        // A section heading in Portuguese brings its rows ("Shortcuts" = "Atalhos").
        assert!(labels("atalho").contains(&"Search key"), "{:?}", labels("atalho"));
    }

    #[test]
    fn blank_or_unknown_queries_give_nothing_and_headings_name_the_page() {
        assert!(labels("   ").is_empty());
        assert!(labels("xyzzy-nothing").is_empty());
        let rows = results(&pages(), "timer volume");
        assert!(matches!(rows.first().map(|r| &r.control), Some(Control::Heading)));
        assert_eq!(rows[0].label, "Tabs");
        assert!(rows.iter().any(|r| r.label == "Timer volume"));
    }

    #[test]
    fn accents_and_multi_word_queries_are_folded() {
        assert!(labels("aparencia").contains(&"Theme"), "{:?}", labels("aparencia"));
        assert!(labels("idioma").contains(&"Language"), "{:?}", labels("idioma"));
        assert!(labels("TIMER   volume").contains(&"Timer volume"));
    }
}
