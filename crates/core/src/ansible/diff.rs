//! A line diff of a file's "before" and "after" from `--diff`, for the
//! check run's "was → will be".

/// Lines compared at most per side; larger files show as replaced whole.
const MAX_LINES: usize = 2000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    Same,
    Removed,
    Added,
}

/// The lines in order, each kept, removed or added (longest common
/// subsequence, so unchanged lines stay unchanged).
pub fn line_diff(before: &str, after: &str) -> Vec<(Change, String)> {
    let old: Vec<&str> = before.lines().collect();
    let new: Vec<&str> = after.lines().collect();
    if old.len() > MAX_LINES || new.len() > MAX_LINES {
        return old
            .iter()
            .map(|l| (Change::Removed, l.to_string()))
            .chain(new.iter().map(|l| (Change::Added, l.to_string())))
            .collect();
    }
    // `common[i][j]`: the longest common run of old[i..] and new[j..].
    let mut common = vec![vec![0u32; new.len() + 1]; old.len() + 1];
    for i in (0..old.len()).rev() {
        for j in (0..new.len()).rev() {
            common[i][j] = if old[i] == new[j] {
                common[i + 1][j + 1] + 1
            } else {
                common[i + 1][j].max(common[i][j + 1])
            };
        }
    }
    let (mut i, mut j, mut out) = (0, 0, Vec::new());
    while i < old.len() || j < new.len() {
        if i < old.len() && j < new.len() && old[i] == new[j] {
            out.push((Change::Same, old[i].to_owned()));
            i += 1;
            j += 1;
        } else if i < old.len() && (j == new.len() || common[i + 1][j] >= common[i][j + 1]) {
            // Removed before added, as in a unified diff.
            out.push((Change::Removed, old[i].to_owned()));
            i += 1;
        } else {
            out.push((Change::Added, new[j].to_owned()));
            j += 1;
        }
    }
    out
}
