//! Discover's search (`fuzzy.js`): a substring beats a subsequence, the name
//! counts four times the description, a category filters first.

use super::item::Item;

/// `q` (lower case) against `text`: 0 = no match.
fn score(q: &str, text: &str) -> u32 {
    if text.is_empty() {
        return 0;
    }
    let t = text.to_lowercase();
    if let Some(idx) = t.find(q) {
        // JS counts UTF-16 units before the match; a char count is close enough
        let idx = t[..idx].chars().count().min(100) as u32;
        return 200 - idx;
    }
    // a subsequence, with a bonus for the longest run of consecutive hits
    let tc: Vec<char> = t.chars().collect();
    let mut ti = 0usize;
    let mut run = 0u32;
    let mut best = 0u32;
    for c in q.chars() {
        let Some(f) = tc[ti.min(tc.len())..]
            .iter()
            .position(|&x| x == c)
            .map(|p| p + ti)
        else {
            return 0;
        };
        run = if f == ti { run + 1 } else { 1 };
        best = best.max(run);
        ti = f + 1;
    }
    20 + best
}

/// The indexes of the items of `category` (all when empty) matching `query`,
/// best first; the order as given when the query is empty (`searchCatalog`).
pub fn search(items: &[Item], query: &str, category: &str) -> Vec<usize> {
    let list = items
        .iter()
        .enumerate()
        .filter(|(_, i)| category.is_empty() || i.categories.iter().any(|c| c == category));
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return list.map(|(n, _)| n).collect();
    }
    let mut scored: Vec<(u32, usize)> = list
        .map(|(n, i)| (score(&q, &i.name) * 4 + score(&q, &i.plain_desc), n))
        .filter(|(s, _)| *s > 0)
        .collect();
    // a stable sort by score, best first (Array.prototype.sort is stable)
    scored.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    scored.into_iter().map(|(_, n)| n).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::item::Kind;

    fn item(name: &str, desc: &str, cats: &[&str]) -> Item {
        let mut i = Item::from_package(name, desc, "extra", "", false);
        i.kind = Kind::AppImage;
        i.categories = cats.iter().map(|s| s.to_string()).collect();
        i
    }

    #[test]
    fn a_name_beats_a_description_and_a_substring_beats_a_subsequence() {
        let items = vec![
            item("Notes", "A code editor in disguise", &[]),
            item(
                "Zed",
                "A high-performance, multiplayer code editor",
                &["Development"],
            ),
            item("Zettlr", "A markdown editor", &[]),
        ];
        let names: Vec<&str> = search(&items, "zed", "")
            .iter()
            .map(|&i| items[i].name.as_str())
            .collect();
        assert_eq!(names, ["Zed"], "Zettlr has no d after its e");
        let names: Vec<&str> = search(&items, "editor", "")
            .iter()
            .map(|&i| items[i].name.as_str())
            .collect();
        assert_eq!(names.len(), 3);
        assert_eq!(search(&items, "", "Development").len(), 1);
        assert!(search(&items, "qqqq", "").is_empty());
    }

    #[test]
    fn the_scores_are_fuzzy_js() {
        assert_eq!(score("zed", "zed"), 200);
        assert_eq!(score("ed", "zed"), 199);
        // z…e…d with no run longer than one: 20 + 1
        assert_eq!(score("zd", "zed"), 21);
        assert_eq!(score("x", "zed"), 0);
    }
}
