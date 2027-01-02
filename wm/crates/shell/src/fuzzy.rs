//! Subsequence matching in the style of fzf, ported from `shell/lib/fuzzy.mjs`.
//! Word starts and consecutive runs score higher, gaps cost.

const SCORE_MATCH: f32 = 16.0;
const BONUS_BOUNDARY: f32 = 10.0;
const BONUS_CAMEL: f32 = 7.0;
const BONUS_CONSECUTIVE: f32 = 6.0;
const BONUS_FIRST_CHAR: f32 = 8.0;
const PENALTY_GAP_START: f32 = 3.0;
const PENALTY_GAP_EXTENSION: f32 = 1.0;
const BONUS_EXACT: f32 = 40.0;
const BONUS_PREFIX: f32 = 20.0;
/// Longest candidate and token that are looked at.
const MAX_TEXT: usize = 160;
const MAX_TOKEN: usize = 48;

/// Lower case without the common Latin accents, so `cafe` finds `Café`.
fn fold(c: char) -> char {
    let c = c.to_lowercase().next().unwrap_or(c);
    match c {
        'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'ā' => 'a',
        'ç' | 'č' => 'c',
        'è' | 'é' | 'ê' | 'ë' | 'ē' | 'ė' => 'e',
        'ì' | 'í' | 'î' | 'ï' | 'ī' => 'i',
        'ñ' | 'ń' => 'n',
        'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' | 'ō' => 'o',
        'ù' | 'ú' | 'û' | 'ü' | 'ū' => 'u',
        'ý' | 'ÿ' => 'y',
        'š' | 'ś' => 's',
        'ž' | 'ź' | 'ż' => 'z',
        _ => c,
    }
}

fn boundary(chars: &[char], i: usize) -> f32 {
    if i == 0 {
        return BONUS_BOUNDARY;
    }
    let prev = chars[i - 1];
    if " -_./:\\()[]".contains(prev) {
        BONUS_BOUNDARY
    } else if chars[i].is_uppercase() && !prev.is_uppercase() {
        BONUS_CAMEL
    } else {
        0.0
    }
}

/// Score of one token against a text, `None` when it is not a subsequence.
/// It runs for every candidate at every key press, so it does not allocate.
pub fn match_token(token: &str, text: &str) -> Option<f32> {
    let mut q = ['\0'; MAX_TOKEN];
    let mut m = 0;
    for (to, c) in q.iter_mut().zip(token.chars()) {
        *to = fold(c);
        m += 1;
    }
    let q = &q[..m];
    if q.is_empty() {
        return Some(0.0);
    }
    // The text as it is, and folded; `lo` is where a match can start.
    let mut src = ['\0'; MAX_TEXT];
    let mut t = ['\0'; MAX_TEXT];
    let (mut n, mut qi, mut lo) = (0, 0, 0);
    for c in text.chars().take(MAX_TEXT) {
        src[n] = c;
        t[n] = fold(c);
        if qi < m && t[n] == q[qi] {
            if qi == 0 {
                lo = n;
            }
            qi += 1;
        }
        n += 1;
    }
    if qi < m {
        return None;
    }
    let (src, t) = (&src[..n], &t[..n]);
    let hi = t.iter().rposition(|c| *c == q[m - 1])?;
    let width = hi - lo + 1;
    const NEG: f32 = -1e9;
    let mut bonus = [0.0; MAX_TEXT];
    for (j, b) in bonus.iter_mut().take(width).enumerate() {
        *b = boundary(src, lo + j);
    }
    // prev[j]: best score with the previous query character at lo + j.
    let mut prev = [NEG; MAX_TEXT];
    let mut row = [NEG; MAX_TEXT];
    for (i, &qc) in q.iter().enumerate() {
        let mut run_best = NEG;
        for j in 0..width {
            if i > 0 && j >= 2 {
                let cand = prev[j - 2] + PENALTY_GAP_EXTENSION * (j - 2) as f32;
                run_best = run_best.max(cand);
            }
            row[j] = NEG;
            if t[lo + j] != qc {
                continue;
            }
            let base = SCORE_MATCH + bonus[j];
            if i == 0 {
                row[j] = base
                    + if bonus[j] > 0.0 {
                        BONUS_FIRST_CHAR
                    } else {
                        0.0
                    };
                continue;
            }
            let mut best = NEG;
            if j >= 1 && prev[j - 1] > NEG / 2.0 {
                best = prev[j - 1] + BONUS_CONSECUTIVE;
            }
            if run_best > NEG / 2.0 {
                let gap = run_best
                    - PENALTY_GAP_START
                    - PENALTY_GAP_EXTENSION * j.saturating_sub(2) as f32;
                best = best.max(gap);
            }
            if best > NEG / 2.0 {
                row[j] = best + base;
            }
        }
        std::mem::swap(&mut prev, &mut row);
    }
    let mut total = prev[..width].iter().copied().fold(NEG, f32::max);
    if t == q {
        total += BONUS_EXACT;
    } else if t.starts_with(q) {
        total += BONUS_PREFIX;
    }
    Some(total - n.min(120) as f32 * 0.05)
}

/// Every whitespace-separated token must match some field; each takes its best
/// weighted field.
pub fn match_fields(query: &str, fields: &[(&str, f32)]) -> Option<f32> {
    let mut total = 0.0;
    for token in query.split_whitespace().take(8) {
        let best = fields
            .iter()
            .filter(|f| !f.0.is_empty())
            .filter_map(|(text, weight)| match_token(token, text).map(|s| s * weight))
            .fold(None, |a: Option<f32>, b| Some(a.map_or(b, |a| a.max(b))))?;
        total += best;
    }
    Some(total)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn word_starts_and_prefixes_rank_first() {
        let ff = match_token("fi", "Firefox").unwrap();
        let office = match_token("fi", "LibreOffice Suite").unwrap();
        assert!(ff > office);
        let vsc = match_token("vsc", "Visual Studio Code").unwrap();
        let other = match_token("vsc", "Devices Control").unwrap_or(0.0);
        assert!(vsc > other);
    }

    #[test]
    fn non_subsequences_do_not_match() {
        assert!(match_token("xyz", "Firefox").is_none());
        assert!(match_token("foxfire", "Firefox").is_none());
        assert!(match_fields("fire zzz", &[("Firefox", 1.0)]).is_none());
    }

    #[test]
    fn accents_and_case_are_ignored() {
        assert!(match_token("cafe", "Café").is_some());
        assert!(match_token("CODE", "vscode").is_some());
    }

    #[test]
    fn hostile_input_does_not_panic() {
        let long = "é👩‍👩‍👧".repeat(1000);
        let _ = match_token(&long, &long);
        let _ = match_fields("\u{202e} \0", &[(&long, 1.0)]);
    }
}
