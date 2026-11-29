use gettextrs::gettext;

/// The next older pinned message; after the oldest, the newest again (list is newest first).
pub fn next_pinned_index(index: usize, count: usize) -> usize {
    if index + 1 >= count { 0 } else { index + 1 }
}

/// Like Unigram: "Pinned Message #1" is the oldest of several; the newest has no number.
pub fn pinned_title(index: usize, count: usize) -> String {
    if count <= 1 || index == 0 {
        return gettext("Pinned Message");
    }
    gettext("Pinned Message #{number}").replace("{number}", &(count - index).to_string())
}
