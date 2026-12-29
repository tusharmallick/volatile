//! Fuzzy matching and ranked application search.

/// Computes a fuzzy match score for `query` against `candidate`.
/// Returns `None` if not all query characters appear in order.
pub fn fuzzy_score(query: &str, candidate: &str) -> Option<i32> {
    let q = query.trim();
    if q.is_empty() {
        return Some(0);
    }
    let q_chars: Vec<char> = q.chars().flat_map(char::to_lowercase).collect();
    let c_orig: Vec<char> = candidate.chars().collect();
    let c_low: Vec<char> = candidate.chars().flat_map(char::to_lowercase).collect();

    if q_chars.len() > c_low.len() {
        return None;
    }

    // Fast exact/substring check bonuses.
    let q_str: String = q_chars.iter().collect();
    let c_str: String = c_low.iter().collect();
    let mut base_bonus = 0i32;
    if c_str == q_str {
        base_bonus += 500;
    } else if c_str.starts_with(&q_str) {
        base_bonus += 250;
    } else if c_str.contains(&q_str) {
        base_bonus += 100;
    }

    let mut score = base_bonus;
    let mut qi = 0usize;
    let mut prev_match: Option<usize> = None;

    for (ci, &ch) in c_low.iter().enumerate() {
        if qi >= q_chars.len() {
            break;
        }
        if ch == q_chars[qi] {
            score += 12;
            if ci == 0 {
                score += 24;
            } else {
                let prev = c_orig.get(ci - 1).copied().unwrap_or(' ');
                if matches!(prev, ' ' | '_' | '-' | '.' | '/' | '\\')
                    || (prev.is_ascii_lowercase()
                        && c_orig.get(ci).is_some_and(|c| c.is_ascii_uppercase()))
                {
                    score += 18;
                }
            }
            if let Some(pm) = prev_match {
                if ci == pm + 1 {
                    score += 20;
                } else {
                    score -= ((ci - pm - 1).min(8)) as i32 * 2;
                }
            } else {
                score -= (ci.min(12)) as i32;
            }
            prev_match = Some(ci);
            qi += 1;
        }
    }

    if qi == q_chars.len() {
        // Favor tighter matches slightly.
        score -= (c_low.len().saturating_sub(q_chars.len()).min(30)) as i32;
        Some(score)
    } else {
        None
    }
}

/// Entry returned when ranking apps or commands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchCandidate<'a> {
    pub id: &'a str,
    pub name: &'a str,
    pub keywords: &'a str,
}

/// Ranks candidates against `query` descending by score.
pub fn rank_matches<'a>(query: &str, candidates: &[SearchCandidate<'a>]) -> Vec<(usize, i32)> {
    let mut out = Vec::new();
    for (idx, c) in candidates.iter().enumerate() {
        let name_score = fuzzy_score(query, c.name);
        let kw_score = if c.keywords.is_empty() {
            None
        } else {
            fuzzy_score(query, c.keywords).map(|s| s - 25)
        };
        let best = match (name_score, kw_score) {
            (Some(a), Some(b)) => Some(a.max(b)),
            (Some(a), None) => Some(a),
            (None, Some(b)) => Some(b),
            (None, None) => None,
        };
        if let Some(s) = best {
            out.push((idx, s));
        }
    }
    out.sort_by(|a, b| {
        b.1.cmp(&a.1)
            .then_with(|| candidates[a.0].name.cmp(candidates[b.0].name))
    });
    out
}
